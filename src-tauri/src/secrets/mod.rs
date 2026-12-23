//! Rust-only credential storage. The app supplies a directory and a keychain service.
use argon2::{Algorithm, Argon2, ParamsBuilder, Version};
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
const KEYCHAIN: &str = "VAULT_KEYCHAIN_UNAVAILABLE";
const INVALID_PASSPHRASE: &str = "VAULT_INVALID_PASSPHRASE";
pub(crate) const MISSING: &str = "VAULT_SECRET_MISSING";
pub(crate) const INVALID_SECRET: &str = "VAULT_INVALID_SECRET";
const CLIENT: &[u8] = b"geekfun-credentials";
const VAULT: &[u8] = b"credentials";
const KEY_BYTES: usize = 32;
const META_VERSION: u32 = 1;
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
    Hardened {
        salt: [u8; 16],
        memory_kib: u32,
        iterations: u32,
        lanes: u32,
    },
}

impl UnlockSource {
    fn hardened() -> Result<Self> {
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).map_err(|_| UNAVAILABLE)?;
        Ok(Self::Hardened {
            salt,
            memory_kib: 64 * 1024,
            iterations: 3,
            lanes: 1,
        })
    }

    fn mode(&self) -> Mode {
        match self {
            Self::Standard => Mode::Standard,
            Self::Hardened { .. } => Mode::Hardened,
        }
    }

    fn derive_key(&self, passphrase: &str) -> Result<KeyProvider> {
        let Self::Hardened {
            salt,
            memory_kib,
            iterations,
            lanes,
        } = self
        else {
            return Err(UNAVAILABLE);
        };
        if passphrase.is_empty() || passphrase.len() > 1024 {
            return Err(INVALID_PASSPHRASE);
        }
        // Bound work before consuming parameters from the plaintext sidecar.
        if !(19 * 1024..=256 * 1024).contains(memory_kib)
            || !(2..=6).contains(iterations)
            || !(1..=4).contains(lanes)
        {
            return Err(UNAVAILABLE);
        }
        let params = ParamsBuilder::new()
            .m_cost(*memory_kib)
            .t_cost(*iterations)
            .p_cost(*lanes)
            .output_len(KEY_BYTES)
            .build()
            .map_err(|_| UNAVAILABLE)?;
        let mut key = Zeroizing::new(vec![0; KEY_BYTES]);
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(passphrase.as_bytes(), salt, &mut key)
            .map_err(|_| UNAVAILABLE)?;
        KeyProvider::try_from(key).map_err(|_| UNAVAILABLE)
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
}

/// Keychain access is injectable so snapshot and recovery tests never touch the user's keychain.
trait Keychain: Send {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn save(&self, key: &[u8]) -> Result<()>;
    fn remove(&self) -> Result<()>;
}

struct OsKeychain(String);

#[cfg(not(target_os = "android"))]
impl OsKeychain {
    fn entry(&self) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.0, "credential-vault-key").map_err(|_| KEYCHAIN)
    }
}

#[cfg(not(target_os = "android"))]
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
        let metadata = match fs::read(dir.join("vault.meta.json")) {
            Ok(bytes) => serde_json::from_slice::<Metadata>(&bytes).map_err(|_| UNAVAILABLE)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound && !has_credentials => Metadata {
                version: META_VERSION,
                source: UnlockSource::Standard,
                pending: None,
                keychain_cleanup_pending: false,
            },
            Err(_) => return Err(UNAVAILABLE),
        };
        let mut broker = Self {
            dir,
            metadata,
            keychain,
            open: None,
            _lock: lock,
        };
        if broker.metadata.version != META_VERSION
            || (has_credentials && !broker.snapshot_exists()?)
            || (broker.status().mode == Mode::Hardened && !broker.snapshot_exists()?)
        {
            return Err(UNAVAILABLE);
        }
        broker.recover_transition()?;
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
                self.metadata.source = pending.source;
                self.metadata.keychain_cleanup_pending =
                    self.metadata.source.mode() == Mode::Hardened;
            }
            Ok(false) => {
                // Switching back to Standard stages a keychain entry before touching the snapshot.
                if pending.source.mode() == Mode::Standard {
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
        Status {
            mode: self.metadata.source.mode(),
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

    fn new_standard_key() -> Result<Zeroizing<Vec<u8>>> {
        let mut key = Zeroizing::new(vec![0; KEY_BYTES]);
        getrandom::fill(&mut key).map_err(|_| UNAVAILABLE)?;
        Ok(key)
    }

    fn standard_key(&self, new: bool) -> Result<KeyProvider> {
        let key = if new {
            let key = Self::new_standard_key()?;
            self.keychain.save(&key)?;
            key
        } else {
            self.keychain
                .get()?
                .filter(|key| key.len() == KEY_BYTES)
                .ok_or(KEYCHAIN)?
        };
        KeyProvider::try_from(key).map_err(|_| UNAVAILABLE)
    }

    pub(crate) fn auto_unlock(&mut self) -> Result<()> {
        if self.open.is_some() || self.metadata.source.mode() == Mode::Hardened {
            return Ok(());
        }
        let exists = self.snapshot_exists()?;
        if !exists {
            self.save_metadata()?;
        }
        let key = self.standard_key(!exists)?;
        let vault = OpenVault::open(&self.snapshot(), key, exists)?;
        if !exists {
            publish(
                vault.stage_snapshot(&self.dir, &vault.key)?,
                &self.snapshot(),
            )?;
        }
        self.open = Some(vault);
        Ok(())
    }

    pub(crate) fn unlock(&mut self, passphrase: Zeroizing<String>) -> Result<()> {
        let key = self.metadata.source.derive_key(&passphrase)?;
        drop(passphrase);
        self.open =
            Some(OpenVault::open(&self.snapshot(), key, true).map_err(|_| INVALID_PASSPHRASE)?);
        Ok(())
    }

    pub(crate) fn lock(&mut self) -> bool {
        self.metadata.source.mode() == Mode::Hardened && self.open.take().is_some()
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
        self.expire(Instant::now());
        self.auto_unlock()?;
        let vault = self.open.as_mut().ok_or(LOCKED)?;
        vault.last_used = Instant::now();
        Ok(vault)
    }

    pub(crate) fn require_unlocked(&mut self) -> Result<()> {
        self.access().map(|_| ())
    }

    pub(crate) fn change_mode(
        &mut self,
        mode: Mode,
        passphrase: Option<Zeroizing<String>>,
    ) -> Result<()> {
        if self.metadata.source.mode() == mode {
            return self.retry_keychain_cleanup();
        }
        self.require_unlocked()?;
        self.retry_keychain_cleanup()?;
        let (source, key, standard_key) = match mode {
            Mode::Standard => {
                let raw = Self::new_standard_key()?;
                let key = KeyProvider::try_from(raw.clone()).map_err(|_| UNAVAILABLE)?;
                (UnlockSource::Standard, key, Some(raw))
            }
            Mode::Hardened => {
                let passphrase = passphrase.ok_or(INVALID_PASSPHRASE)?;
                if passphrase.chars().count() < 12 {
                    return Err(INVALID_PASSPHRASE);
                }
                let source = UnlockSource::hardened()?;
                let key = source.derive_key(&passphrase)?;
                (source, key, None)
            }
        };
        let vault = self.open.as_ref().ok_or(LOCKED)?;
        let temp = vault.stage_snapshot(&self.dir, &key)?;
        self.metadata.pending = Some(Transition {
            source: source.clone(),
            snapshot_digest: file_digest(&temp)?,
        });
        if let Err(error) = self.save_metadata() {
            self.metadata.pending = None;
            return Err(error);
        }
        let commit = (|| -> Result<()> {
            if let Some(raw) = standard_key {
                self.keychain.save(&raw)?;
            }
            publish(temp, &self.snapshot())
        })();
        if let Err(error) = commit {
            self.recover_transition()?;
            let _ = self.retry_keychain_cleanup();
            return Err(error);
        }
        self.metadata.pending = None;
        self.metadata.source = source;
        self.metadata.keychain_cleanup_pending = mode == Mode::Hardened;
        let vault = self.open.as_mut().ok_or(LOCKED)?;
        vault.key = key;
        vault.last_used = Instant::now();
        // The new snapshot is already committed. Retry cleanup from Settings or on restart.
        let _ = self.save_metadata();
        let _ = self.retry_keychain_cleanup();
        Ok(())
    }

    pub(crate) fn insert(&mut self, input: SecretInput) -> Result<SecretRef> {
        let (kind, bytes) = input.encode()?;
        let id = Uuid::new_v4();
        let duration = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| UNAVAILABLE)?;
        let created_at = i64::try_from(duration.as_secs()).map_err(|_| UNAVAILABLE)?;
        let vault = self.access()?;
        vault
            .client
            .vault(VAULT)
            .write_secret(location(id), bytes)
            .map_err(|_| UNAVAILABLE)?;
        // The client store contains only record IDs, enabling recovery of interrupted writes.
        vault
            .client
            .store()
            .insert(id.as_bytes().to_vec(), Vec::new(), None)
            .map_err(|_| UNAVAILABLE)?;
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
