use super::*;
use envelope::INVALID_RECOVERY;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};

#[derive(Clone, Default)]
pub(crate) struct MemoryKeychain {
    key: Arc<Mutex<Option<Zeroizing<Vec<u8>>>>>,
    reads: Arc<AtomicUsize>,
}

impl Keychain for MemoryKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        Ok(self.key.lock().unwrap().clone())
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        *self.key.lock().unwrap() = Some(Zeroizing::new(key.to_vec()));
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        self.key.lock().unwrap().take();
        Ok(())
    }
}

impl MemoryKeychain {
    pub(crate) fn open_broker(&self, dir: &Path, has_credentials: bool) -> SecretBroker {
        let mut broker =
            SecretBroker::with_keychain(dir.to_owned(), Box::new(self.clone()), has_credentials)
                .unwrap();
        if broker.status().needs_setup {
            broker
                .setup(Mode::Standard, PASSPHRASE.to_string().into())
                .unwrap();
        }
        broker
    }
}

pub(crate) const PASSPHRASE: &str = "fixture only passphrase";
const PASSWORD: &str = "fixture-only SSH password";

fn sample() -> SecretInput {
    SecretInput::Password {
        password: PASSWORD.to_owned().into(),
    }
}

#[test]
fn device_unlock_does_not_authorize_password_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.open_broker(dir.path(), false);
    let replacement = || Some(Zeroizing::new("another fixture password".to_owned()));
    for current in [None, replacement()] {
        assert_eq!(
            broker.change_mode(Mode::Standard, replacement(), current),
            Err(INVALID_PASSPHRASE)
        );
    }
    broker.verify_password(PASSPHRASE).unwrap();
    broker
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
        .unwrap();
    for mode in [Mode::Hardened, Mode::Standard] {
        assert_eq!(
            broker.change_mode(mode, replacement(), None),
            Err(INVALID_PASSPHRASE)
        );
    }
    assert!(broker.status().mode == Mode::Hardened);
    broker.verify_password(PASSPHRASE).unwrap();
}

#[test]
fn standard_and_hardened_share_one_snapshot_and_relock() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = MemoryKeychain::default();
    let mut broker = keychain.open_broker(dir.path(), false);
    broker.auto_unlock().unwrap();
    let reference = broker.insert(sample()).unwrap();
    assert_eq!(keychain.get().unwrap().unwrap().len(), KEY_BYTES);
    assert!(!String::from_utf8_lossy(&fs::read(broker.snapshot()).unwrap()).contains(PASSWORD));
    broker
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
        .unwrap();
    assert!(keychain.get().unwrap().is_none());
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
    let last_used = broker.open.as_ref().unwrap().last_used;
    assert!(!broker.expire(last_used + IDLE_TIMEOUT - Duration::from_secs(1)));
    assert!(broker.expire(last_used + IDLE_TIMEOUT));
    assert!(broker.open.is_none());
    assert_eq!(broker.read_text(&reference).unwrap_err(), LOCKED);
    drop(broker);

    let mut broker = keychain.open_broker(dir.path(), true);
    broker.auto_unlock().unwrap();
    assert!(broker.status().locked);
    assert_eq!(
        broker.unlock("wrong passphrase".to_owned().into()),
        Err(INVALID_PASSPHRASE)
    );
    assert!(broker.status().locked);
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
    assert!(broker.lock());
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    broker.change_mode(Mode::Standard, None, None).unwrap();
    assert!(keychain.get().unwrap().is_some());
    assert_eq!(
        broker.change_mode(
            Mode::Hardened,
            Some("incorrect password".to_owned().into()),
            None
        ),
        Err(INVALID_PASSPHRASE)
    );
    assert!(broker.status().mode == Mode::Standard);
    broker
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
        .unwrap();
    broker.change_mode(Mode::Standard, None, None).unwrap();
    let meta = fs::read_to_string(dir.path().join("vault.meta.json")).unwrap();
    assert!(!meta.contains(PASSPHRASE));
    assert!(!meta.contains(PASSWORD));
    drop(broker);

    let mut broker = keychain.open_broker(dir.path(), true);
    broker.auto_unlock().unwrap();
    assert!(!broker.status().locked);
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn recovery_selects_the_unlock_source_matching_the_committed_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = MemoryKeychain::default();
    let mut broker = legacy_standard(&keychain, dir.path());
    let reference = broker.insert(sample()).unwrap();

    let stage_hardened = |broker: &mut SecretBroker| {
        let source = UnlockSource::Hardened(Kdf::new().unwrap());
        let key = source.derive_key(PASSPHRASE).unwrap();
        let temp = broker
            .open
            .as_ref()
            .unwrap()
            .stage_snapshot(&broker.dir, &key)
            .unwrap();
        broker.metadata.pending = Some(Transition {
            source,
            snapshot_digest: file_digest(&temp).unwrap(),
            initial: false,
        });
        broker.save_metadata().unwrap();
        temp
    };

    // A crash before the snapshot rename leaves the Standard snapshot authoritative.
    let _abandoned = stage_hardened(&mut broker);
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    assert!(broker.status().mode == Mode::Standard);
    broker.auto_unlock().unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);

    // A crash after the rename leaves the staged Hardened parameters authoritative.
    let temp = stage_hardened(&mut broker);
    publish(temp, &broker.snapshot()).unwrap();
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    assert!(broker.status().mode == Mode::Hardened);
    assert!(broker.status().locked);
    assert!(broker.status().keychain_cleanup_pending);
    assert!(keychain.get().unwrap().is_some());
    broker.retry_keychain_cleanup().unwrap();
    assert!(keychain.get().unwrap().is_none());
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn recovery_upgrade_keeps_the_legacy_hardened_password() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = MemoryKeychain::default();
    let mut broker = keychain.fresh(dir.path());
    let source = UnlockSource::Hardened(Kdf::new().unwrap());
    let key = source.derive_key(PASSPHRASE).unwrap();
    broker.metadata.source = source;
    broker.open = Some(OpenVault::open(&broker.snapshot(), key, false).unwrap());
    broker.needs_setup = false;
    let reference = broker.insert(sample()).unwrap();
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    let file = recovery_file(&mut broker);
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    broker.verify_recovery(&file).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
    assert!(keychain.get().unwrap().is_none());
}

fn legacy_standard(keychain: &MemoryKeychain, dir: &Path) -> SecretBroker {
    let mut broker =
        SecretBroker::with_keychain(dir.to_owned(), Box::new(keychain.clone()), false).unwrap();
    let raw = random_key().unwrap();
    keychain.save(&raw).unwrap();
    broker.open = Some(OpenVault::open(&broker.snapshot(), provider(raw).unwrap(), false).unwrap());
    broker.needs_setup = false;
    broker.save_snapshot().unwrap();
    broker
}

impl MemoryKeychain {
    fn fresh(&self, dir: &Path) -> SecretBroker {
        SecretBroker::with_keychain(dir.to_owned(), Box::new(self.clone()), false).unwrap()
    }
}

fn recovery_file(broker: &mut SecretBroker) -> Zeroizing<Vec<u8>> {
    let mut data = Zeroizing::new(Vec::new());
    broker
        .save_recovery(|bytes| {
            data.extend_from_slice(bytes);
            Ok(())
        })
        .unwrap();
    data
}

const NEW_PASSWORD: &str = "changed fixture password";

#[test]
fn setup_is_explicit_and_hardened_never_writes_the_device_key() {
    let dir = tempfile::tempdir().unwrap();
    let keychain = MemoryKeychain::default();
    let mut broker = keychain.fresh(dir.path());
    broker.auto_unlock().unwrap();
    assert!(broker.status().needs_setup);
    assert_eq!(broker.insert(sample()).err(), Some(LOCKED));
    for mode in [Mode::Standard, Mode::Hardened] {
        for invalid in ["", "             ", "short"] {
            assert_eq!(
                broker.setup(mode, invalid.to_string().into()),
                Err("VAULT_PASSWORD_LENGTH")
            );
            assert!(broker.status().needs_setup && !broker.status().has_passphrase);
            assert!(keychain.get().unwrap().is_none());
        }
    }
    assert!(!broker.snapshot_exists().unwrap());
    broker
        .setup(Mode::Hardened, PASSPHRASE.to_owned().into())
        .unwrap();
    assert!(broker.status().has_passphrase);
    assert!(keychain.get().unwrap().is_none());
    assert_eq!(
        broker.setup(Mode::Standard, PASSPHRASE.to_string().into()),
        Err("VAULT_ALREADY_CONFIGURED")
    );
    let reference = broker.insert(sample()).unwrap();
    assert_eq!(broker.status().recovery_saved_at, None);
    assert!(broker.save_recovery(|_| Err("disk full")).is_err());
    assert_eq!(broker.status().recovery_saved_at, None);
    let first = recovery_file(&mut broker);
    assert!(broker.status().recovery_saved_at.is_some());
    let saved = broker.status();
    broker.verify_recovery(&first).unwrap();
    assert!(broker.status() == saved);
    let before = fs::read(dir.path().join("vault.meta.json")).unwrap();
    assert_eq!(broker.save_recovery(|_| Err("cancelled")), Err("cancelled"));
    assert_eq!(
        fs::read(dir.path().join("vault.meta.json")).unwrap(),
        before
    );
    assert!(saved == broker.status());
    let second = recovery_file(&mut broker);
    assert_eq!(broker.verify_recovery(&first), Err(INVALID_RECOVERY));
    broker.verify_recovery(&second).unwrap();
    let saved_at = broker.status().recovery_saved_at;
    assert_ne!(&*first, &*second);
    let status = serde_json::to_string(&broker.status()).unwrap();
    let meta = fs::read_to_string(dir.path().join("vault.meta.json")).unwrap();
    for secret in [
        PASSPHRASE,
        PASSWORD,
        std::str::from_utf8(&second)
            .unwrap()
            .trim()
            .rsplit(':')
            .next()
            .unwrap(),
    ] {
        assert!(!status.contains(secret) && !meta.contains(secret));
    }
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    assert!(broker.status().locked);
    assert_eq!(broker.status().recovery_saved_at, saved_at);
    assert_eq!(broker.verify_recovery(&second), Err(LOCKED));
    assert_eq!(
        broker.save_recovery(|_| panic!("must be unlocked")),
        Err(LOCKED)
    );
    assert_eq!(broker.recover(&first, NEW_PASSWORD), Err(INVALID_RECOVERY));
    assert_eq!(
        broker.recover(&second, "short"),
        Err("VAULT_PASSWORD_LENGTH")
    );
    assert!(broker.status().locked);
    broker.recover(&second, NEW_PASSWORD).unwrap();
    assert!(broker.lock());
    assert_eq!(
        broker.unlock(PASSPHRASE.to_owned().into()),
        Err(INVALID_PASSPHRASE)
    );
    broker.unlock(NEW_PASSWORD.to_owned().into()).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn credential_requests_never_initiate_device_unlock() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.open_broker(dir.path(), false);
    let reference = broker.insert(sample()).unwrap();
    broker.set_auto_lock(true).unwrap();
    drop(broker);

    let mut broker = chain.open_broker(dir.path(), true);
    let reads = || chain.reads.load(Ordering::Relaxed);
    assert_eq!(broker.require_unlocked(), Err(LOCKED));
    assert_eq!(broker.read_text(&reference).unwrap_err(), LOCKED);
    assert_eq!(reads(), 0);

    broker.auto_unlock().unwrap();
    for _ in 0..20 {
        broker.auto_unlock().unwrap();
        assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
    }
    assert_eq!(reads(), 1);
    assert!(broker.expire(Instant::now() + IDLE_TIMEOUT));
    broker.auto_unlock().unwrap();
    broker.retry_device().unwrap();
    assert_eq!(broker.read_text(&reference).unwrap_err(), LOCKED);
    assert_eq!(reads(), 1);
}

#[test]
fn device_unlock_failures_wait_for_an_explicit_retry() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.open_broker(dir.path(), false);
    let reference = broker.insert(sample()).unwrap();
    drop(broker);
    let mut broker = chain.open_broker(dir.path(), true);
    let saved_key = chain.key.lock().unwrap().take().unwrap();
    let reads = || chain.reads.load(Ordering::Relaxed);

    assert_eq!(broker.auto_unlock(), Err(KEYCHAIN));
    chain.save(&saved_key).unwrap();
    for _ in 0..20 {
        assert_eq!(broker.auto_unlock(), Err(KEYCHAIN));
        assert_eq!(broker.require_unlocked(), Err(LOCKED));
    }
    assert_eq!(reads(), 1);

    let offline = dir.path().join("offline.snap");
    fs::rename(broker.snapshot(), &offline).unwrap();
    assert_eq!(broker.retry_device(), Err(UNAVAILABLE));
    assert_eq!(broker.status().auto_unlock_error, Some(UNAVAILABLE));
    fs::rename(offline, broker.snapshot()).unwrap();
    for _ in 0..20 {
        assert_eq!(broker.auto_unlock(), Err(UNAVAILABLE));
        assert_eq!(broker.read_text(&reference).unwrap_err(), LOCKED);
    }
    assert_eq!(reads(), 2);
    broker.retry_device().unwrap();
    assert_eq!(reads(), 3);
    assert_eq!(broker.status().auto_unlock_error, None);
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn standard_with_fallback_relocks_and_survives_device_loss() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.fresh(dir.path());
    broker
        .setup(Mode::Standard, PASSPHRASE.to_string().into())
        .unwrap();
    assert!(broker.status().has_passphrase);
    let reference = broker.insert(sample()).unwrap();
    let file = recovery_file(&mut broker);
    let snapshot = file_digest(&broker.snapshot()).unwrap();
    broker.set_auto_lock(true).unwrap();
    assert!(broker.expire(Instant::now() + IDLE_TIMEOUT));
    broker.auto_unlock().unwrap();
    assert!(broker.status().locked);
    broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
    broker
        .change_mode(
            Mode::Standard,
            Some(NEW_PASSWORD.to_string().into()),
            Some(PASSPHRASE.to_owned().into()),
        )
        .unwrap();
    assert_eq!(file_digest(&broker.snapshot()).unwrap(), snapshot);
    drop(broker);
    let mut broker = chain.open_broker(dir.path(), true);
    broker.auto_unlock().unwrap();
    assert!(!broker.status().locked);
    drop(broker);
    chain.remove().unwrap();
    let mut broker = chain.open_broker(dir.path(), true);
    assert_eq!(broker.auto_unlock(), Err(KEYCHAIN));
    assert_eq!(broker.status().auto_unlock_error, Some(KEYCHAIN));
    assert!(broker.status().recovery_available);
    assert!(broker.unlock(PASSPHRASE.to_string().into()).is_err());
    broker.unlock(NEW_PASSWORD.to_string().into()).unwrap();
    assert!(broker.lock());
    broker.recover(&file, PASSPHRASE).unwrap();
    assert!(broker.status().mode == Mode::Hardened);
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn legacy_device_key_upgrades_and_recovery_survives_switches() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = legacy_standard(&chain, dir.path());
    let reference = broker.insert(sample()).unwrap();
    drop(broker);
    let mut broker = chain.open_broker(dir.path(), true);
    broker.auto_unlock().unwrap();
    assert!(!broker.status().recovery_available && !broker.status().needs_setup);
    let file = recovery_file(&mut broker);
    drop(broker);
    let mut broker = chain.open_broker(dir.path(), true);
    broker.auto_unlock().unwrap();
    broker
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
        .unwrap();
    broker.change_mode(Mode::Standard, None, None).unwrap();
    drop(broker);
    let mut broker = MemoryKeychain::default().open_broker(dir.path(), true);
    assert_eq!(broker.auto_unlock(), Err(KEYCHAIN));
    broker.recover(&file, NEW_PASSWORD).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn portable_header_excludes_device_settings_and_keeps_the_vault_identity() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.open_broker(dir.path(), false);
    let reference = broker.insert(sample()).unwrap();
    let file = recovery_file(&mut broker);
    let header =
        |broker: &SecretBroker| serde_json::to_value(&broker.envelope().unwrap().portable).unwrap();
    let original = header(&broker);
    assert_eq!(original.as_object().unwrap().len(), 3);
    assert_eq!(original["version"], 1);
    assert!(Uuid::parse_str(original["vaultId"].as_str().unwrap()).is_ok());
    assert!(original["recovery"].is_object());
    broker.set_auto_lock(true).unwrap();
    broker
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
        .unwrap();
    broker
        .change_mode(
            Mode::Hardened,
            Some(NEW_PASSWORD.to_owned().into()),
            Some(PASSPHRASE.to_owned().into()),
        )
        .unwrap();
    assert_eq!(original, header(&broker));

    // A matching header and key can reopen encrypted data without the device's unlock slots.
    let portable: envelope::Portable = serde_json::from_value(original.clone()).unwrap();
    let key = portable.recover(&file).unwrap();
    let snapshot = broker.snapshot();
    drop(broker);
    OpenVault::open(&snapshot, key, true).unwrap();
    let mut broker = chain.open_broker(dir.path(), true);
    broker.unlock(NEW_PASSWORD.to_string().into()).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
    let _new_key = recovery_file(&mut broker);
    assert_eq!(original["vaultId"], header(&broker)["vaultId"]);
    assert_ne!(original["recovery"], header(&broker)["recovery"]);
}

#[test]
fn recovery_key_alone_cannot_initialize_an_empty_vault() {
    let first = tempfile::tempdir().unwrap();
    let mut original = MemoryKeychain::default().open_broker(first.path(), false);
    let file = recovery_file(&mut original);
    let other = tempfile::tempdir().unwrap();
    let mut empty = MemoryKeychain::default().fresh(other.path());
    assert!(empty.recover(&file, NEW_PASSWORD).is_err());
    assert!(empty.status().needs_setup);
    assert!(!empty.snapshot_exists().unwrap());
}

struct FailingRemoveKeychain(MemoryKeychain);

impl Keychain for FailingRemoveKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        self.0.get()
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        self.0.save(key)
    }

    fn remove(&self) -> Result<()> {
        Err(KEYCHAIN)
    }
}

#[test]
fn upgrade_preserves_keychain_cleanup_and_hardened_password_change_ignores_keychain_errors() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    chain.save(&random_key().unwrap()).unwrap();
    let mut broker = SecretBroker::with_keychain(
        dir.path().to_owned(),
        Box::new(FailingRemoveKeychain(chain.clone())),
        false,
    )
    .unwrap();
    let source = UnlockSource::Hardened(Kdf::new().unwrap());
    let key = source.derive_key(PASSPHRASE).unwrap();
    broker.metadata.source = source;
    broker.metadata.keychain_cleanup_pending = true;
    broker.open = Some(OpenVault::open(&broker.snapshot(), key, false).unwrap());
    broker.needs_setup = false;
    let reference = broker.insert(sample()).unwrap();

    // Upgrading v1 Hardened to v2 via save_recovery must preserve pending keychain cleanup.
    let _file = recovery_file(&mut broker);
    assert!(broker.status().keychain_cleanup_pending);

    // Changing master password in Hardened mode must succeed even when keychain removal fails.
    broker
        .change_mode(
            Mode::Hardened,
            Some(NEW_PASSWORD.to_owned().into()),
            Some(PASSPHRASE.to_owned().into()),
        )
        .unwrap();
    assert!(broker.status().keychain_cleanup_pending);
    assert!(broker.lock());
    broker.unlock(NEW_PASSWORD.to_owned().into()).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);

    // Switching back to Standard overwrites the keychain slot and clears cleanup_pending.
    broker.change_mode(Mode::Standard, None, None).unwrap();
    assert!(!broker.status().keychain_cleanup_pending);
}

#[test]
fn v2_unlock_and_recover_distinguish_snapshot_errors_and_accept_bom() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = chain.fresh(dir.path());
    broker
        .setup(Mode::Hardened, PASSPHRASE.to_owned().into())
        .unwrap();
    let reference = broker.insert(sample()).unwrap();
    let file = recovery_file(&mut broker);
    let mut bom_file = Vec::from(b"\xef\xbb\xbf".as_slice());
    bom_file.extend_from_slice(&file);
    broker.verify_recovery(&bom_file).unwrap();
    assert!(broker.lock());

    let offline = dir.path().join("offline.snap");
    fs::rename(broker.snapshot(), &offline).unwrap();
    assert_eq!(
        broker.unlock("wrong password".to_owned().into()),
        Err(INVALID_PASSPHRASE)
    );
    assert_eq!(
        broker.unlock(PASSPHRASE.to_owned().into()),
        Err(UNAVAILABLE)
    );
    assert_eq!(broker.recover(&bom_file, NEW_PASSWORD), Err(UNAVAILABLE));

    fs::rename(offline, broker.snapshot()).unwrap();
    broker.recover(&bom_file, NEW_PASSWORD).unwrap();
    assert_eq!(broker.read_text(&reference).unwrap().as_str(), PASSWORD);
}

#[test]
fn invalid_mode_change_keeps_v1_and_aborted_initial_standard_schedules_cleanup() {
    let dir = tempfile::tempdir().unwrap();
    let chain = MemoryKeychain::default();
    let mut broker = legacy_standard(&chain, dir.path());
    assert_eq!(
        broker.change_mode(Mode::Hardened, Some("short".to_owned().into()), None),
        Err("VAULT_PASSWORD_LENGTH")
    );
    assert_eq!(broker.metadata.version, 1);
    drop(broker);

    // Simulate a crash during initial Standard setup after saving the device key and metadata
    // journal, before renaming vault.snap into place.
    let fresh_dir = tempfile::tempdir().unwrap();
    let fresh_chain = MemoryKeychain::default();
    fresh_chain.save(&random_key().unwrap()).unwrap();
    let mut slots = Envelope::new();
    let data = provider(random_key().unwrap()).unwrap();
    slots.set_password(PASSPHRASE, &data).unwrap();
    slots.set_device(&random_key().unwrap(), &data).unwrap();
    let meta = Metadata {
        version: 1,
        source: UnlockSource::Standard,
        pending: Some(Transition {
            source: UnlockSource::Wrapped(Box::new(slots)),
            snapshot_digest: [0; 32],
            initial: true,
        }),
        keychain_cleanup_pending: false,
    };
    fs::write(
        fresh_dir.path().join("vault.meta.json"),
        serde_json::to_vec(&meta).unwrap(),
    )
    .unwrap();
    let mut recovered = fresh_chain.fresh(fresh_dir.path());
    assert!(recovered.status().needs_setup);
    assert!(recovered.status().keychain_cleanup_pending);
    recovered.retry_keychain_cleanup().unwrap();
    assert!(fresh_chain.get().unwrap().is_none());
}
