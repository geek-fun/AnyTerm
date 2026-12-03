//! AnyTerm's SQLite metadata and the routes that bind it to the credential vault.
use crate::secrets::{self, Mode, SecretBroker, SecretInput, SecretKind, SecretRef, Status};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;
use zeroize::Zeroizing;

const DB_ERROR: &str = "STORAGE_UNAVAILABLE";
const DB_FILENAME: &str = "anyterm.db";
const DB_VERSION: u32 = 1;
const SCHEMA: &str = "
CREATE TABLE schema_version (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL);
CREATE TABLE keychains (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, username TEXT NOT NULL, kind TEXT NOT NULL
);
CREATE TABLE secret_refs (
    id TEXT PRIMARY KEY, keychain_id TEXT NOT NULL REFERENCES keychains(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('PASSWORD', 'SSH_KEY', 'KEY_PASSPHRASE', 'OTP_SEED')),
    created_at INTEGER NOT NULL, UNIQUE (keychain_id, kind)
);
CREATE TABLE host_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE hosts (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), username TEXT NOT NULL,
    secret_id TEXT NOT NULL REFERENCES keychains(id) ON DELETE RESTRICT,
    group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL
);
CREATE INDEX hosts_keychain ON hosts(secret_id);
CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE host_tags (
    host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE, PRIMARY KEY (host_id, tag_id)
);
CREATE TABLE forwarding_rules (
    id TEXT PRIMARY KEY, host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    kind TEXT NOT NULL, bind_address TEXT NOT NULL, bind_port INTEGER NOT NULL,
    destination_address TEXT, destination_port INTEGER
);
CREATE TABLE connection_history (
    id INTEGER PRIMARY KEY, host_id TEXT REFERENCES hosts(id) ON DELETE SET NULL,
    connected_at INTEGER NOT NULL DEFAULT (unixepoch())
);";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostTarget {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub secret_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Host {
    pub id: String,
    pub name: String,
    #[serde(flatten)]
    pub target: HostTarget,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SaveKeychain {
    id: String,
    name: String,
    #[serde(rename = "type")]
    kind: SecretKind,
    #[serde(default)]
    username: String,
    material: Option<SecretInput>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Keychain {
    id: String,
    name: String,
    username: String,
    #[serde(rename = "type")]
    kind: SecretKind,
    secret_ref: SecretRef,
}

fn kind_name(kind: SecretKind) -> &'static str {
    match kind {
        SecretKind::Password => "PASSWORD",
        SecretKind::SshKey => "SSH_KEY",
        SecretKind::KeyPassphrase => "KEY_PASSPHRASE",
        SecretKind::OtpSeed => "OTP_SEED",
    }
}

fn read_kind(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<SecretKind> {
    match row.get_ref(column)?.as_str()? {
        "PASSWORD" => Ok(SecretKind::Password),
        "SSH_KEY" => Ok(SecretKind::SshKey),
        "KEY_PASSPHRASE" => Ok(SecretKind::KeyPassphrase),
        "OTP_SEED" => Ok(SecretKind::OtpSeed),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

fn read_host(row: &rusqlite::Row<'_>) -> rusqlite::Result<Host> {
    Ok(Host {
        id: row.get(0)?,
        name: row.get(1)?,
        target: HostTarget {
            host: row.get(2)?,
            port: row.get(3)?,
            username: row.get(4)?,
            secret_id: row.get(5)?,
        },
    })
}

fn read_keychain(row: &rusqlite::Row<'_>) -> rusqlite::Result<Keychain> {
    let id: String = row.get(4)?;
    let id = Uuid::parse_str(&id).map_err(|_| rusqlite::Error::InvalidQuery)?;
    let kind = read_kind(row, 3)?;
    Ok(Keychain {
        id: row.get(0)?,
        name: row.get(1)?,
        username: row.get(2)?,
        kind,
        secret_ref: SecretRef {
            id,
            kind,
            created_at: row.get(5)?,
        },
    })
}

fn open_db(path: &Path) -> Result<Connection> {
    secrets::private_file(path)?;
    let mut db = Connection::open(path).map_err(|_| DB_ERROR)?;
    db.pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| DB_ERROR)?;
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|_| DB_ERROR)?;
    let tables: u32 = tx
        .query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type = 'table'",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    if tables == 0 {
        tx.execute_batch(SCHEMA).map_err(|_| DB_ERROR)?;
        tx.execute("INSERT INTO schema_version VALUES (1, ?1)", [DB_VERSION])
            .map_err(|_| DB_ERROR)?;
    }
    if tx
        .query_row(
            "SELECT version FROM schema_version WHERE id = 1",
            [],
            |row| row.get::<_, u32>(0),
        )
        .map_err(|_| DB_ERROR)?
        != DB_VERSION
    {
        return Err("STORAGE_SCHEMA_UNSUPPORTED");
    }
    tx.commit().map_err(|_| DB_ERROR)?;
    Ok(db)
}

pub(crate) struct Storage {
    db: Connection,
    broker: SecretBroker,
}

const KEYCHAIN_SELECT: &str = "SELECT k.id, k.name, k.username, k.kind, s.id, s.created_at
    FROM keychains k JOIN secret_refs s ON s.keychain_id = k.id AND s.kind = k.kind";

impl Storage {
    fn open(dir: PathBuf, service: String) -> Result<Self> {
        secrets::prepare_dir(&dir)?;
        let db = open_db(&dir.join(DB_FILENAME))?;
        let has_credentials = db
            .query_row("SELECT EXISTS(SELECT 1 FROM secret_refs)", [], |row| {
                row.get(0)
            })
            .map_err(|_| DB_ERROR)?;
        let mut broker = SecretBroker::open(dir, service, has_credentials)?;
        let _ = broker.retry_keychain_cleanup();
        Ok(Self { db, broker })
    }

    pub(crate) fn hosts(&self) -> Result<Vec<Host>> {
        let mut statement = self
            .db
            .prepare(
                "SELECT id, name, host, port, username, secret_id FROM hosts ORDER BY name, id",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = statement.query_map([], read_host).map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    pub(crate) fn host(&self, id: &str) -> Result<Host> {
        self.db
            .query_row(
                "SELECT id, name, host, port, username, secret_id FROM hosts WHERE id = ?1",
                [id],
                read_host,
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or("SSH_HOST_NOT_FOUND")
    }

    fn save_host(&self, host: Host) -> Result<()> {
        let target = host.target;
        if host.id.is_empty()
            || host.name.trim().is_empty()
            || target.host.trim().is_empty()
            || target.port == 0
        {
            return Err("SSH_HOST_INVALID");
        }
        self.keychain(&target.secret_id)?;
        self.db
            .execute(
                "INSERT INTO hosts (id, name, host, port, username, secret_id)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT (id) DO UPDATE SET name = excluded.name, host = excluded.host,
            port = excluded.port, username = excluded.username, secret_id = excluded.secret_id",
                params![
                    host.id,
                    host.name,
                    target.host,
                    target.port,
                    target.username,
                    target.secret_id
                ],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(())
    }

    fn keychains(&self) -> Result<Vec<Keychain>> {
        let mut statement = self
            .db
            .prepare(&format!("{KEYCHAIN_SELECT} ORDER BY k.name, k.id"))
            .map_err(|_| DB_ERROR)?;
        let rows = statement
            .query_map([], read_keychain)
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    pub(crate) fn keychain(&self, id: &str) -> Result<Keychain> {
        self.db
            .query_row(
                &format!("{KEYCHAIN_SELECT} WHERE k.id = ?1"),
                [id],
                read_keychain,
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or("SSH_CREDENTIAL_MISSING")
    }

    fn save_keychain(&mut self, input: SaveKeychain) -> Result<Keychain> {
        if input.id.is_empty()
            || input.name.trim().is_empty()
            || !matches!(input.kind, SecretKind::Password | SecretKind::SshKey)
            || (input.kind == SecretKind::Password && input.username.trim().is_empty())
        {
            return Err(secrets::INVALID_SECRET);
        }
        self.broker.require_unlocked()?;
        let previous = match self.keychain(&input.id) {
            Ok(keychain) => Some(keychain),
            Err("SSH_CREDENTIAL_MISSING") => None,
            Err(error) => return Err(error),
        };
        let reference = match input.material {
            Some(material) if material.kind() == input.kind => Some(self.broker.insert(material)?),
            None if previous.as_ref().is_some_and(|old| old.kind == input.kind) => None,
            _ => return Err(secrets::INVALID_SECRET),
        };

        // Publish immutable vault records before SQLite can point at them. If the transaction
        // fails, the existing reference stays usable and the orphan is collected on unlock.
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        tx.execute("INSERT INTO keychains (id, name, username, kind) VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT (id) DO UPDATE SET name = excluded.name, username = excluded.username, kind = excluded.kind",
            params![input.id, input.name, input.username, kind_name(input.kind)]).map_err(|_| DB_ERROR)?;
        if let Some(reference) = reference {
            tx.execute("DELETE FROM secret_refs WHERE keychain_id = ?1 AND kind IN ('PASSWORD', 'SSH_KEY')",
                [&input.id]).map_err(|_| DB_ERROR)?;
            tx.execute("INSERT INTO secret_refs (id, keychain_id, kind, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![reference.id.to_string(), input.id, kind_name(reference.kind), reference.created_at],
            ).map_err(|_| DB_ERROR)?;
        }
        tx.commit().map_err(|_| DB_ERROR)?;
        let _ = self.prune();
        self.keychain(&input.id)
    }

    fn remove_keychain(&mut self, id: &str) -> Result<()> {
        self.broker.require_unlocked()?;
        let in_use: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM hosts WHERE secret_id = ?1)",
                [id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if in_use {
            return Err("SSH_KEYCHAIN_IN_USE");
        }
        self.db
            .execute("DELETE FROM keychains WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        let _ = self.prune();
        Ok(())
    }

    fn prune(&mut self) -> Result<()> {
        let mut statement = self
            .db
            .prepare("SELECT id FROM secret_refs")
            .map_err(|_| DB_ERROR)?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|_| DB_ERROR)?;
        let mut keep = HashSet::new();
        for id in ids {
            keep.insert(Uuid::parse_str(&id.map_err(|_| DB_ERROR)?).map_err(|_| DB_ERROR)?);
        }
        self.broker.prune(|id| keep.contains(&id))
    }

    pub(crate) fn ssh_principal(&self, target: &HostTarget) -> Result<(String, SecretRef)> {
        let credential = self.keychain(&target.secret_id)?;
        if credential.kind != SecretKind::Password {
            return Err("SSH_KEY_UNSUPPORTED");
        }
        let username = if credential.username.is_empty() {
            target.username.clone()
        } else {
            credential.username
        };
        if username.is_empty() {
            return Err("SSH_CREDENTIAL_MISSING");
        }
        Ok((username, credential.secret_ref))
    }

    pub(crate) fn require_unlocked(&mut self) -> Result<()> {
        self.broker.require_unlocked()
    }
}

#[derive(Default)]
pub(crate) struct Runtime {
    storage: Mutex<Option<Storage>>,
    pending_screen_lock: AtomicBool,
}

impl Runtime {
    fn apply_screen_lock(&self, storage: &mut Storage) -> bool {
        self.pending_screen_lock.swap(false, Ordering::AcqRel) && storage.broker.lock()
    }
}

fn app_dir(app: &AppHandle) -> Result<PathBuf> {
    app.path().app_data_dir().map_err(|_| DB_ERROR)
}

pub(crate) fn known_hosts_path(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_dir(app)?;
    secrets::prepare_dir(&dir)?;
    let path = dir.join("known_hosts");
    secrets::private_file(&path)?;
    Ok(path)
}

pub(crate) fn with<T>(
    app: &AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<T>,
) -> Result<T> {
    with_status(app, operation).map(|(value, _)| value)
}

fn with_status<T>(
    app: &AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<T>,
) -> Result<(T, Status)> {
    let runtime = app.state::<Runtime>();
    let mut state = runtime.storage.lock().map_err(|_| DB_ERROR)?;
    if state.is_none() {
        let service = format!("{}.vault", app.config().identifier);
        *state = Some(Storage::open(app_dir(app)?, service)?);
    }
    let storage = state.as_mut().ok_or(DB_ERROR)?;
    let before = storage.broker.status();
    runtime.apply_screen_lock(storage);
    storage.broker.expire(Instant::now());
    let result = operation(storage);
    runtime.apply_screen_lock(storage);
    let after = storage.broker.status();
    if before != after {
        let _ = app.emit("credential-vault-status", after);
    }
    result.map(|value| (value, after))
}

pub(crate) async fn blocking<T: Send + 'static>(
    app: AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    blocking_with_status(app, operation)
        .await
        .map(|(value, _)| value)
}

async fn blocking_with_status<T: Send + 'static>(
    app: AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<T> + Send + 'static,
) -> std::result::Result<(T, Status), String> {
    tokio::task::spawn_blocking(move || with_status(&app, operation))
        .await
        .map_err(|_| DB_ERROR)?
        .map_err(str::to_owned)
}

async fn vault_action(
    app: AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<()> + Send + 'static,
) -> std::result::Result<Status, String> {
    blocking_with_status(app, operation)
        .await
        .map(|(_, status)| status)
}

pub(crate) async fn password(
    app: AppHandle,
    reference: SecretRef,
) -> std::result::Result<Zeroizing<String>, String> {
    let (password, status) = blocking_with_status(app, move |storage| {
        let exists: bool = storage
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM secret_refs WHERE id = ?1 AND kind = 'PASSWORD')",
                [reference.id.to_string()],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if !exists {
            return Err("SSH_CREDENTIAL_MISSING");
        }
        storage.broker.password(&reference)
    })
    .await?;
    if status.locked {
        return Err(secrets::LOCKED.into());
    }
    Ok(password)
}

pub(crate) fn record_connection(app: AppHandle, host_id: String) {
    tauri::async_runtime::spawn_blocking(move || {
        let _ = with(&app, |storage| {
            storage
                .db
                .execute(
                    "INSERT INTO connection_history (host_id) SELECT id FROM hosts WHERE id = ?1",
                    [host_id],
                )
                .map_err(|_| DB_ERROR)?;
            Ok(())
        });
    });
}

pub(crate) fn start(app: AppHandle) {
    crate::screen_lock::watch(&app);
    tauri::async_runtime::spawn(async move {
        // Standard mode attempts to open at startup. Metadata remains available if the keychain is locked.
        let _ = vault_status(app.clone()).await;
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            interval.tick().await;
            let runtime = app.state::<Runtime>();
            let Ok(mut state) = runtime.storage.try_lock() else {
                continue;
            };
            if let Some(storage) = state.as_mut() {
                if storage.broker.expire(Instant::now()) {
                    let _ = app.emit("credential-vault-status", storage.broker.status());
                }
            }
        }
    });
}

pub(crate) fn lock_on_screen_event(app: &AppHandle) {
    // Make the lock visible to queued credential requests before leaving the native event loop.
    app.state::<Runtime>()
        .pending_screen_lock
        .store(true, Ordering::Release);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let runtime = app.state::<Runtime>();
        let Ok(mut state) = runtime.storage.lock() else {
            return;
        };
        if let Some(storage) = state.as_mut() {
            if runtime.apply_screen_lock(storage) {
                let _ = app.emit("credential-vault-status", storage.broker.status());
            }
        }
    });
}

#[tauri::command]
pub(crate) async fn vault_status(app: AppHandle) -> std::result::Result<Status, String> {
    vault_action(app, |storage| {
        let before = storage.broker.status();
        storage.broker.auto_unlock()?;
        if before != storage.broker.status() {
            let _ = storage.prune();
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_unlock(
    app: AppHandle,
    passphrase: Zeroizing<String>,
) -> std::result::Result<Status, String> {
    vault_action(app, move |storage| {
        storage.broker.unlock(passphrase)?;
        let _ = storage.prune();
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_lock(app: AppHandle) -> std::result::Result<Status, String> {
    vault_action(app, |storage| {
        storage.broker.lock();
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_change_mode(
    app: AppHandle,
    mode: Mode,
    passphrase: Option<Zeroizing<String>>,
) -> std::result::Result<Status, String> {
    vault_action(app, move |storage| {
        storage.broker.change_mode(mode, passphrase)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_retry_keychain_cleanup(
    app: AppHandle,
) -> std::result::Result<Status, String> {
    vault_action(app, |storage| {
        storage.broker.retry_keychain_cleanup()?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn list_hosts(app: AppHandle) -> std::result::Result<Vec<Host>, String> {
    blocking(app, |storage| storage.hosts()).await
}

#[tauri::command]
pub(crate) async fn save_host(app: AppHandle, host: Host) -> std::result::Result<(), String> {
    blocking(app, move |storage| storage.save_host(host)).await
}

#[tauri::command]
pub(crate) async fn remove_host(app: AppHandle, id: String) -> std::result::Result<(), String> {
    blocking(app, move |storage| {
        storage
            .db
            .execute("DELETE FROM hosts WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn list_keychains(app: AppHandle) -> std::result::Result<Vec<Keychain>, String> {
    blocking(app, |storage| storage.keychains()).await
}

#[tauri::command]
pub(crate) async fn save_keychain(
    app: AppHandle,
    keychain: SaveKeychain,
) -> std::result::Result<Keychain, String> {
    blocking(app, move |storage| storage.save_keychain(keychain)).await
}

#[tauri::command]
pub(crate) async fn remove_keychain(app: AppHandle, id: String) -> std::result::Result<(), String> {
    blocking(app, move |storage| storage.remove_keychain(&id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::tests::MemoryKeychain;

    const FIXTURE: &str = "plain-schema-regression-fixture";

    #[test]
    fn sqlite_references_vault_records_and_does_not_store_credential_material() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
        };
        let version: u32 = storage
            .db
            .query_row("SELECT version FROM schema_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, DB_VERSION);
        let input = |name: &str, password: Option<&str>| SaveKeychain {
            id: "keychain".into(),
            name: name.into(),
            kind: SecretKind::Password,
            username: "operator".into(),
            material: password.map(|password| SecretInput::Password {
                password: password.to_owned().into(),
            }),
        };
        let key = storage
            .save_keychain(input("Original", Some(FIXTURE)))
            .unwrap();
        let edited = storage.save_keychain(input("Renamed", None)).unwrap();
        assert_eq!(edited.secret_ref.id, key.secret_ref.id);
        let serialized = serde_json::to_string(&edited).unwrap();
        assert!(!serialized.contains(FIXTURE));
        assert!(!serialized.contains("\"password\""));
        let host = Host {
            id: "host".into(),
            name: "Example".into(),
            target: HostTarget {
                host: "host.example".into(),
                port: 22,
                username: "fallback".into(),
                secret_id: key.id,
            },
        };
        let (username, reference) = storage.ssh_principal(&host.target).unwrap();
        assert_eq!(username, "operator");
        assert_eq!(
            storage.broker.password(&reference).unwrap().as_str(),
            FIXTURE
        );
        storage.save_host(host).unwrap();
        assert_eq!(
            storage.remove_keychain("keychain"),
            Err("SSH_KEYCHAIN_IN_USE")
        );
        let replacement = storage
            .save_keychain(input("Renamed", Some("replacement")))
            .unwrap();
        assert_ne!(replacement.secret_ref.id, key.secret_ref.id);
        assert!(storage.broker.password(&reference).is_err());
        drop(storage);
        for name in [DB_FILENAME, "vault.snap", "vault.meta.json"] {
            let data = std::fs::read(dir.path().join(name)).unwrap();
            let content = String::from_utf8_lossy(&data);
            assert!(!content.contains(FIXTURE));
            assert!(!content.contains("replacement"));
        }

        let db = open_db(&path).unwrap();
        db.execute("UPDATE schema_version SET version = 999", [])
            .unwrap();
        drop(db);
        assert_eq!(open_db(&path).unwrap_err(), "STORAGE_SCHEMA_UNSUPPORTED");
    }
}
