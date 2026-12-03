use super::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub(crate) struct MemoryKeychain(Arc<Mutex<Option<Zeroizing<Vec<u8>>>>>);

impl Keychain for MemoryKeychain {
    fn get(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(self.0.lock().unwrap().clone())
    }

    fn save(&self, key: &[u8]) -> Result<()> {
        *self.0.lock().unwrap() = Some(Zeroizing::new(key.to_vec()));
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        self.0.lock().unwrap().take();
        Ok(())
    }
}

impl MemoryKeychain {
    pub(crate) fn open_broker(&self, dir: &Path, has_credentials: bool) -> SecretBroker {
        SecretBroker::with_keychain(dir.to_owned(), Box::new(self.clone()), has_credentials)
            .unwrap()
    }
}

const PASSPHRASE: &str = "fixture only passphrase";
const PASSWORD: &str = "fixture-only SSH password";

fn sample() -> SecretInput {
    SecretInput::Password {
        password: PASSWORD.to_owned().into(),
    }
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
        .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()))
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
    broker.change_mode(Mode::Standard, None).unwrap();
    assert!(keychain.get().unwrap().is_some());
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
    let mut broker = keychain.open_broker(dir.path(), false);
    let reference = broker.insert(sample()).unwrap();

    let stage_hardened = |broker: &mut SecretBroker| {
        let source = UnlockSource::hardened().unwrap();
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
        });
        broker.save_metadata().unwrap();
        temp
    };

    // A crash before the snapshot rename leaves the Standard snapshot authoritative.
    let _abandoned = stage_hardened(&mut broker);
    drop(broker);
    let mut broker = keychain.open_broker(dir.path(), true);
    assert!(broker.status().mode == Mode::Standard);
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
