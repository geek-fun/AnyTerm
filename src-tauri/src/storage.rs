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
const DB_VERSION: u32 = 4;
const SCHEMA: &str = "
CREATE TABLE schema_version (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL);
CREATE TABLE keychains (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, username TEXT NOT NULL, kind TEXT NOT NULL
);
CREATE TABLE secret_refs (
    id TEXT PRIMARY KEY, keychain_id TEXT NOT NULL REFERENCES keychains(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('PASSWORD', 'SSH_KEY', 'KEY_PASSPHRASE', 'OTP_SEED')),
    created_at INTEGER NOT NULL, otp_counter INTEGER, UNIQUE (keychain_id, kind)
);
CREATE TABLE host_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE hosts (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), username TEXT NOT NULL,
    secret_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
    auth_method TEXT NOT NULL, identity_file TEXT, agent_socket TEXT, agent_identity TEXT,
    group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL
);
CREATE INDEX hosts_keychain ON hosts(secret_id);
CREATE TABLE route_hops (
    owner_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    hop_kind TEXT NOT NULL CHECK (hop_kind IN ('ssh_host', 'proxy_system', 'proxy_profile')),
    ref_id TEXT,
    PRIMARY KEY (owner_id, position)
);
CREATE INDEX route_hops_ref ON route_hops(hop_kind, ref_id);
CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE host_tags (
    host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE, PRIMARY KEY (host_id, tag_id)
);
CREATE TABLE forwarding_rules (
    id TEXT PRIMARY KEY, host_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    kind TEXT NOT NULL, protocol TEXT, bind_address TEXT NOT NULL, bind_port INTEGER NOT NULL,
    destination_address TEXT, destination_port INTEGER,
    auto_start INTEGER NOT NULL DEFAULT 0, allow_non_loopback INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE connection_history (
    id INTEGER PRIMARY KEY, host_id TEXT REFERENCES hosts(id) ON DELETE SET NULL,
    connected_at INTEGER NOT NULL DEFAULT (unixepoch())
);";
// Keep the IDs and all relationships to hosts when lifting the required keychain constraint.
const MIGRATE_V1: &str = "
ALTER TABLE secret_refs ADD COLUMN otp_counter INTEGER;
CREATE TABLE hosts_v2 (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535), username TEXT NOT NULL,
    secret_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
    auth_method TEXT NOT NULL, identity_file TEXT, agent_socket TEXT, agent_identity TEXT,
    group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL
);
INSERT INTO hosts_v2 (id, name, host, port, username, secret_id, auth_method, group_id)
SELECT h.id, h.name, h.host, h.port, h.username, h.secret_id,
    CASE k.kind WHEN 'SSH_KEY' THEN 'savedKey' ELSE 'password' END, h.group_id
FROM hosts h LEFT JOIN keychains k ON k.id = h.secret_id;
DROP TABLE hosts;
ALTER TABLE hosts_v2 RENAME TO hosts;
CREATE INDEX hosts_keychain ON hosts(secret_id);
UPDATE schema_version SET version = 2 WHERE id = 1;";
const MIGRATE_V2: &str = "
ALTER TABLE hosts ADD COLUMN jump_host_id TEXT REFERENCES hosts(id) ON DELETE RESTRICT;
ALTER TABLE forwarding_rules ADD COLUMN auto_start INTEGER NOT NULL DEFAULT 0;
ALTER TABLE forwarding_rules ADD COLUMN allow_non_loopback INTEGER NOT NULL DEFAULT 0;
UPDATE schema_version SET version = 3 WHERE id = 1;";

const MIGRATE_V3: &str = "
CREATE TABLE route_hops (
    owner_id TEXT NOT NULL REFERENCES hosts(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    hop_kind TEXT NOT NULL CHECK (hop_kind IN ('ssh_host', 'proxy_system', 'proxy_profile')),
    ref_id TEXT,
    PRIMARY KEY (owner_id, position)
);
CREATE INDEX route_hops_ref ON route_hops(hop_kind, ref_id);

WITH RECURSIVE chain(owner_id, ref_id, depth) AS (
    SELECT id, jump_host_id, 1 FROM hosts WHERE jump_host_id IS NOT NULL
    UNION ALL
    SELECT c.owner_id, h.jump_host_id, c.depth + 1
      FROM chain c JOIN hosts h ON h.id = c.ref_id
     WHERE h.jump_host_id IS NOT NULL
)
INSERT INTO route_hops (owner_id, position, hop_kind, ref_id)
    SELECT owner_id, row_number() OVER (PARTITION BY owner_id ORDER BY depth DESC) - 1, 'ssh_host', ref_id
      FROM chain;
ALTER TABLE hosts DROP COLUMN jump_host_id;
ALTER TABLE forwarding_rules ADD COLUMN protocol TEXT;
UPDATE forwarding_rules SET protocol = CASE kind WHEN 'socks5' THEN 'socks5' ELSE 'http_connect' END,
    kind = 'dynamic' WHERE kind IN ('socks5', 'httpConnect');
UPDATE schema_version SET version = 4 WHERE id = 1;";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) enum AuthMethod {
    #[default]
    Password,
    SavedKey,
    KeyFile,
    Agent,
    KeyboardInteractive,
}

impl AuthMethod {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::SavedKey => "savedKey",
            Self::KeyFile => "keyFile",
            Self::Agent => "agent",
            Self::KeyboardInteractive => "keyboardInteractive",
        }
    }
}

#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostTarget {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub secret_id: Option<String>,
    #[serde(default)]
    pub auth_method: AuthMethod,
    pub identity_file: Option<String>,
    pub agent_socket: Option<String>,
    pub agent_identity: Option<String>,
    #[serde(default)]
    pub route_hops: Vec<String>,
    #[serde(default)]
    pub use_system_proxy: bool,
}

impl HostTarget {
    pub(crate) fn normalized(mut self) -> Self {
        self.secret_id = self
            .secret_id
            .filter(|id| !id.is_empty() && self.auth_method != AuthMethod::Agent);
        self.identity_file = self
            .identity_file
            .filter(|_| self.auth_method == AuthMethod::KeyFile);
        self.agent_socket = self
            .agent_socket
            .filter(|path| !path.is_empty() && self.auth_method == AuthMethod::Agent);
        self.agent_identity = self
            .agent_identity
            .filter(|id| !id.is_empty() && self.auth_method == AuthMethod::Agent);
        self
    }
}

#[derive(Clone)]
pub(crate) struct SshCredentials {
    pub username: String,
    pub primary: Option<SecretRef>,
    pub passphrase: Option<SecretRef>,
    pub otp: Option<SecretRef>,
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
    passphrase: Option<Zeroizing<String>>,
    clear_passphrase: Option<bool>,
    otp: Option<crate::otp::Input>,
    clear_otp: Option<bool>,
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
    has_passphrase: bool,
    otp_kind: Option<crate::otp::Kind>,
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
            auth_method: match row.get_ref(6)?.as_str()? {
                "password" => AuthMethod::Password,
                "savedKey" => AuthMethod::SavedKey,
                "keyFile" => AuthMethod::KeyFile,
                "agent" => AuthMethod::Agent,
                "keyboardInteractive" => AuthMethod::KeyboardInteractive,
                _ => return Err(rusqlite::Error::InvalidQuery),
            },
            identity_file: row.get(7)?,
            agent_socket: row.get(8)?,
            agent_identity: row.get(9)?,
            route_hops: Vec::new(),
            use_system_proxy: false,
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
        has_passphrase: row.get(6)?,
        otp_kind: match row.get::<_, Option<bool>>(7)? {
            Some(true) => Some(crate::otp::Kind::Hotp),
            Some(false) => Some(crate::otp::Kind::Totp),
            None => None,
        },
    })
}

fn open_db(path: &Path) -> Result<Connection> {
    secrets::private_file(path)?;
    let mut db = Connection::open(path).map_err(|_| DB_ERROR)?;
    db.pragma_update(None, "foreign_keys", "OFF")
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
    let version: u32 = tx
        .query_row(
            "SELECT version FROM schema_version WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    if !(1..=DB_VERSION).contains(&version) {
        return Err("STORAGE_SCHEMA_UNSUPPORTED");
    }
    if version == 1 {
        tx.execute_batch(MIGRATE_V1).map_err(|_| DB_ERROR)?;
    }
    if version <= 2 {
        tx.execute_batch(MIGRATE_V2).map_err(|_| DB_ERROR)?;
    }
    if version <= 3 {
        tx.execute_batch(MIGRATE_V3).map_err(|_| DB_ERROR)?;
        if tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
                [],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?
        {
            return Err(DB_ERROR);
        }
    }
    tx.commit().map_err(|_| DB_ERROR)?;
    db.pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| DB_ERROR)?;
    Ok(db)
}

pub(crate) struct Storage {
    db: Connection,
    broker: SecretBroker,
}

const KEYCHAIN_SELECT: &str = "SELECT k.id, k.name, k.username, k.kind, s.id, s.created_at,
    p.id IS NOT NULL, CASE WHEN o.id IS NOT NULL THEN o.otp_counter IS NOT NULL END
    FROM keychains k JOIN secret_refs s ON s.keychain_id = k.id AND s.kind = k.kind
    LEFT JOIN secret_refs p ON p.keychain_id = k.id AND p.kind = 'KEY_PASSPHRASE'
    LEFT JOIN secret_refs o ON o.keychain_id = k.id AND o.kind = 'OTP_SEED'";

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
                "SELECT id, name, host, port, username, secret_id, auth_method, identity_file, agent_socket, agent_identity FROM hosts ORDER BY name, id",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = statement.query_map([], read_host).map_err(|_| DB_ERROR)?;
        rows.map(|row| self.read_route(row.map_err(|_| DB_ERROR)?))
            .collect()
    }

    pub(crate) fn host(&self, id: &str) -> Result<Host> {
        let host = self.db
            .query_row(
                "SELECT id, name, host, port, username, secret_id, auth_method, identity_file, agent_socket, agent_identity FROM hosts WHERE id = ?1",
                [id],
                read_host,
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or("SSH_HOST_NOT_FOUND")?;
        self.read_route(host)
    }

    fn read_route(&self, mut host: Host) -> Result<Host> {
        let mut statement = self
            .db
            .prepare(
                "SELECT hop_kind, ref_id FROM route_hops WHERE owner_id = ?1 ORDER BY position",
            )
            .map_err(|_| DB_ERROR)?;
        let mut rows = statement.query([&host.id]).map_err(|_| DB_ERROR)?;
        while let Some(row) = rows.next().map_err(|_| DB_ERROR)? {
            match row
                .get_ref(0)
                .and_then(|value| Ok(value.as_str()?))
                .map_err(|_| DB_ERROR)?
            {
                "ssh_host" => host
                    .target
                    .route_hops
                    .push(row.get(1).map_err(|_| DB_ERROR)?),
                "proxy_system" => host.target.use_system_proxy = true,
                _ => return Err("SSH_ROUTE_UNSUPPORTED"),
            }
        }
        Ok(host)
    }

    fn save_host(&mut self, host: Host) -> Result<()> {
        let target = host.target.normalized();
        if host.id.is_empty()
            || host.name.trim().is_empty()
            || target.host.trim().is_empty()
            || target.port == 0
        {
            return Err("SSH_HOST_INVALID");
        }
        self.ssh_credentials(&target)?;
        self.jump_targets(Some(&host.id), &target.route_hops)?;
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        tx
            .execute(
                "INSERT INTO hosts (id, name, host, port, username, secret_id, auth_method, identity_file, agent_socket, agent_identity)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT (id) DO UPDATE SET name = excluded.name, host = excluded.host,
            port = excluded.port, username = excluded.username, secret_id = excluded.secret_id,
            auth_method = excluded.auth_method, identity_file = excluded.identity_file,
            agent_socket = excluded.agent_socket, agent_identity = excluded.agent_identity",
                params![
                    host.id,
                    host.name,
                    target.host,
                    target.port,
                    target.username,
                    target.secret_id,
                    target.auth_method.name(),
                    target.identity_file,
                    target.agent_socket,
                    target.agent_identity
                ],
            )
            .map_err(|_| DB_ERROR)?;
        tx.execute("DELETE FROM route_hops WHERE owner_id = ?1", [&host.id])
            .map_err(|_| DB_ERROR)?;
        if target.use_system_proxy {
            tx.execute(
                "INSERT INTO route_hops VALUES (?1, 0, 'proxy_system', NULL)",
                [&host.id],
            )
            .map_err(|_| DB_ERROR)?;
        }
        for (index, hop) in target.route_hops.into_iter().enumerate() {
            tx.execute(
                "INSERT INTO route_hops VALUES (?1, ?2, 'ssh_host', ?3)",
                params![
                    host.id,
                    index as i64 + i64::from(target.use_system_proxy),
                    hop
                ],
            )
            .map_err(|_| DB_ERROR)?;
        }
        tx.commit().map_err(|_| DB_ERROR)
    }

    pub(crate) fn jump_targets(
        &self,
        owner: Option<&str>,
        hops: &[String],
    ) -> Result<Vec<HostTarget>> {
        let mut seen = HashSet::new();
        hops.iter()
            .map(|id| {
                if owner == Some(id.as_str()) || !seen.insert(id) {
                    return Err("SSH_JUMP_CYCLE");
                }
                let mut target = self.host(id)?.target;
                target.route_hops.clear();
                target.use_system_proxy = false;
                Ok(target)
            })
            .collect()
    }

    pub(crate) fn forwarding_rules(
        &self,
        host_id: &str,
    ) -> Result<Vec<crate::port_forwarding::SavedRule>> {
        let mut statement = self.db.prepare(
            "SELECT id, kind, bind_address, bind_port, destination_address, destination_port,
                    auto_start, allow_non_loopback, protocol FROM forwarding_rules WHERE host_id = ?1 ORDER BY rowid"
        ).map_err(|_| DB_ERROR)?;
        let rows = statement
            .query_map([host_id], crate::port_forwarding::SavedRule::read)
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    pub(crate) fn save_forwarding_rule(
        &self,
        host_id: &str,
        rule: crate::port_forwarding::SavedRule,
    ) -> Result<()> {
        let count = self.db.execute(
            "INSERT INTO forwarding_rules (id, host_id, kind, bind_address, bind_port,
                       destination_address, destination_port, auto_start, allow_non_loopback, protocol)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (id) DO UPDATE SET kind = excluded.kind, bind_address = excluded.bind_address,
                 bind_port = excluded.bind_port, destination_address = excluded.destination_address,
                 destination_port = excluded.destination_port, auto_start = excluded.auto_start,
                 allow_non_loopback = excluded.allow_non_loopback, protocol = excluded.protocol WHERE host_id = excluded.host_id",
            params![rule.id, host_id, rule.kind_name(), rule.bind_address, rule.bind_port,
                rule.destination_address, rule.destination_port, rule.auto_start, rule.allow_non_loopback, rule.protocol_name()],
        ).map_err(|_| DB_ERROR)?;
        if count == 0 {
            return Err("FORWARD_RULE_NOT_FOUND");
        }
        Ok(())
    }

    pub(crate) fn remove_forwarding_rule(&self, host_id: &str, rule_id: &str) -> Result<()> {
        self.db
            .execute(
                "DELETE FROM forwarding_rules WHERE host_id = ?1 AND id = ?2",
                params![host_id, rule_id],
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
        let same_kind = previous.as_ref().is_some_and(|old| old.kind == input.kind);
        let otp = input.otp.map(crate::otp::Input::prepare).transpose()?;
        if (otp.is_some() || input.clear_otp == Some(true))
            && !matches!(input.kind, SecretKind::Password | SecretKind::OtpSeed)
            || input.clear_otp == Some(true) && input.kind == SecretKind::OtpSeed
            || (input.passphrase.is_some() || input.clear_passphrase == Some(true))
                && input.kind != SecretKind::SshKey
        {
            return Err(secrets::INVALID_SECRET);
        }
        let mut records = Vec::new();
        match (input.material, input.kind) {
            (Some(material), kind) if material.kind() == kind && kind != SecretKind::OtpSeed => {
                records.push((self.broker.insert(material)?, None));
            }
            (None, SecretKind::OtpSeed) if otp.is_some() || same_kind => (),
            (None, _) if same_kind => (),
            _ => return Err(secrets::INVALID_SECRET),
        };
        if let Some((material, counter)) = otp {
            records.push((self.broker.insert(material)?, counter));
        }
        if let Some(passphrase) = input.passphrase {
            records.push((
                self.broker
                    .insert(SecretInput::KeyPassphrase { passphrase })?,
                None,
            ));
        }

        // Publish immutable vault records before SQLite can point at them. If the transaction
        // fails, the existing references stay usable and orphans are collected on unlock.
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        tx.execute("INSERT INTO keychains (id, name, username, kind) VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT (id) DO UPDATE SET name = excluded.name, username = excluded.username, kind = excluded.kind",
            params![input.id, input.name, input.username, kind_name(input.kind)]).map_err(|_| DB_ERROR)?;
        if !same_kind {
            tx.execute(
                "DELETE FROM secret_refs WHERE keychain_id = ?1",
                [&input.id],
            )
            .map_err(|_| DB_ERROR)?;
        }
        for (clear, kind) in [
            (input.clear_otp, SecretKind::OtpSeed),
            (input.clear_passphrase, SecretKind::KeyPassphrase),
        ] {
            if clear == Some(true) {
                tx.execute(
                    "DELETE FROM secret_refs WHERE keychain_id = ?1 AND kind = ?2",
                    params![input.id, kind_name(kind)],
                )
                .map_err(|_| DB_ERROR)?;
            }
        }
        for (reference, counter) in records {
            tx.execute("INSERT INTO secret_refs (id, keychain_id, kind, created_at, otp_counter)
                VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (keychain_id, kind) DO UPDATE SET
                id = excluded.id, created_at = excluded.created_at, otp_counter = excluded.otp_counter",
                params![reference.id.to_string(), input.id, kind_name(reference.kind), reference.created_at, counter],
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

    fn reference(&self, keychain_id: &str, kind: SecretKind) -> Result<Option<SecretRef>> {
        self.db
            .query_row(
                "SELECT id, created_at FROM secret_refs WHERE keychain_id = ?1 AND kind = ?2",
                params![keychain_id, kind_name(kind)],
                |row| {
                    let id: String = row.get(0)?;
                    Ok(SecretRef {
                        id: Uuid::parse_str(&id).map_err(|_| rusqlite::Error::InvalidQuery)?,
                        kind,
                        created_at: row.get(1)?,
                    })
                },
            )
            .optional()
            .map_err(|_| DB_ERROR)
    }

    pub(crate) fn ssh_credentials(&self, target: &HostTarget) -> Result<SshCredentials> {
        let credential = target
            .secret_id
            .as_deref()
            .map(|id| self.keychain(id))
            .transpose()?;
        let kind = credential.as_ref().map(|key| key.kind);
        let valid = match target.auth_method {
            AuthMethod::Password => kind == Some(SecretKind::Password),
            AuthMethod::SavedKey => kind == Some(SecretKind::SshKey),
            AuthMethod::KeyFile => {
                if target
                    .identity_file
                    .as_ref()
                    .is_none_or(|path| !Path::new(path).is_absolute())
                {
                    return Err("SSH_KEY_FILE_INVALID");
                }
                kind.is_none() || kind == Some(SecretKind::KeyPassphrase)
            }
            AuthMethod::Agent => kind.is_none(),
            AuthMethod::KeyboardInteractive => {
                kind.is_none() || matches!(kind, Some(SecretKind::Password | SecretKind::OtpSeed))
            }
        };
        if !valid {
            return Err("SSH_CREDENTIAL_MISSING");
        }
        let username = credential
            .as_ref()
            .filter(|key| {
                // Existing password hosts use their keychain's username.
                !key.username.trim().is_empty()
                    && (target.auth_method == AuthMethod::Password
                        || target.username.trim().is_empty())
            })
            .map_or_else(
                || target.username.trim().to_owned(),
                |key| key.username.clone(),
            );
        if username.is_empty() {
            return Err("SSH_USERNAME_REQUIRED");
        }
        let mut credentials = SshCredentials {
            username,
            primary: None,
            passphrase: None,
            otp: None,
        };
        if let Some(key) = credential {
            if key.kind == SecretKind::SshKey {
                credentials.passphrase = self.reference(&key.id, SecretKind::KeyPassphrase)?;
            } else if key.kind == SecretKind::KeyPassphrase {
                credentials.passphrase = Some(key.secret_ref.clone());
            }
            if target.auth_method == AuthMethod::KeyboardInteractive {
                credentials.otp = self.reference(&key.id, SecretKind::OtpSeed)?;
            }
            credentials.primary = Some(key.secret_ref);
        }
        Ok(credentials)
    }
    fn require_current(&self, reference: &SecretRef) -> Result<()> {
        let exists: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM secret_refs WHERE id = ?1 AND kind = ?2)",
                params![reference.id.to_string(), kind_name(reference.kind)],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        exists.then_some(()).ok_or(secrets::MISSING)
    }

    fn otp_code(&mut self, reference: &SecretRef) -> Result<Zeroizing<String>> {
        let id = reference.id.to_string();
        let tx = self
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| DB_ERROR)?;
        let counter: Option<i64> = tx
            .query_row(
                "SELECT otp_counter FROM secret_refs WHERE id = ?1 AND kind = 'OTP_SEED'",
                [&id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or(secrets::MISSING)?;
        let seed = self.broker.read_text(reference)?;
        let code = crate::otp::current(&seed, counter)?;
        if let Some(counter) = counter {
            let next = counter.checked_add(1).ok_or(crate::otp::INVALID)?;
            tx.execute(
                "UPDATE secret_refs SET otp_counter = ?1 WHERE id = ?2",
                params![next, id],
            )
            .map_err(|_| DB_ERROR)?;
        }
        tx.commit().map_err(|_| DB_ERROR)?;
        Ok(code)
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

pub(crate) async fn read_secret(
    app: AppHandle,
    reference: SecretRef,
) -> std::result::Result<Zeroizing<String>, String> {
    vault_value(app, move |storage| {
        storage.require_current(&reference)?;
        storage.broker.read_text(&reference)
    })
    .await
}

pub(crate) async fn private_key(
    app: AppHandle,
    reference: SecretRef,
) -> std::result::Result<Zeroizing<String>, String> {
    vault_value(app, move |storage| {
        storage.require_current(&reference)?;
        let pair = storage.broker.read_text(&reference)?;
        let (key, _public_key): (Zeroizing<String>, Option<Zeroizing<String>>) =
            serde_json::from_str(&pair).map_err(|_| secrets::INVALID_SECRET)?;
        Ok(key)
    })
    .await
}

pub(crate) async fn otp_code(
    app: AppHandle,
    reference: SecretRef,
) -> std::result::Result<Zeroizing<String>, String> {
    vault_value(app, move |storage| storage.otp_code(&reference)).await
}

async fn vault_value<T: Send + 'static>(
    app: AppHandle,
    operation: impl FnOnce(&mut Storage) -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    let (value, status) = blocking_with_status(app, operation).await?;
    if status.locked {
        return Err(secrets::LOCKED.into());
    }
    Ok(value)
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
pub(crate) async fn remove_host(
    app: AppHandle,
    id: String,
    changes: tauri::State<'_, crate::port_forwarding::RuleChanges>,
) -> std::result::Result<(), String> {
    let hosts = changes.0.lock().await;
    crate::port_forwarding::RuleChanges::ensure_stopped(&hosts, &id, None)?;
    blocking(app, move |storage| {
        let used: bool = storage
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM route_hops WHERE hop_kind = 'ssh_host' AND ref_id = ?1)",
                [&id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if used {
            return Err("SSH_JUMP_IN_USE");
        }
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
            passphrase: None,
            clear_passphrase: None,
            otp: None,
            clear_otp: None,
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
                secret_id: Some(key.id),
                auth_method: AuthMethod::Password,
                identity_file: None,
                agent_socket: None,
                agent_identity: None,
                route_hops: Vec::new(),
                use_system_proxy: false,
            },
        };
        let credentials = storage.ssh_credentials(&host.target).unwrap();
        let reference = credentials.primary.unwrap();
        assert_eq!(credentials.username, "operator");
        assert_eq!(
            storage.broker.read_text(&reference).unwrap().as_str(),
            FIXTURE
        );
        let mut storage = storage;
        storage.save_host(host).unwrap();
        assert_eq!(
            storage.remove_keychain("keychain"),
            Err("SSH_KEYCHAIN_IN_USE")
        );
        let replacement = storage
            .save_keychain(input("Renamed", Some("replacement")))
            .unwrap();
        assert_ne!(replacement.secret_ref.id, key.secret_ref.id);
        assert!(storage.broker.read_text(&reference).is_err());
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
    #[test]
    fn migrates_password_hosts_and_keeps_rows_that_reference_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let db = Connection::open(&path).unwrap();
        db.execute_batch("
            CREATE TABLE schema_version (id INTEGER PRIMARY KEY, version INTEGER);
            INSERT INTO schema_version VALUES (1, 1);
            CREATE TABLE keychains (id TEXT PRIMARY KEY, name TEXT, username TEXT, kind TEXT);
            CREATE TABLE secret_refs (id TEXT PRIMARY KEY, keychain_id TEXT, kind TEXT, created_at INTEGER);
            CREATE TABLE host_groups (id TEXT PRIMARY KEY);
            CREATE TABLE hosts (id TEXT PRIMARY KEY, name TEXT, host TEXT, port INTEGER, username TEXT,
                secret_id TEXT NOT NULL REFERENCES keychains(id), group_id TEXT REFERENCES host_groups(id));
            CREATE TABLE host_tags (host_id TEXT REFERENCES hosts(id) ON DELETE CASCADE);
            CREATE TABLE forwarding_rules (id TEXT PRIMARY KEY, host_id TEXT REFERENCES hosts(id) ON DELETE CASCADE,
                kind TEXT, bind_address TEXT, bind_port INTEGER, destination_address TEXT, destination_port INTEGER);
            CREATE TABLE connection_history (host_id TEXT REFERENCES hosts(id) ON DELETE SET NULL);
            INSERT INTO keychains VALUES ('pw', 'Password', 'operator', 'PASSWORD'), ('key', 'Key', '', 'SSH_KEY');
            INSERT INTO hosts VALUES ('old', 'Existing', 'fixture.test', 22, '', 'pw', NULL),
                                     ('key', 'Existing key', 'fixture.test', 22, 'operator', 'key', NULL);
            INSERT INTO forwarding_rules VALUES ('rule', 'old', 'local', '127.0.0.1', 0, 'localhost', 8080);
            INSERT INTO host_tags VALUES ('old');
            INSERT INTO connection_history VALUES ('old');
        ").unwrap();
        drop(db);

        let db = open_db(&path).unwrap();
        let (password, key): (String, String) = db.query_row(
            "SELECT (SELECT auth_method FROM hosts WHERE id = 'old'), (SELECT auth_method FROM hosts WHERE id = 'key')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).unwrap();
        assert_eq!((password.as_str(), key.as_str()), ("password", "savedKey"));
        let forwarding_flags: (bool, bool) = db
            .query_row(
                "SELECT auto_start, allow_non_loopback FROM forwarding_rules WHERE id = 'rule'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(forwarding_flags, (false, false));
        let bindings: i64 = db
            .query_row(
                "SELECT (SELECT count(*) FROM host_tags WHERE host_id = 'old') +
                    (SELECT count(*) FROM connection_history WHERE host_id = 'old')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bindings, 2);
        db.execute(
            "UPDATE hosts SET secret_id = NULL, auth_method = 'agent' WHERE id = 'old'",
            [],
        )
        .unwrap();
        assert!(db
            .execute("DELETE FROM keychains WHERE id = 'key'", [])
            .is_err());
    }

    #[test]
    fn forwarding_rules_and_jump_chains_survive_reopening_the_database() {
        use crate::port_forwarding::{Mode, SavedRule};

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let open = || Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
        };
        let host = |id: &str, jumps: &[&str]| Host {
            id: id.into(),
            name: id.into(),
            target: HostTarget {
                host: format!("{id}.example.test"),
                port: 22,
                username: "fixture".into(),
                secret_id: None,
                auth_method: AuthMethod::Agent,
                identity_file: None,
                agent_socket: None,
                agent_identity: None,
                route_hops: jumps.iter().map(|&id| id.to_owned()).collect(),
                use_system_proxy: id == "target",
            },
        };
        let mut storage = open();
        storage.save_host(host("first", &[])).unwrap();
        storage.save_host(host("second", &["first"])).unwrap();
        storage
            .save_host(host("target", &["first", "second"]))
            .unwrap();
        assert_eq!(
            storage.save_host(host("first", &["first"])),
            Err("SSH_JUMP_CYCLE")
        );

        let rule = SavedRule {
            id: "rule".into(),
            kind: Mode::Remote,
            protocol: None,
            bind_address: "127.0.0.1".into(),
            bind_port: 0,
            destination_address: Some("localhost".into()),
            destination_port: Some(8080),
            auto_start: true,
            allow_non_loopback: false,
        };
        storage
            .save_forwarding_rule("target", rule.clone())
            .unwrap();
        assert_eq!(
            storage.save_forwarding_rule("first", rule),
            Err("FORWARD_RULE_NOT_FOUND")
        );
        drop(storage);

        let storage = open();
        let target = storage.host("target").unwrap().target;
        let jumps = storage
            .jump_targets(Some("target"), &target.route_hops)
            .unwrap();
        assert_eq!(
            jumps
                .iter()
                .map(|hop| hop.host.as_str())
                .collect::<Vec<_>>(),
            vec!["first.example.test", "second.example.test"]
        );
        let rules = storage.forwarding_rules("target").unwrap();
        assert_eq!(rules.len(), 1);
        let saved = &rules[0];
        assert_eq!(saved.kind, Mode::Remote);
        assert_eq!(saved.bind_port, 0);
        assert_eq!(saved.destination_port, Some(8080));
        assert!(saved.auto_start);
        assert!(!saved.allow_non_loopback);
        assert!(storage.forwarding_rules("first").unwrap().is_empty());
    }

    #[test]
    fn keeps_otp_seeds_and_key_passphrases_in_the_vault_and_persists_hotp_progress() {
        const HOTP_SEED: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
        };
        let save = |value| serde_json::from_value::<SaveKeychain>(value).unwrap();
        let password = storage
            .save_keychain(save(serde_json::json!({
                "id": "with-otp",
                "name": "Password and HOTP",
                "type": "PASSWORD",
                "username": "operator",
                "material": { "kind": "PASSWORD", "password": FIXTURE },
                "otp": { "kind": "hotp", "seed": HOTP_SEED, "counter": 0 },
            })))
            .unwrap();
        let passphrase = storage
            .save_keychain(save(serde_json::json!({
                "id": "file-passphrase",
                "name": "File passphrase",
                "type": "KEY_PASSPHRASE",
                "material": { "kind": "KEY_PASSPHRASE", "passphrase": "sample passphrase" },
            })))
            .unwrap();
        let key = storage
            .save_keychain(save(serde_json::json!({
                "id": "ssh-key",
                "name": "Saved SSH key",
                "type": "SSH_KEY",
                "username": "operator",
                "material": { "kind": "SSH_KEY", "privateKey": "test private key" },
                "passphrase": "sample passphrase",
            })))
            .unwrap();

        let otp = storage
            .reference(&password.id, SecretKind::OtpSeed)
            .unwrap()
            .unwrap();
        assert_eq!(storage.otp_code(&otp).unwrap().as_str(), "755224");
        assert_eq!(
            storage
                .broker
                .read_text(&passphrase.secret_ref)
                .unwrap()
                .as_str(),
            "sample passphrase"
        );
        assert!(key.has_passphrase);
        assert!(!serde_json::to_string(&password)
            .unwrap()
            .contains(HOTP_SEED));
        assert!(!serde_json::to_string(&passphrase)
            .unwrap()
            .contains("sample passphrase"));
        drop(storage);

        let mut reopened = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), true),
        };
        assert_eq!(reopened.otp_code(&otp).unwrap().as_str(), "287082");
        let updated = reopened
            .save_keychain(save(serde_json::json!({
                "id": "with-otp",
                "name": "Renamed password",
                "type": "PASSWORD",
                "username": "operator",
                "clearOtp": true,
            })))
            .unwrap();
        assert!(updated.otp_kind.is_none());
        assert!(reopened.otp_code(&otp).is_err());
        assert_eq!(
            reopened
                .broker
                .read_text(&updated.secret_ref)
                .unwrap()
                .as_str(),
            FIXTURE
        );
        drop(reopened);

        for file in [DB_FILENAME, "vault.snap", "vault.meta.json"] {
            let data = std::fs::read(dir.path().join(file)).unwrap();
            let contents = String::from_utf8_lossy(&data);
            for secret in [HOTP_SEED, FIXTURE, "sample passphrase", "test private key"] {
                assert!(!contents.contains(secret));
            }
        }
    }
}
