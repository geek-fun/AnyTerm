//! Read the server's General capability during activation. IronRDP exposes the
//! negotiated RDP version after activation, but not the server platform.
use super::Stream;
use ironrdp::pdu::{
    mcs::decode_send_data_indication,
    rdp::{
        capability_sets::{CapabilitySet, MajorPlatformType},
        headers::{decode_share_control, ShareControlPdu},
    },
};
use ironrdp_tokio::{bytes::BytesMut, FramedRead, FramedWrite, StreamWrapper, TokioStream};

fn platform(packet: &[u8]) -> Option<&'static str> {
    let data = decode_send_data_indication(packet).ok()?;
    let ShareControlPdu::ServerDemandActive(active) = decode_share_control(data).ok()?.pdu else {
        return None;
    };
    active.pdu.capability_sets.into_iter().find_map(|set| {
        let CapabilitySet::General(general) = set else {
            return None;
        };
        match general.major_platform_type {
            MajorPlatformType::WINDOWS => Some("Windows"),
            MajorPlatformType::OSX | MajorPlatformType::MACINTOSH => Some("macOS"),
            MajorPlatformType::UNIX => Some("Unix"),
            MajorPlatformType::ANDROID => Some("Android"),
            MajorPlatformType::IOS => Some("iOS"),
            MajorPlatformType::CHROMEOS => Some("ChromeOS"),
            _ => None,
        }
    })
}

// Inspect complete TPKTs already in the decoder's buffer without consuming or
// retaining any bytes. The normal reader handles framing, incomplete PDUs and errors.
fn inspect(mut input: &[u8]) -> Option<&'static str> {
    while let [3, 0, hi, lo, ..] = input {
        let size = usize::from(u16::from_be_bytes([*hi, *lo]));
        if size < 7 || size > input.len() {
            break;
        }
        let (packet, rest) = input.split_at(size);
        if let Some(name) = platform(packet) {
            return Some(name);
        }
        input = rest;
    }
    None
}

pub(super) struct Handshake {
    pub io: TokioStream<Stream>,
    pub system: Option<&'static str>,
}

impl StreamWrapper for Handshake {
    type InnerStream = Self;
    fn from_inner(inner: Self) -> Self {
        inner
    }
    fn into_inner(self) -> Self {
        self
    }
    fn get_inner(&self) -> &Self {
        self
    }
    fn get_inner_mut(&mut self) -> &mut Self {
        self
    }
}

impl FramedRead for Handshake {
    type ReadFut<'a> = <TokioStream<Stream> as FramedRead>::ReadFut<'a>;
    fn read<'a>(&'a mut self, buf: &'a mut BytesMut) -> Self::ReadFut<'a> {
        Box::pin(async move {
            let count = self.io.read(buf).await?;
            if self.system.is_none() {
                self.system = inspect(buf);
            }
            Ok(count)
        })
    }
}

impl FramedWrite for Handshake {
    type WriteAllFut<'a> = <TokioStream<Stream> as FramedWrite>::WriteAllFut<'a>;
    fn write_all<'a>(&'a mut self, buf: &'a [u8]) -> Self::WriteAllFut<'a> {
        self.io.write_all(buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ironrdp::core::WriteBuf;
    use ironrdp::pdu::rdp::{
        capability_sets::{DemandActive, General, ServerDemandActive},
        headers::encode_share_control,
    };
    #[test]
    fn only_complete_server_capabilities_identify_a_platform() {
        for (major, expected) in [
            (MajorPlatformType::WINDOWS, Some("Windows")),
            (MajorPlatformType::UNIX, Some("Unix")),
            (MajorPlatformType::UNSPECIFIED, None),
        ] {
            let pdu = ShareControlPdu::ServerDemandActive(ServerDemandActive {
                pdu: DemandActive {
                    source_descriptor: "RDP".into(),
                    capability_sets: vec![CapabilitySet::General(General {
                        major_platform_type: major,
                        ..Default::default()
                    })],
                },
            });
            let mut buf = WriteBuf::new();
            encode_share_control(1001, 1003, 123, pdu, &mut buf).unwrap();
            let mut packet = buf.filled().to_vec();
            // The encoder emits a client MCS SendDataRequest. This fixture is a server SendDataIndication.
            assert_eq!(packet[7], 0x64);
            packet[7] = 0x68;
            assert_eq!(inspect(&packet[..packet.len() - 1]), None);
            assert_eq!(inspect(&packet), expected);
        }
        assert_eq!(inspect(&[3, 0, 0, 0]), None);
    }
}
