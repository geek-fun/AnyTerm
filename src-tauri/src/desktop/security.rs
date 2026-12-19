use super::{invalid, Stream};
use des::{
    cipher::{BlockCipherEncrypt, KeyInit},
    Des,
};
use sha2::{Digest, Sha256};
use std::{
    io::{Error, Result},
    sync::Arc,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::{
    rustls::{
        client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        crypto::{self, WebPkiSupportedAlgorithms},
        pki_types::{CertificateDer, ServerName, UnixTime},
        ClientConfig, DigitallySignedStruct, SignatureScheme,
    },
    TlsConnector,
};
use zeroize::Zeroizing;

// VeNCrypt uses self-signed certificates in many deployments. Verify proof of possession
// during TLS, then check the leaf fingerprint against the local pin before VNC auth.
#[derive(Debug)]
struct PinnedServer(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for PinnedServer {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, tokio_rustls::rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        crypto::verify_tls12_signature(message, cert, dss, &self.0)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        crypto::verify_tls13_signature(message, cert, dss, &self.0)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.supported_schemes()
    }
}

async fn vencrypt(mut io: Stream, host: &str, password: bool) -> Result<(Stream, String)> {
    if io.read_u16().await? < 2 {
        return Err(Error::other("VNC_X509"));
    }
    io.write_u16(2).await?;
    if io.read_u8().await? != 0 {
        return Err(Error::other("VNC_X509"));
    }
    let subtype = if password { 261 } else { 260 }; // X509Vnc or X509None
    let mut found = false;
    for _ in 0..io.read_u8().await? {
        found |= io.read_u32().await? == subtype;
    }
    if !found {
        return Err(Error::other("VNC_X509"));
    }
    io.write_u32(subtype).await?;
    if io.read_u8().await? != 1 {
        return Err(Error::other("VNC_X509"));
    }

    let (tls, pin, _) = upgrade(io, host).await?;
    Ok((tls, pin))
}

pub(super) async fn upgrade(io: Stream, host: &str) -> Result<(Stream, String, Vec<u8>)> {
    let provider = crypto::aws_lc_rs::default_provider();
    let verifier = PinnedServer(provider.signature_verification_algorithms);
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .map_err(|_| invalid())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(|_| invalid())?;
    let tls = TlsConnector::from(Arc::new(config))
        .connect(name, io)
        .await
        .map_err(|_| Error::other("VNC_TLS"))?;
    let leaf = tls
        .get_ref()
        .1
        .peer_certificates()
        .and_then(|certs| certs.first())
        .ok_or_else(invalid)?;
    let fingerprint = data_encoding::HEXUPPER.encode(&Sha256::digest(leaf.as_ref()));
    let certificate = leaf.to_vec();
    Ok((Box::new(tls), fingerprint, certificate))
}

pub(super) struct Negotiated {
    pub io: Stream,
    pub fingerprint: Option<String>,
    security_result: bool,
}

pub(super) async fn negotiate(
    mut io: Stream,
    host: &str,
    tls: bool,
    password: bool,
) -> Result<Negotiated> {
    let version = banner(&mut io).await?;
    negotiate_method(io, host, tls, password, version).await
}

pub(super) async fn banner(io: &mut Stream) -> Result<u8> {
    let mut banner = [0; 12];
    io.read_exact(&mut banner).await?;
    let version = match &banner {
        b"RFB 003.003\n" => 3,
        b"RFB 003.007\n" => 7,
        b"RFB 003.008\n" | b"RFB 004.000\n" | b"RFB 004.001\n" | b"RFB 005.000\n" => 8,
        _ => return Err(Error::other("VNC_VERSION")),
    };
    io.write_all(if version == 8 {
        b"RFB 003.008\n"
    } else {
        &banner
    })
    .await?;
    Ok(version)
}

async fn negotiate_method(
    mut io: Stream,
    host: &str,
    tls: bool,
    password: bool,
    version: u8,
) -> Result<Negotiated> {
    // Never silently switch to None when a password was supplied.
    let method = if tls {
        19
    } else if password {
        2
    } else {
        1
    };
    let unsupported = || Error::other(if tls { "VNC_X509" } else { "VNC_SECURITY" });
    if version == 3 {
        if tls || io.read_u32().await? != u32::from(method) {
            return Err(unsupported());
        }
    } else {
        let mut methods = vec![0; io.read_u8().await? as usize];
        io.read_exact(&mut methods).await?;
        if !methods.contains(&method) {
            return Err(unsupported());
        }
        io.write_u8(method).await?;
    }
    let fingerprint = if tls {
        let (stream, fingerprint) = vencrypt(io, host, password).await?;
        io = stream;
        Some(fingerprint)
    } else {
        None
    };
    Ok(Negotiated {
        io,
        fingerprint,
        security_result: version >= 8 || password || tls,
    })
}

impl Negotiated {
    pub async fn authenticate(&mut self, password: &str) -> Result<()> {
        if !password.is_empty() {
            let mut key = Zeroizing::new([0u8; 8]);
            for (slot, byte) in key.iter_mut().zip(password.bytes()) {
                *slot = byte.reverse_bits();
            }
            let cipher = Des::new((&*key).into());
            let mut challenge = [0; 16];
            self.io.read_exact(&mut challenge).await?;
            for block in challenge.chunks_exact_mut(8) {
                cipher.encrypt_block(block.try_into().map_err(|_| invalid())?);
            }
            self.io.write_all(&challenge).await?;
        }
        if self.security_result && self.io.read_u32().await? != 0 {
            return Err(Error::other("VNC_AUTH"));
        }
        self.io.write_u8(1).await // shared session
    }
}
