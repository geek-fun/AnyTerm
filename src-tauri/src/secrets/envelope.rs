//! Keep device unlock settings separate from the versioned vault identity and recovery slot.
use super::*;
use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};

pub(super) const INVALID_RECOVERY: &str = "VAULT_INVALID_RECOVERY";
const FORMAT: u32 = 1;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Kdf {
    salt: [u8; 16],
    memory_kib: u32,
    iterations: u32,
    lanes: u32,
}

impl Kdf {
    pub(super) fn new() -> Result<Self> {
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            salt,
            memory_kib: 64 * 1024,
            iterations: 3,
            lanes: 1,
        })
    }

    pub(super) fn derive(&self, passphrase: &str) -> Result<KeyProvider> {
        if passphrase.is_empty() || passphrase.len() > 1024 {
            return Err(INVALID_PASSPHRASE);
        }
        // Bound work before consuming parameters from the plaintext sidecar.
        if !(19 * 1024..=256 * 1024).contains(&self.memory_kib)
            || !(2..=6).contains(&self.iterations)
            || !(1..=4).contains(&self.lanes)
        {
            return Err(UNAVAILABLE);
        }
        let params = ParamsBuilder::new()
            .m_cost(self.memory_kib)
            .t_cost(self.iterations)
            .p_cost(self.lanes)
            .output_len(KEY_BYTES)
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let mut key = Zeroizing::new(vec![0; KEY_BYTES]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(passphrase.as_bytes(), &self.salt, &mut key)
            .map_err(|_| UNAVAILABLE)?;
        provider(key)
    }
}

pub(super) fn validate_password(password: &str) -> Result<()> {
    if password.len() > 1024 || password.chars().count() < 12 || password.trim().is_empty() {
        return Err("VAULT_PASSWORD_LENGTH");
    }
    Ok(())
}

pub(super) fn provider(raw: Zeroizing<Vec<u8>>) -> Result<KeyProvider> {
    if raw.len() != KEY_BYTES {
        return Err(UNAVAILABLE);
    }
    KeyProvider::try_from(raw).map_err(|_| UNAVAILABLE)
}

pub(super) fn random_key() -> Result<Zeroizing<Vec<u8>>> {
    let mut key = Zeroizing::new(vec![0; KEY_BYTES]);
    getrandom::fill(&mut key).map_err(|_| UNAVAILABLE)?;
    Ok(key)
}

fn with_key<T>(key: &KeyProvider, use_bytes: impl FnOnce(&[u8]) -> Result<T>) -> Result<T> {
    let buffer = key.try_unlock().map_err(|_| UNAVAILABLE)?;
    let bytes = buffer.borrow();
    use_bytes(&bytes)
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sealed {
    nonce: [u8; 12],
    ciphertext: String,
}

impl Sealed {
    fn seal(key: &[u8], aad: &[u8], msg: &[u8]) -> Result<Self> {
        let mut nonce = [0; 12];
        getrandom::fill(&mut nonce).map_err(|_| UNAVAILABLE)?;
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| UNAVAILABLE)?;
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(&nonce), Payload { msg, aad })
            .map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            nonce,
            ciphertext: URL_SAFE_NO_PAD.encode(ciphertext),
        })
    }

    fn open(&self, key: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let msg = URL_SAFE_NO_PAD
            .decode(&self.ciphertext)
            .map_err(|_| UNAVAILABLE)?;
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| UNAVAILABLE)?;
        cipher
            .decrypt(Nonce::from_slice(&self.nonce), Payload { msg: &msg, aad })
            .map(Zeroizing::new)
            .map_err(|_| UNAVAILABLE)
    }
}

#[derive(Clone, Deserialize, Serialize)]
struct Password {
    kdf: Kdf,
    wrapped: Sealed,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
#[serde(deny_unknown_fields)]
pub(super) struct Portable {
    version: u32,
    vault_id: Uuid,
    recovery: Option<Sealed>,
}

impl Portable {
    fn context(&self, purpose: &str) -> String {
        format!(
            "club.geekfun.anyterm/vault/v{}/{}/{purpose}",
            self.version, self.vault_id
        )
    }

    fn wrap(&self, purpose: &str, wrapping: &[u8], data: &KeyProvider) -> Result<Sealed> {
        with_key(data, |bytes| {
            Sealed::seal(wrapping, self.context(purpose).as_bytes(), bytes)
        })
    }

    fn unwrap(&self, purpose: &str, wrapping: &[u8], slot: &Sealed) -> Result<KeyProvider> {
        if self.version != FORMAT {
            return Err(UNAVAILABLE);
        }
        provider(slot.open(wrapping, self.context(purpose).as_bytes())?)
    }

    pub(super) fn recover(&self, file: &[u8]) -> Result<KeyProvider> {
        let text = std::str::from_utf8(file).map_err(|_| INVALID_RECOVERY)?;
        let encoded = text
            .strip_prefix('\u{feff}')
            .unwrap_or(text)
            .trim()
            .strip_prefix(&format!("AnyTerm-Recovery-v1:{}:", self.vault_id))
            .ok_or(INVALID_RECOVERY)?;
        let raw = Zeroizing::new(
            URL_SAFE_NO_PAD
                .decode(encoded)
                .map_err(|_| INVALID_RECOVERY)?,
        );
        let slot = self.recovery.as_ref().ok_or(INVALID_RECOVERY)?;
        self.unwrap("recovery", &raw, slot)
            .map_err(|_| INVALID_RECOVERY)
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Envelope {
    pub(super) portable: Portable,
    device: Option<Sealed>,
    password: Option<Password>,
    // The save receipt belongs to this installation and the current recovery slot.
    pub(super) recovery_saved_at: Option<u64>,
    #[serde(default)]
    pub(super) auto_lock: bool,
}

impl Envelope {
    pub(super) fn new() -> Self {
        Self {
            portable: Portable {
                version: FORMAT,
                vault_id: Uuid::new_v4(),
                recovery: None,
            },
            device: None,
            password: None,
            recovery_saved_at: None,
            auto_lock: false,
        }
    }

    pub(super) fn validate(&self) -> Result<()> {
        if self.portable.version != FORMAT
            || (!self.has_password() && (self.device.is_none() || self.auto_lock))
        {
            return Err(UNAVAILABLE);
        }
        Ok(())
    }

    pub(super) fn mode(&self) -> Mode {
        if self.device.is_some() {
            Mode::Standard
        } else {
            Mode::Hardened
        }
    }

    pub(super) fn has_password(&self) -> bool {
        self.password.is_some()
    }
    pub(super) fn has_recovery(&self) -> bool {
        self.portable.recovery.is_some()
    }

    pub(super) fn unlock_device(&self, raw: &[u8]) -> Result<KeyProvider> {
        self.portable
            .unwrap("device", raw, self.device.as_ref().ok_or(KEYCHAIN)?)
            .map_err(|_| KEYCHAIN)
    }

    pub(super) fn unlock_password(&self, password: &str) -> Result<KeyProvider> {
        let slot = self.password.as_ref().ok_or(INVALID_PASSPHRASE)?;
        with_key(&slot.kdf.derive(password)?, |raw| {
            self.portable.unwrap("password", raw, &slot.wrapped)
        })
        .map_err(|_| INVALID_PASSPHRASE)
    }

    pub(super) fn set_password(&mut self, password: &str, data: &KeyProvider) -> Result<()> {
        validate_password(password)?;
        let kdf = Kdf::new()?;
        let wrapped = with_key(&kdf.derive(password)?, |raw| {
            self.portable.wrap("password", raw, data)
        })?;
        self.password = Some(Password { kdf, wrapped });
        Ok(())
    }

    pub(super) fn set_device(&mut self, raw: &[u8], data: &KeyProvider) -> Result<()> {
        self.device = Some(self.portable.wrap("device", raw, data)?);
        Ok(())
    }

    pub(super) fn harden(&mut self) {
        self.device = None;
        self.auto_lock = false;
    }

    pub(super) fn from_legacy(
        source: &UnlockSource,
        old: &KeyProvider,
        data: &KeyProvider,
    ) -> Result<Self> {
        let mut envelope = Self::new();
        with_key(old, |raw| match source {
            UnlockSource::Standard => envelope.set_device(raw, data),
            UnlockSource::Hardened(kdf) => {
                let wrapped = envelope.portable.wrap("password", raw, data)?;
                envelope.password = Some(Password {
                    kdf: kdf.clone(),
                    wrapped,
                });
                Ok(())
            }
            _ => Err(UNAVAILABLE),
        })?;
        Ok(envelope)
    }

    pub(super) fn generate_recovery(&mut self, data: &KeyProvider) -> Result<Zeroizing<String>> {
        let raw = random_key()?;
        self.portable.recovery = Some(self.portable.wrap("recovery", &raw, data)?);
        let mut file = Zeroizing::new(String::with_capacity(128));
        file.push_str(&format!("AnyTerm-Recovery-v1:{}:", self.portable.vault_id));
        URL_SAFE_NO_PAD.encode_string(&raw, &mut file);
        file.push('\n');
        Ok(file)
    }
}
