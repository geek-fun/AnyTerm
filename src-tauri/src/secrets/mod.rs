//! Rust-only credential storage. The app supplies a directory and a keychain service.
mod envelope;
use argon2::{Algorithm, Argon2, ParamsBuilder, Version};
use envelope::{provider, random_key, validate_password, Envelope, Kdf};
use iota_stronghold::{
    procedures::Runner, Client, KeyProvider, Location, SnapshotPath, Stronghold,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tempfile::{NamedTempFile, TempPath};
use uuid::Uuid;
use zeroize::Zeroizing;

pub(crate) const UNAVAILABLE: &str = "VAULT_UNAVAILABLE";
pub(crate) const LOCKED: &str = "VAULT_LOCKED";
pub(crate) const KEYCHAIN: &str = "VAULT_KEYCHAIN_UNAVAILABLE";
const INVALID_PASSPHRASE: &str = "VAULT_INVALID_PASSPHRASE";
pub(crate) const MISSING: &str = "VAULT_SECRET_MISSING";
pub(crate) const INVALID_SECRET: &str = "VAULT_INVALID_SECRET";
const CLIENT: &[u8] = b"geekfun-credentials";
const VAULT: &[u8] = b"credentials";
const KEY_BYTES: usize = 32;

fn unix_seconds() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(|_| UNAVAILABLE)
}

const META_VERSION: u32 = 2;
pub(crate) const IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(crate) enum SecretKind {
    Password,
    SshKey,
    KeyPassphrase,
    OtpSeed,
    ApiKey,
    ProxyPassword,
    CustomHeaders,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SecretRef {
    pub id: Uuid,
    pub kind: SecretKind,
    pub created_at: i64,
}

#[derive(Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "SCREAMING_SNAKE_CASE",
    rename_all_fields = "camelCase"
)]
pub(crate) enum SecretInput {
    Password {
        password: Zeroizing<String>,
    },
    SshKey {
        private_key: Zeroizing<String>,
        public_key: Option<Zeroizing<String>>,
    },
    KeyPassphrase {
        passphrase: Zeroizing<String>,
    },
    OtpSeed {
        seed: Zeroizing<String>,
    },
    ApiKey {
        api_key: Zeroizing<String>,
    },
    ProxyPassword {
        password: Zeroizing<String>,
    },
    CustomHeaders {
        headers_json: Zeroizing<String>,
    },
}

impl SecretInput {
    pub(crate) fn kind(&self) -> SecretKind {
        match self {
            Self::Password { .. } => SecretKind::Password,
            Self::SshKey { .. } => SecretKind::SshKey,
            Self::KeyPassphrase { .. } => SecretKind::KeyPassphrase,
            Self::OtpSeed { .. } => SecretKind::OtpSeed,
            Self::ApiKey { .. } => SecretKind::ApiKey,
            Self::ProxyPassword { .. } => SecretKind::ProxyPassword,
            Self::CustomHeaders { .. } => SecretKind::CustomHeaders,
        }
    }

    fn encode(self) -> Result<(SecretKind, Zeroizing<Vec<u8>>)> {
        let bytes = |text: Zeroizing<String>| Zeroizing::new(text.as_bytes().to_vec());
        match self {
            Self::Password { password } if !password.is_empty() => {
                Ok((SecretKind::Password, bytes(password)))
            }
            Self::SshKey {
                private_key,
                public_key,
            } if !private_key.trim().is_empty() => {
                let mut data = Zeroizing::new(Vec::new());
                let pair = (
                    private_key.as_str(),
                    public_key.as_deref().map(String::as_str),
                );
                serde_json::to_writer(&mut *data, &pair).map_err(|_| INVALID_SECRET)?;
                Ok((SecretKind::SshKey, data))
            }
            Self::KeyPassphrase { passphrase } if !passphrase.is_empty() => {
                Ok((SecretKind::KeyPassphrase, bytes(passphrase)))
            }
            Self::OtpSeed { seed } if !seed.is_empty() => Ok((SecretKind::OtpSeed, bytes(seed))),
            Self::ApiKey { api_key } if !api_key.is_empty() => {
                Ok((SecretKind::ApiKey, bytes(api_key)))
            }
            Self::ProxyPassword { password } if !password.is_empty() => {
                Ok((SecretKind::ProxyPassword, bytes(password)))
            }
            Self::CustomHeaders { headers_json } if !headers_json.is_empty() => {
                Ok((SecretKind::CustomHeaders, bytes(headers_json)))
            }
            _ => Err(INVALID_SECRET),
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    Standard,
    Hardened,
}

#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    pub(super) mode: Mode,
    pub(super) locked: bool,
    pub(crate) needs_setup: bool,
    pub(crate) has_passphrase: bool,
    pub(crate) recovery_available: bool,
    pub(crate) recovery_saved_at: Option<u64>,
    pub(crate) auto_lock: bool,
    pub(crate) auto_unlock_error: Option<&'static str>,
    keychain_cleanup_pending: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(
    tag = "mode",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum UnlockSource {
    Standard,
    Hardened(Kdf),
    Wrapped(Box<Envelope>),
}

impl UnlockSource {
    fn mode(&self) -> Mode {
        match self {
            Self::Standard => Mode::Standard,
            Self::Hardened(_) => Mode::Hardened,
            Self::Wrapped(slots) => slots.mode(),
        }
    }

    fn derive_key(&self, passphrase: &str) -> Result<KeyProvider> {
        match self {
            Self::Hardened(kdf) => kdf.derive(passphrase),
            Self::Wrapped(slots) => slots.unlock_password(passphrase),
            Self::Standard => Err(INVALID_PASSPHRASE),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Metadata {
    version: u32,
    source: UnlockSource,
    pending: Option<Transition>,
    #[serde(default)]
    keychain_cleanup_pending: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Transition {
    source: UnlockSource,
    snapshot_digest: [u8; 32],
    #[serde(default)]
    initial: bool,
}

/// Keychain access is injectable so snapshot and recovery tests never touch the user's keychain.
trait Keychain: Send {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn save(&self, key: &[u8]) -> Result<()>;
    fn remove(&self) -> Result<()>;
}

struct OsKeychain(String);

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
impl OsKeychain {
    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.0, "credential-vault-key").map_err(|_| KEYCHAIN)
    }
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        match self.entry()?.get_secret() {
            Ok(key) => Ok(Some(Zeroizing::new(key))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(_) => Err(KEYCHAIN),
        }
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        self.entry()?.set_secret(key).map_err(|_| KEYCHAIN)
    }

    fn remove(&self) -> Result<()> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(_) => Err(KEYCHAIN),
        }
    }
}

#[cfg(target_env = "ohos")]
impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let key = Zeroizing::new(
            crate::ohos::asset(&self.0, crate::ohos_bridge::Asset::Read).map_err(|_| KEYCHAIN)?,
        );
        if key.is_empty() {
            return Ok(None);
        }
        let bytes = Zeroizing::new(STANDARD.decode(key.as_bytes()).map_err(|_| KEYCHAIN)?);
        if bytes.len() != KEY_BYTES {
            return Err(KEYCHAIN);
        }
        Ok(Some(bytes))
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let encoded = Zeroizing::new(STANDARD.encode(key));
        crate::ohos::asset(&self.0, crate::ohos_bridge::Asset::Write(&encoded))
            .map(|_| ())
            .map_err(|_| KEYCHAIN)
    }

    fn remove(&self) -> Result<()> {
        crate::ohos::asset(&self.0, crate::ohos_bridge::Asset::Clear)
            .map(|_| ())
            .map_err(|_| KEYCHAIN)
    }
}

// Android has no native backend in keyring 3. Never fall back to its in-memory mock.
#[cfg(target_os = "android")]
impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let result = tauri_plugin_mobile_account::vault_key(
            crate::account::app().map_err(|_| KEYCHAIN)?,
            "readVaultKey",
            serde_json::json!({}),
        )
        .map_err(|_| KEYCHAIN)?;
        let key = result["value"].as_str().ok_or(KEYCHAIN)?;
        if key.is_empty() {
            return Ok(None);
        }
        Ok(Some(Zeroizing::new(
            STANDARD.decode(key).map_err(|_| KEYCHAIN)?,
        )))
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        use base64::{engine::general_purpose::STANDARD, Engine};
        tauri_plugin_mobile_account::vault_key(
            crate::account::app().map_err(|_| KEYCHAIN)?,
            "writeVaultKey",
            serde_json::json!({"value": STANDARD.encode(key)}),
        )
        .map_err(|_| KEYCHAIN)?;
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        tauri_plugin_mobile_account::vault_key(
            crate::account::app().map_err(|_| KEYCHAIN)?,
            "deleteVaultKey",
            serde_json::json!({}),
        )
        .map_err(|_| KEYCHAIN)?;
        Ok(())
    }
}

struct OpenVault {
    key: KeyProvider,
    stronghold: Stronghold,
    client: Client,
    last_used: Instant,
}

impl OpenVault {
    fn open(path: &Path, key: KeyProvider, exists: bool) -> Result<Self> {
        let stronghold = Stronghold::default();
        let client = if exists {
            stronghold.load_client_from_snapshot(CLIENT, &key, &SnapshotPath::from_path(path))
        } else {
            stronghold.create_client(CLIENT)
        }
        .map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            key,
            stronghold,
            client,
            last_used: Instant::now(),
        })
    }

    fn write(&self, id: Uuid, bytes: Zeroizing<Vec<u8>>) -> Result<()> {
        self.client
            .vault(VAULT)
            .write_secret(location(id), bytes)
            .map_err(|_| UNAVAILABLE)?;
        // The store holds only record IDs for pruning after interrupted writes.
        self.client
            .store()
            .insert(id.as_bytes().to_vec(), Vec::new(), None)
            .map_err(|_| UNAVAILABLE)?;
        Ok(())
    }

    fn stage_snapshot(&self, dir: &Path, key: &KeyProvider) -> Result<TempPath> {
        let temp = NamedTempFile::new_in(dir)
            .map_err(|_| UNAVAILABLE)?
            .into_temp_path();
        self.stronghold
            .commit_with_keyprovider(&SnapshotPath::from_path(&temp), key)
            .map_err(|_| UNAVAILABLE)?;
        // Stronghold opens the temporary file by path. Sync that file before publishing it.
        private_file(&temp)?.sync_all().map_err(|_| UNAVAILABLE)?;
        Ok(temp)
    }
}

impl Drop for OpenVault {
    fn drop(&mut self) {
        let _ = self.stronghold.clear();
    }
}

pub(crate) struct SecretBroker {
    dir: PathBuf,
    metadata: Metadata,
    keychain: Box<dyn Keychain>,
    open: Option<OpenVault>,
    needs_setup: bool,
    auto_unlock_error: Option<&'static str>,
    manually_locked: bool,
    _lock: File,
}

impl SecretBroker {
    pub(crate) fn open(dir: PathBuf, service: String, has_credentials: bool) -> Result<Self> {
        Self::with_keychain(dir, Box::new(OsKeychain(service)), has_credentials)
    }

    fn with_keychain(
        dir: PathBuf,
        keychain: Box<dyn Keychain>,
        has_credentials: bool,
    ) -> Result<Self> {
        prepare_dir(&dir)?;
        let lock = private_file(&dir.join("vault.lock"))?;
        // File::try_lock returns Unsupported on Android. Keep the descriptor
        // open for the lifetime of this broker on every platform.
        #[cfg(target_os = "android")]
        rustix::fs::flock(&lock, rustix::fs::FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| UNAVAILABLE)?;
        #[cfg(not(target_os = "android"))]
        lock.try_lock().map_err(|_| UNAVAILABLE)?;
        let exists = dir
            .join("vault.snap")
            .try_exists()
            .map_err(|_| UNAVAILABLE)?;
        let metadata = match fs::read(dir.join("vault.meta.json")) {
            Ok(bytes) => serde_json::from_slice::<Metadata>(&bytes).map_err(|_| UNAVAILABLE)?,
            Err(error)
                if error.kind() == io::ErrorKind::NotFound && !has_credentials && !exists =>
            {
                Metadata {
                    version: 1,
                    source: UnlockSource::Standard,
                    pending: None,
                    keychain_cleanup_pending: false,
                }
            }
            Err(_) => return Err(UNAVAILABLE),
        };
        let mut broker = Self {
            dir,
            metadata,
            keychain,
            open: None,
            needs_setup: !exists,
            manually_locked: false,
            auto_unlock_error: None,
            _lock: lock,
        };
        if !(1..=META_VERSION).contains(&broker.metadata.version) || (has_credentials && !exists) {
            return Err(UNAVAILABLE);
        }
        broker.recover_transition()?;
        match (&broker.metadata.source, broker.metadata.version) {
            (UnlockSource::Wrapped(slots), META_VERSION) if exists => slots.validate()?,
            (UnlockSource::Standard, 1) => (),
            (UnlockSource::Hardened(_), 1) if exists => (),
            _ => return Err(UNAVAILABLE),
        }
        Ok(broker)
    }

    fn snapshot(&self) -> PathBuf {
        self.dir.join("vault.snap")
    }

    fn snapshot_exists(&self) -> Result<bool> {
        self.snapshot().try_exists().map_err(|_| UNAVAILABLE)
    }

    fn save_metadata(&self) -> Result<()> {
        let mut temp = NamedTempFile::new_in(&self.dir).map_err(|_| UNAVAILABLE)?;
        serde_json::to_writer(&mut temp, &self.metadata).map_err(|_| UNAVAILABLE)?;
        temp.flush().map_err(|_| UNAVAILABLE)?;
        temp.as_file().sync_all().map_err(|_| UNAVAILABLE)?;
        publish(temp.into_temp_path(), &self.dir.join("vault.meta.json"))
    }

    fn recover_transition(&mut self) -> Result<()> {
        let Some(pending) = self.metadata.pending.take() else {
            return Ok(());
        };
        let committed =
            (|| -> Result<bool> {
                Ok(self.snapshot_exists()?
                    && file_digest(&self.snapshot())? == pending.snapshot_digest)
            })();
        match committed {
            Ok(true) => {
                self.finish_transition(pending.source, pending.initial);
            }
            Ok(false) => {
                // Switching to or initializing Standard stages a keychain entry before touching the snapshot.
                if pending.source.mode() == Mode::Standard
                    && (pending.initial || self.metadata.source.mode() != Mode::Standard)
                {
                    self.metadata.keychain_cleanup_pending = true;
                }
            }
            Err(error) => {
                self.metadata.pending = Some(pending);
                return Err(error);
            }
        }
        // Keep the staged metadata on disk until a later retry if finalization fails.
        self.save_metadata()
    }

    pub(crate) fn status(&self) -> Status {
        let mode = self.metadata.source.mode();
        let slots = self.envelope().ok();
        Status {
            mode,
            needs_setup: self.needs_setup,
            has_passphrase: mode == Mode::Hardened || slots.is_some_and(Envelope::has_password),
            recovery_available: slots.is_some_and(Envelope::has_recovery),
            recovery_saved_at: slots.and_then(|slots| slots.recovery_saved_at),
            auto_lock: mode == Mode::Hardened || slots.is_some_and(|slots| slots.auto_lock),
            auto_unlock_error: self.auto_unlock_error,
            locked: self.open.is_none(),
            keychain_cleanup_pending: self.metadata.keychain_cleanup_pending,
        }
    }

    pub(crate) fn retry_keychain_cleanup(&mut self) -> Result<()> {
        if self.metadata.keychain_cleanup_pending {
            self.keychain.remove()?;
            self.metadata.keychain_cleanup_pending = false;
            if let Err(error) = self.save_metadata() {
                self.metadata.keychain_cleanup_pending = true;
                return Err(error);
            }
        }
        Ok(())
    }

    fn envelope(&self) -> Result<&Envelope> {
        match &self.metadata.source {
            UnlockSource::Wrapped(slots) => Ok(slots),
            _ => Err(UNAVAILABLE),
        }
    }

    fn finish_transition(&mut self, source: UnlockSource, initial: bool) {
        self.metadata.keychain_cleanup_pending |= self.metadata.source.mode() == Mode::Standard
            && source.mode() == Mode::Hardened
            && !initial;
        if matches!(source, UnlockSource::Wrapped(_)) {
            self.metadata.version = META_VERSION;
        }
        self.metadata.source = source;
        self.metadata.pending = None;
        self.needs_setup = false;
    }

    // Only initialization and v1 upgrade replace a snapshot. The on-disk journal
    // makes an interruption on either side of the rename unambiguous.
    fn publish_snapshot(&mut self, slots: Envelope, temp: TempPath) -> Result<()> {
        slots.validate()?;
        let source = UnlockSource::Wrapped(Box::new(slots));
        self.metadata.pending = Some(Transition {
            source: source.clone(),
            snapshot_digest: file_digest(&temp)?,
            initial: self.needs_setup,
        });
        if let Err(error) = self.save_metadata() {
            self.metadata.pending = None;
            return Err(error);
        }
        if let Err(error) = publish(temp, &self.snapshot()) {
            self.recover_transition()?;
            return Err(error);
        }
        self.finish_transition(source, self.needs_setup);
        let _ = self.save_metadata();
        Ok(())
    }

    fn rollback_staged_device_key(&mut self) {
        if self.keychain.remove().is_ok() {
            if self.metadata.keychain_cleanup_pending {
                self.metadata.keychain_cleanup_pending = false;
                let _ = self.save_metadata();
            }
        } else {
            self.metadata.keychain_cleanup_pending = true;
            let _ = self.save_metadata();
        }
    }

    pub(crate) fn setup(&mut self, mode: Mode, password: Zeroizing<String>) -> Result<()> {
        if !self.needs_setup || self.snapshot_exists()? {
            return Err("VAULT_ALREADY_CONFIGURED");
        }
        let data = provider(random_key()?)?;
        let mut slots = Envelope::new();
        slots.set_password(&password, &data)?;
        drop(password);
        let device_key = if mode == Mode::Standard {
            let raw = random_key()?;
            slots.set_device(&raw, &data)?;
            Some(raw)
        } else {
            None
        };
        let vault = OpenVault::open(&self.snapshot(), data, false)?;
        let temp = vault.stage_snapshot(&self.dir, &vault.key)?;
        if let Some(raw) = &device_key {
            self.keychain.save(raw)?;
        }
        if let Err(error) = self.publish_snapshot(slots, temp) {
            if device_key.is_some() {
                self.rollback_staged_device_key();
            }
            return Err(error);
        }
        self.open = Some(vault);
        Ok(())
    }

    fn upgrade(&mut self) -> Result<()> {
        self.require_unlocked()?;
        if self.metadata.version == META_VERSION {
            return Ok(());
        }
        // Keep the legacy unlock secret as a wrapping key, never as the portable data key.
        let vault = self.open.as_ref().ok_or(LOCKED)?;
        let data = provider(random_key()?)?;
        let slots = Envelope::from_legacy(&self.metadata.source, &vault.key, &data)?;
        let temp = vault.stage_snapshot(&self.dir, &data)?;
        self.publish_snapshot(slots, temp)?;
        self.open.as_mut().ok_or(LOCKED)?.key = data;
        Ok(())
    }

    fn save_slots(&mut self, slots: Envelope) -> Result<()> {
        slots.validate()?;
        let previous = std::mem::replace(
            &mut self.metadata.source,
            UnlockSource::Wrapped(Box::new(slots)),
        );
        let cleanup = self.metadata.keychain_cleanup_pending;
        if self.metadata.source.mode() == Mode::Standard {
            self.metadata.keychain_cleanup_pending = false;
        } else if previous.mode() == Mode::Standard {
            self.metadata.keychain_cleanup_pending = true;
        }
        if let Err(error) = self.save_metadata() {
            self.metadata.source = previous;
            self.metadata.keychain_cleanup_pending = cleanup;
            return Err(error);
        }
        Ok(())
    }

    pub(crate) fn auto_unlock(&mut self) -> Result<()> {
        if self.open.is_some()
            || self.needs_setup
            || self.manually_locked
            || self.metadata.source.mode() == Mode::Hardened
        {
            return Ok(());
        }
        // Only an explicit retry can repeat a failed startup attempt, even if
        // the keychain read succeeded and opening the snapshot failed.
        if let Some(error) = self.auto_unlock_error {
            return Err(error);
        }
        let result = self.unlock_device();
        self.auto_unlock_error = result.err();
        result
    }

    fn unlock_device(&mut self) -> Result<()> {
        let raw = self
            .keychain
            .get()?
            .filter(|raw| raw.len() == KEY_BYTES)
            .ok_or(KEYCHAIN)?;
        let key = match &self.metadata.source {
            UnlockSource::Wrapped(slots) => slots.unlock_device(&raw)?,
            _ => provider(raw)?,
        };
        self.open = Some(OpenVault::open(&self.snapshot(), key, true)?);
        Ok(())
    }

    pub(crate) fn retry_device(&mut self) -> Result<()> {
        self.auto_unlock_error = None;
        self.auto_unlock()
    }

    pub(crate) fn unlock(&mut self, passphrase: Zeroizing<String>) -> Result<()> {
        let key = self.metadata.source.derive_key(&passphrase)?;
        drop(passphrase);
        let open_error = match self.metadata.source {
            UnlockSource::Wrapped(_) => UNAVAILABLE,
            _ => INVALID_PASSPHRASE,
        };
        self.open = Some(OpenVault::open(&self.snapshot(), key, true).map_err(|_| open_error)?);
        self.manually_locked = false;
        self.auto_unlock_error = None;
        Ok(())
    }

    pub(crate) fn lock(&mut self) -> bool {
        if !self.status().auto_lock || self.open.take().is_none() {
            return false;
        }
        self.manually_locked = true;
        #[cfg(target_env = "ohos")]
        crate::ssh_auth::ohos_agent::clear();
        true
    }

    pub(crate) fn expire(&mut self, now: Instant) -> bool {
        if self
            .open
            .as_ref()
            .is_some_and(|vault| now.saturating_duration_since(vault.last_used) >= IDLE_TIMEOUT)
        {
            return self.lock();
        }
        false
    }

    fn access(&mut self) -> Result<&mut OpenVault> {
        // Credential consumers (including Agent and MCP) cannot initiate unlock.
        self.expire(Instant::now());
        let vault = self.open.as_mut().ok_or(LOCKED)?;
        vault.last_used = Instant::now();
        Ok(vault)
    }

    pub(crate) fn require_unlocked(&mut self) -> Result<()> {
        self.access().map(|_| ())
    }

    // A device unlock authorizes connection use, but does not prove knowledge of the
    // master password. Verify its slot without changing the active vault session.
    pub(crate) fn verify_password(&mut self, password: &str) -> Result<()> {
        self.require_unlocked()?;
        if !self.status().has_passphrase {
            return Err(INVALID_PASSPHRASE);
        }
        self.upgrade()?;
        self.envelope()?.unlock_password(password).map(drop)
    }

    pub(crate) fn change_mode(
        &mut self,
        mode: Mode,
        password: Option<Zeroizing<String>>,
        current_passphrase: Option<Zeroizing<String>>,
    ) -> Result<()> {
        self.require_unlocked()?;
        let status = self.status();
        let confirm_existing =
            mode == Mode::Hardened && status.mode == Mode::Standard && status.has_passphrase;
        if confirm_existing {
            if password.is_none() {
                return Err(INVALID_PASSPHRASE);
            }
        } else if let Some(password) = password.as_deref() {
            validate_password(password)?;
            if status.has_passphrase {
                self.verify_password(&current_passphrase.ok_or(INVALID_PASSPHRASE)?)?;
            }
        } else if mode == Mode::Hardened && !status.has_passphrase {
            return Err(INVALID_PASSPHRASE);
        }
        self.upgrade()?;
        let mut slots = self.envelope()?.clone();
        let data = &self.open.as_ref().ok_or(LOCKED)?.key;
        if confirm_existing {
            // Confirm the existing fallback before retiring the device key.
            slots.unlock_password(&password.ok_or(INVALID_PASSPHRASE)?)?;
        } else if let Some(password) = password {
            slots.set_password(&password, data)?;
        }
        let mut wrote_device_key = false;
        match mode {
            Mode::Hardened => {
                if !slots.has_password() {
                    return Err(INVALID_PASSPHRASE);
                }
                slots.harden();
            }
            Mode::Standard if slots.mode() != Mode::Standard => {
                let raw = random_key()?;
                slots.set_device(&raw, data)?;
                self.keychain.save(&raw)?;
                wrote_device_key = true;
            }
            _ => {}
        }
        if let Err(error) = self.save_slots(slots) {
            if wrote_device_key {
                self.rollback_staged_device_key();
            }
            return Err(error);
        }
        let _ = self.retry_keychain_cleanup();
        Ok(())
    }

    pub(crate) fn set_auto_lock(&mut self, enabled: bool) -> Result<()> {
        self.require_unlocked()?;
        let mut slots = self.envelope()?.clone();
        if slots.mode() != Mode::Standard || !slots.has_password() {
            return Err(UNAVAILABLE);
        }
        slots.auto_lock = enabled;
        self.save_slots(slots)
    }

    pub(crate) fn save_recovery(&mut self, write: impl FnOnce(&[u8]) -> Result<()>) -> Result<()> {
        self.upgrade()?;
        let mut slots = self.envelope()?.clone();
        let file = slots.generate_recovery(&self.open.as_ref().ok_or(LOCKED)?.key)?;
        // A cancelled or failed save leaves the previous recovery slot in force.
        write(file.as_bytes())?;
        slots.recovery_saved_at = Some(unix_seconds()?);
        self.save_slots(slots)
    }

    pub(crate) fn verify_recovery(&mut self, file: &[u8]) -> Result<()> {
        self.require_unlocked()?;
        self.envelope()?.portable.recover(file).map(drop)
    }

    pub(crate) fn recover(&mut self, file: &[u8], password: &str) -> Result<()> {
        let mut slots = self.envelope()?.clone();
        let key = slots.portable.recover(file)?;
        let vault = OpenVault::open(&self.snapshot(), key, true).map_err(|_| UNAVAILABLE)?;
        slots.set_password(password, &vault.key)?;
        slots.harden();
        self.save_slots(slots)?;
        self.open = Some(vault);
        self.auto_unlock_error = None;
        self.manually_locked = false;
        let _ = self.retry_keychain_cleanup();
        Ok(())
    }

    pub(crate) fn insert(&mut self, input: SecretInput) -> Result<SecretRef> {
        let (kind, bytes) = input.encode()?;
        let id = Uuid::new_v4();
        let created_at = i64::try_from(unix_seconds()?).map_err(|_| UNAVAILABLE)?;
        let vault = self.access()?;
        vault.write(id, bytes)?;
        self.save_snapshot()?;
        Ok(SecretRef {
            id,
            kind,
            created_at,
        })
    }

    pub(crate) fn prune(&mut self, mut keep: impl FnMut(Uuid) -> bool) -> Result<()> {
        let vault = self.open.as_mut().ok_or(LOCKED)?;
        let store = vault.client.store();
        let mut changed = false;
        for path in store.keys().map_err(|_| UNAVAILABLE)? {
            let id = Uuid::from_slice(&path).map_err(|_| UNAVAILABLE)?;
            if !keep(id) {
                vault
                    .client
                    .vault(VAULT)
                    .delete_secret(&path)
                    .map_err(|_| UNAVAILABLE)?;
                store.delete(&path).map_err(|_| UNAVAILABLE)?;
                changed = true;
            }
        }
        if changed {
            self.save_snapshot()?;
        }
        Ok(())
    }

    fn save_snapshot(&self) -> Result<()> {
        let vault = self.open.as_ref().ok_or(LOCKED)?;
        // Persist finalized mode metadata before overwriting the snapshot used to recover a switch.
        self.save_metadata()?;
        publish(
            vault.stage_snapshot(&self.dir, &vault.key)?,
            &self.snapshot(),
        )
    }

    pub(super) fn read_text(&mut self, reference: &SecretRef) -> Result<Zeroizing<String>> {
        let vault = self.access()?;
        vault
            .client
            .get_guards([location(reference.id)], |[data]| {
                let bytes = data.borrow();
                Ok(std::str::from_utf8(&bytes)
                    .ok()
                    .map(|text| Zeroizing::new(text.to_owned())))
            })
            .map_err(|_| MISSING)?
            .ok_or(INVALID_SECRET)
    }
}

fn location(id: Uuid) -> Location {
    Location::generic(VAULT, id.as_bytes().as_slice())
}

fn publish(temp: TempPath, path: &Path) -> Result<()> {
    temp.persist(path).map_err(|_| UNAVAILABLE)?;
    #[cfg(unix)]
    if let Some(dir) = path.parent() {
        // A rename is already visible even if syncing the parent fails.
        let _ = File::open(dir).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

fn file_digest(path: &Path) -> Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut file = File::open(path).map_err(|_| UNAVAILABLE)?;
    io::copy(&mut file, &mut hash).map_err(|_| UNAVAILABLE)?;
    Ok(hash.finalize().into())
}

pub(crate) fn prepare_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir).map_err(|_| UNAVAILABLE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(|_| UNAVAILABLE)?;
    }
    Ok(())
}

pub(crate) fn private_file(path: &Path) -> Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(path).map_err(|_| UNAVAILABLE)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|_| UNAVAILABLE)?;
    }
    Ok(file)
}

#[cfg(test)]
pub(crate) mod tests;
