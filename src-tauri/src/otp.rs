use crate::secrets::SecretInput;
use data_encoding::{BASE32, BASE32_NOPAD};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha1::Sha1;
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub(crate) const INVALID: &str = "SSH_OTP_INVALID";

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Totp,
    Hotp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Input {
    kind: Kind,
    seed: Zeroizing<String>,
    counter: Option<i64>,
}

impl Input {
    pub(crate) fn prepare(self) -> Result<(SecretInput, Option<i64>), &'static str> {
        let seed = Zeroizing::new(
            self.seed
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .map(|c| c.to_ascii_uppercase())
                .collect::<String>(),
        );
        decode(&seed)?;
        let counter = match self.kind {
            Kind::Totp => None,
            Kind::Hotp => Some(
                self.counter
                    .filter(|&n| (0..i64::MAX).contains(&n))
                    .ok_or(INVALID)?,
            ),
        };
        Ok((SecretInput::OtpSeed { seed }, counter))
    }
}

fn decode(seed: &str) -> Result<Zeroizing<Vec<u8>>, &'static str> {
    if seed.len() > 1024 {
        return Err(INVALID);
    }
    let encoding = if seed.ends_with('=') {
        BASE32
    } else {
        BASE32_NOPAD
    };
    let bytes = Zeroizing::new(encoding.decode(seed.as_bytes()).map_err(|_| INVALID)?);
    if bytes.is_empty() {
        return Err(INVALID);
    }
    Ok(bytes)
}

fn generate(seed: &[u8], counter: u64) -> Result<Zeroizing<String>, &'static str> {
    let mut mac = Hmac::<Sha1>::new_from_slice(seed).map_err(|_| INVALID)?;
    mac.update(&counter.to_be_bytes());
    let digest = Zeroizing::new(<[u8; 20]>::from(mac.finalize().into_bytes()));
    let offset = usize::from(digest[19] & 0x0f);
    let code = u32::from_be_bytes(digest[offset..offset + 4].try_into().map_err(|_| INVALID)?);
    Ok(Zeroizing::new(format!(
        "{:06}",
        (code & 0x7fff_ffff) % 1_000_000
    )))
}

pub(crate) fn current(seed: &str, counter: Option<i64>) -> Result<Zeroizing<String>, &'static str> {
    let factor = match counter {
        Some(counter) => u64::try_from(counter).map_err(|_| INVALID)?,
        None => {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|_| INVALID)?
                .as_secs()
                / 30
        }
    };
    generate(&decode(seed)?, factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_rfc_hotp_and_totp_vectors_at_six_digits() {
        let key = b"12345678901234567890";
        assert_eq!(generate(key, 0).unwrap().as_str(), "755224");
        assert_eq!(generate(key, 9).unwrap().as_str(), "520489");
        assert_eq!(generate(key, 59 / 30).unwrap().as_str(), "287082");
        assert_eq!(
            generate(key, 1_111_111_109 / 30).unwrap().as_str(),
            "081804"
        );
    }
}
