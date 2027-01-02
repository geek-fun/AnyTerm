//! AnyTerm's SQLite metadata and the routes that bind it to the credential vault.
use crate::{
    agent_provider::OsLegacyKeychain,
    secrets::{self, Mode, SecretBroker, SecretInput, SecretKind, SecretRef, Status},
};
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

pub(crate) mod assistant_data;
pub(crate) mod terminal_data;
pub(crate) mod unified;
pub(crate) mod vault_files;

pub(crate) const DB_ERROR: &str = "STORAGE_UNAVAILABLE";
const DB_FILENAME: &str = "anyterm.db";
const DB_VERSION: u32 = 14;
#[cfg(test)]
pub(crate) const SCHEMA: &str = "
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
    group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL,
    color TEXT, icon TEXT, keepalive_seconds INTEGER, ssh_options TEXT NOT NULL DEFAULT '[]',
    ai_prompt TEXT, ai_permissions TEXT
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

const MIGRATE_V4: &str = "
CREATE TABLE assistant_provider (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    kind TEXT NOT NULL CHECK (kind IN ('openai', 'anthropic', 'deepseek', 'ollama')),
    model TEXT NOT NULL,
    secret_id TEXT,
    secret_created_at INTEGER,
    legacy_cleanup_pending INTEGER NOT NULL DEFAULT 0,
    CHECK ((secret_id IS NULL) = (secret_created_at IS NULL))
);
UPDATE schema_version SET version = 5 WHERE id = 1;";
const MIGRATE_V5: &str = "
ALTER TABLE hosts ADD COLUMN color TEXT;
ALTER TABLE hosts ADD COLUMN icon TEXT;
ALTER TABLE hosts ADD COLUMN keepalive_seconds INTEGER;
ALTER TABLE hosts ADD COLUMN ssh_options TEXT NOT NULL DEFAULT '[]';
UPDATE schema_version SET version = 6 WHERE id = 1;";

pub(crate) type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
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
    pub keepalive_seconds: Option<u32>,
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
    #[serde(flatten)]
    pub details: HostDetails,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostDetails {
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    #[serde(default)]
    pub ssh_options: Vec<String>,
    #[serde(default)]
    pub ai_prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_permissions: Option<String>,
    #[serde(default)]
    pub host_id: Option<String>,
    #[serde(default)]
    pub host_name: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub operating_system: Option<String>,
    #[serde(default)]
    pub repair_issue: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SaveKeychain {
    #[cfg(mobile)]
    #[serde(default)]
    import_file: bool,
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
        SecretKind::ApiKey => "API_KEY",
        SecretKind::ProxyPassword => "PROXY_PASSWORD",
        SecretKind::CustomHeaders => "CUSTOM_HEADERS",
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
        tx.execute_batch(unified::SCHEMA_V14)
            .map_err(|_| DB_ERROR)?;
        tx.execute_batch(unified::SFTP_SCHEMA_V13)
            .map_err(|_| DB_ERROR)?;
        tx.execute_batch(assistant_data::SCHEMA)
            .map_err(|_| DB_ERROR)?;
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
    if tables != 0 {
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
        if version <= 4 {
            tx.execute_batch(MIGRATE_V4).map_err(|_| DB_ERROR)?;
        }
        if version <= 5 {
            tx.execute_batch(MIGRATE_V5).map_err(|_| DB_ERROR)?;
        }
        if version <= 7 {
            tx.execute_batch(crate::sftp::SCHEMA)
                .map_err(|_| DB_ERROR)?;
        }
        if version <= 8 {
            assistant_data::migrate_v8(&tx)?;
        }
        if version <= 9 {
            tx.execute_batch(
                "CREATE TABLE IF NOT EXISTS desktop_certificates (
                    endpoint TEXT PRIMARY KEY, fingerprint TEXT NOT NULL
                );
                CREATE TABLE IF NOT EXISTS desktop_profiles (
                    id TEXT PRIMARY KEY, name TEXT NOT NULL, protocol TEXT NOT NULL,
                    host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL,
                    tls INTEGER NOT NULL, ssh_host_id TEXT REFERENCES hosts(id) ON DELETE RESTRICT,
                    keychain_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
                    resolution TEXT NOT NULL, preferences TEXT NOT NULL DEFAULT '{}'
                );",
            )
            .map_err(|_| DB_ERROR)?;
        }
        if version == 10
            && !tx
                .column_exists(None, "desktop_profiles", "preferences")
                .map_err(|_| DB_ERROR)?
        {
            tx.execute_batch(
                "ALTER TABLE desktop_profiles ADD COLUMN preferences TEXT NOT NULL DEFAULT '{}'",
            )
            .map_err(|_| DB_ERROR)?;
        }
        if version < 13 {
            unified::migrate_v12_to_v13(&tx)?;
        }
        if version < 14 {
            tx.execute_batch("ALTER TABLE host_records ADD COLUMN operating_system TEXT")
                .map_err(|_| DB_ERROR)?;
        }
    }
    // Older writers stored both accounts. Keep this data-only repair idempotent so
    // a database shared with a v14 build never silently changes the login identity.
    unified::normalize_password_links(&tx)?;
    // Some v14 databases were initialized without the history connection column.
    tx.execute_batch(terminal_data::SCHEMA)
        .map_err(|_| DB_ERROR)?;
    if !tx
        .column_exists(None, "terminal_history", "host_id")
        .map_err(|_| DB_ERROR)?
    {
        tx.execute_batch("ALTER TABLE terminal_history ADD COLUMN host_id TEXT")
            .map_err(|_| DB_ERROR)?;
    }
    if tables == 0 || version < DB_VERSION {
        tx.execute(
            "UPDATE schema_version SET version = ?1 WHERE id = 1",
            [DB_VERSION],
        )
        .map_err(|_| DB_ERROR)?;
    }
    tx.commit().map_err(|_| DB_ERROR)?;
    db.pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| DB_ERROR)?;
    Ok(db)
}

fn has_vault_credentials(db: &Connection) -> Result<bool> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM secret_refs)
             OR EXISTS(
                 SELECT 1 FROM assistant_providers
                 WHERE secret_id IS NOT NULL
                    OR proxy_secret_id IS NOT NULL
                    OR headers_secret_id IS NOT NULL
             )",
        [],
        |row| row.get(0),
    )
    .map_err(|_| DB_ERROR)
}

pub(crate) struct Storage {
    pub(crate) db: Connection,
    broker: SecretBroker,
    legacy_provider_absent: bool,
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
        let has_credentials = has_vault_credentials(&db)?;
        let mut broker = SecretBroker::open(dir, service, has_credentials)?;
        let _ = broker.retry_keychain_cleanup();
        Ok(Self {
            db,
            broker,
            legacy_provider_absent: false,
        })
    }

    pub(crate) fn hosts(&self) -> Result<Vec<Host>> {
        self.ssh_hosts_view()
    }

    pub(crate) fn host(&self, id: &str) -> Result<Host> {
        self.ssh_host_view(id)
    }

    fn save_host(&mut self, mut host: Host) -> Result<()> {
        host.target = host.target.normalized();
        // Imported connections can be edited before a keychain or a local key file is available.
        if host.target.secret_id.is_some() {
            self.ssh_credentials(&host.target)?;
        }
        self.jump_targets(Some(&host.id), &host.target.route_hops)?;
        self.write_hosts(vec![host])
    }

    pub(crate) fn update_host_ai_permissions(
        &self,
        host_id: &str,
        ai_permissions: Option<&str>,
    ) -> Result<()> {
        if let Some(raw) = ai_permissions {
            serde_json::from_str::<crate::terminal_context::AiPermissionPolicy>(raw)
                .map_err(|_| "SSH_HOST_INVALID")?;
        }
        self.db
            .execute(
                "UPDATE connections SET ai_permissions = ?1, revision = revision + 1, updated_at = unixepoch()
                 WHERE id = ?2 AND protocol = 'ssh'",
                params![ai_permissions, host_id],
            )
            .map_err(|_| DB_ERROR)?;
        Ok(())
    }

    pub(crate) fn write_hosts(&mut self, hosts: Vec<Host>) -> Result<()> {
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        let ids = hosts.iter().map(|h| h.id.clone()).collect::<Vec<_>>();
        for host in hosts {
            Self::write_host(&tx, host)?;
        }
        for id in ids {
            unified::validate_jump_path(&tx, &id)?;
        }
        tx.commit().map_err(|_| DB_ERROR)
    }

    fn write_host(tx: &rusqlite::Transaction<'_>, host: Host) -> Result<()> {
        let mut target = host.target;
        if target.auth_method == AuthMethod::Password && target.secret_id.is_some() {
            target.username.clear();
        }
        let details = host.details;
        if host.id.is_empty()
            || host.name.trim().is_empty()
            || target.host.trim().is_empty()
            || target.port == 0
            || target.keepalive_seconds.is_some_and(|seconds| seconds < 5)
        {
            return Err("SSH_HOST_INVALID");
        }
        let group = details
            .group
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty());
        if let Some(name) = group {
            tx.execute(
                "INSERT OR IGNORE INTO host_groups (id, name) VALUES (?1, ?1)",
                [name],
            )
            .map_err(|_| DB_ERROR)?;
        }
        let ssh_options = serde_json::to_string(&details.ssh_options).map_err(|_| DB_ERROR)?;
        let ai_prompt = details
            .ai_prompt
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if ai_prompt.is_some_and(|s| s.chars().count() > 4_000) {
            return Err("SSH_HOST_INVALID");
        }
        let ai_permissions = details
            .ai_permissions
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(raw_perm) = ai_permissions {
            serde_json::from_str::<crate::terminal_context::AiPermissionPolicy>(raw_perm)
                .map_err(|_| "SSH_HOST_INVALID")?;
        }
        let existing_host_id: Option<(String, String)> = tx
            .query_row(
                "SELECT host_id, protocol FROM connections WHERE id = ?1",
                [&host.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|_| DB_ERROR)?;
        if existing_host_id.as_ref().is_some_and(|(_, p)| p != "ssh") {
            return Err("SSH_HOST_INVALID");
        }
        let parent_host_id = existing_host_id
            .map(|(id, _)| id)
            .or_else(|| details.host_id.clone())
            .unwrap_or_else(|| unified::deterministic_id("host-from-ssh", &host.id));
        let host_display_name = details
            .host_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(host.name.trim());
        let environment = details
            .environment
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let shared: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM connections WHERE host_id=?1 AND id<>?2)",
                params![parent_host_id, host.id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        let mut host_override = None;
        if shared {
            let address: String = tx
                .query_row(
                    "SELECT address FROM host_records WHERE id=?1",
                    [&parent_host_id],
                    |r| r.get(0),
                )
                .map_err(|_| DB_ERROR)?;
            if address != target.host {
                host_override = Some(target.host.as_str());
            }
            tx.execute(
                "UPDATE host_records SET revision=revision+1,updated_at=unixepoch() WHERE id=?1",
                [&parent_host_id],
            )
            .map_err(|_| DB_ERROR)?;
        } else {
            tx.execute(
            "INSERT INTO host_records (id, name, address, environment, group_id, color, icon, operating_system)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT (id) DO UPDATE SET
                name = excluded.name,
                address = excluded.address,
                environment = COALESCE(excluded.environment, host_records.environment),
                operating_system = CASE WHEN host_records.address = excluded.address
                    THEN COALESCE(excluded.operating_system, host_records.operating_system)
                    ELSE excluded.operating_system END,
                group_id = excluded.group_id,
                color = excluded.color,
                icon = excluded.icon,
                revision = host_records.revision + 1,
                updated_at = unixepoch()",
            params![
                parent_host_id,
                host_display_name,
                target.host,
                environment,
                group,
                details.color,
                details.icon,
                details.operating_system.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            ],
        )
        .map_err(|_| DB_ERROR)?;
        }
        tx.execute(
            "INSERT INTO connections (
                id, host_id, label, protocol, host_override, port, username, secret_id,
                auth_method, identity_file, agent_socket, agent_identity, keepalive_seconds,
                ssh_options, ai_prompt, ai_permissions, repair_issue
            ) VALUES (?1, ?2, ?3, 'ssh', ?15, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, NULL)
            ON CONFLICT (id) DO UPDATE SET
                host_override = excluded.host_override,
                label = excluded.label,
                port = excluded.port,
                username = excluded.username,
                secret_id = excluded.secret_id,
                auth_method = excluded.auth_method,
                identity_file = excluded.identity_file,
                agent_socket = excluded.agent_socket,
                agent_identity = excluded.agent_identity,
                keepalive_seconds = excluded.keepalive_seconds,
                ssh_options = excluded.ssh_options,
                ai_prompt = excluded.ai_prompt,
                ai_permissions = excluded.ai_permissions,
                revision = connections.revision + 1,
                updated_at = unixepoch()",
            params![
                host.id,
                parent_host_id,
                details.label.as_deref().unwrap_or(""),
                target.port,
                target.username,
                target.secret_id,
                target.auth_method.name(),
                target.identity_file,
                target.agent_socket,
                target.agent_identity,
                target.keepalive_seconds,
                ssh_options,
                ai_prompt,
                ai_permissions,
                host_override,
            ],
        )
        .map_err(|_| DB_ERROR)?;

        if !shared {
            tx.execute(
                "DELETE FROM host_record_tags WHERE host_id = ?1",
                [&parent_host_id],
            )
            .map_err(|_| DB_ERROR)?;
            for name in details
                .tags
                .iter()
                .map(|tag| tag.trim())
                .filter(|name| !name.is_empty())
            {
                tx.execute(
                    "INSERT OR IGNORE INTO tags (id, name) VALUES (?1, ?1)",
                    [name],
                )
                .map_err(|_| DB_ERROR)?;
                tx.execute(
                "INSERT OR IGNORE INTO host_record_tags SELECT ?1, id FROM tags WHERE name = ?2",
                params![parent_host_id, name],
            )
            .map_err(|_| DB_ERROR)?;
            }
        }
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
        Ok(())
    }

    pub(crate) fn export_username(&self, target: &HostTarget) -> Result<String> {
        let username: Option<String> = self
            .db
            .query_row(
                "SELECT username FROM keychains WHERE id = ?1",
                [&target.secret_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| DB_ERROR)?;
        Ok(Self::effective_username(target, username.as_deref()).to_owned())
    }

    fn effective_username<'a>(target: &'a HostTarget, keychain: Option<&'a str>) -> &'a str {
        // Existing password hosts use their keychain's username.
        keychain
            .filter(|user| {
                !user.trim().is_empty()
                    && (target.auth_method == AuthMethod::Password
                        || target.username.trim().is_empty())
            })
            .unwrap_or_else(|| target.username.trim())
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
                let host = self.host(id)?;
                if host.details.repair_issue.is_some() {
                    return Err("CONNECTION_NEEDS_REPAIR");
                }
                let mut target = host.target;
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

    fn reveal_keychain_password(
        &mut self,
        id: &str,
        expected_secret_id: Uuid,
        passphrase: Zeroizing<String>,
    ) -> Result<Zeroizing<String>> {
        self.broker.verify_password(&passphrase)?;
        drop(passphrase);
        let keychain = self.keychain(id)?;
        // Resolve only a current password linked to this exact editor snapshot.
        if keychain.kind != SecretKind::Password || keychain.secret_ref.id != expected_secret_id {
            return Err(secrets::MISSING);
        }
        self.broker.read_text(&keychain.secret_ref)
    }

    fn save_keychain(&mut self, mut input: SaveKeychain) -> Result<Keychain> {
        if input.kind == SecretKind::Password {
            input.username = input.username.trim().to_owned();
            if !unified::valid_metadata(&input.username, 256) {
                return Err(secrets::INVALID_SECRET);
            }
        }
        if input.id.is_empty()
            || input.name.trim().is_empty()
            || !matches!(
                input.kind,
                SecretKind::Password
                    | SecretKind::SshKey
                    | SecretKind::KeyPassphrase
                    | SecretKind::OtpSeed
            )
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
        if !same_kind && previous.is_some() && self.desktop_uses_keychain(&input.id)? {
            return Err("DESKTOP_KEYCHAIN_IN_USE");
        }
        if !same_kind
            && previous.is_some()
            && self
                .db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM connections WHERE secret_id = ?1)",
                    [&input.id],
                    |row| row.get::<_, bool>(0),
                )
                .map_err(|_| DB_ERROR)?
        {
            return Err("SSH_KEYCHAIN_IN_USE");
        }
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
        tx.execute("INSERT INTO keychains (id, name, username, kind, updated_at) VALUES (?1, ?2, ?3, ?4, unixepoch())
            ON CONFLICT (id) DO UPDATE SET name = excluded.name, username = excluded.username, kind = excluded.kind,
            revision = keychains.revision + 1, updated_at = unixepoch()",
            params![input.id, input.name, input.username, kind_name(input.kind)]).map_err(|_| DB_ERROR)?;
        if previous
            .as_ref()
            .is_some_and(|old| old.username != input.username)
        {
            // Invalidate pending launches and jumps when the referenced login changes.
            tx.execute(
                "UPDATE connections SET revision = revision + 1, updated_at = unixepoch()
                        WHERE secret_id = ?1",
                [&input.id],
            )
            .map_err(|_| DB_ERROR)?;
        }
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

    fn desktop_uses_keychain(&self, id: &str) -> Result<bool> {
        self.db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM connections WHERE secret_id = ?1 AND protocol IN ('rdp', 'vnc'))",
                [id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)
    }

    fn remove_keychain(&mut self, id: &str) -> Result<()> {
        self.broker.require_unlocked()?;
        if self.desktop_uses_keychain(id)? {
            return Err("DESKTOP_KEYCHAIN_IN_USE");
        }
        let in_use: bool = self
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM connections WHERE secret_id = ?1)",
                [id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if in_use {
            return Err("SSH_KEYCHAIN_IN_USE");
        }
        let rev: i64 = self
            .db
            .query_row("SELECT revision FROM keychains WHERE id = ?1", [id], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|_| DB_ERROR)?
            .unwrap_or(1);
        self.db
            .execute(
                "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
                 VALUES ('keychain', ?1, ?2, unixepoch())
                 ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                    revision = excluded.revision, deleted_at = excluded.deleted_at",
                params![id, rev + 1],
            )
            .map_err(|_| DB_ERROR)?;
        self.db
            .execute("DELETE FROM keychains WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        let _ = self.prune();
        Ok(())
    }

    pub(crate) fn prune(&mut self) -> Result<()> {
        let mut statement = self
            .db
            .prepare(
                "SELECT id FROM secret_refs
                 UNION
                 SELECT secret_id FROM assistant_providers WHERE secret_id IS NOT NULL
                 UNION
                 SELECT proxy_secret_id FROM assistant_providers WHERE proxy_secret_id IS NOT NULL
                 UNION
                 SELECT headers_secret_id FROM assistant_providers WHERE headers_secret_id IS NOT NULL",
            )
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
            AuthMethod::Password => kind.is_none() || kind == Some(SecretKind::Password),
            AuthMethod::SavedKey => kind == Some(SecretKind::SshKey),
            AuthMethod::KeyFile => {
                #[cfg(not(target_env = "ohos"))]
                if target.identity_file.as_ref().is_none_or(|path| {
                    !data_studio_agent::net::ssh_config::expand_home(path).is_absolute()
                }) {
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
        let username = match (&target.auth_method, &credential) {
            (AuthMethod::Password, Some(key)) => validate_password_account(&key.username, "")?,
            _ => Self::effective_username(
                target,
                credential.as_ref().map(|key| key.username.as_str()),
            )
            .to_owned(),
        };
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

    pub(crate) fn is_locked(&self) -> bool {
        self.broker.status().locked
    }

    pub(crate) fn require_unlocked(&mut self) -> Result<()> {
        self.broker.require_unlocked()
    }

    pub(super) fn on_unlocked(&mut self, legacy: &dyn crate::agent_provider::LegacyKeychain) {
        let _ = self.prune();
        let _ = self.migrate_legacy_assistant_provider(legacy);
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

pub(crate) fn app_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app.path().app_data_dir().map_err(|_| DB_ERROR)?;
    #[cfg(target_os = "android")]
    let dir = dir.join("no_backup").join("workspace");
    Ok(dir)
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
    drop(state);
    if !before.locked && after.locked {
        crate::tasks::invalidate(app);
    }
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

pub(crate) async fn blocking_with_status<T: Send + 'static>(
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

pub(crate) async fn desktop_credentials(
    app: AppHandle,
    id: String,
    expected_username: String,
) -> std::result::Result<(String, Zeroizing<String>), String> {
    vault_value(app, move |storage| {
        let keychain = storage.keychain(&id)?;
        if keychain.kind != SecretKind::Password {
            return Err(secrets::MISSING);
        }
        let account = validate_password_account(&keychain.username, &expected_username)?;
        Ok((account, storage.broker.read_text(&keychain.secret_ref)?))
    })
    .await
}

pub(crate) fn validate_password_account(username: &str, expected: &str) -> Result<String> {
    let user = username.trim();
    if user.is_empty() || !unified::valid_metadata(user, 256) {
        return Err("SSH_CREDENTIAL_MISSING");
    }
    if !expected.trim().is_empty() && expected.trim() != user {
        return Err("CREDENTIAL_ACCOUNT_CHANGED");
    }
    Ok(user.to_owned())
}

pub(crate) fn password_account(db: &Connection, id: &str, expected: &str) -> Result<String> {
    let username: String = db
        .query_row(
            "SELECT username FROM keychains WHERE id = ?1 AND kind = 'PASSWORD'",
            [id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|_| DB_ERROR)?
        .ok_or("SSH_CREDENTIAL_MISSING")?;
    validate_password_account(&username, expected)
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
                    "INSERT INTO connection_history (host_id) SELECT id FROM connections WHERE id = ?1",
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
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(1));
        loop {
            interval.tick().await;
            let runtime = app.state::<Runtime>();
            let Ok(mut state) = runtime.storage.try_lock() else {
                continue;
            };
            if let Some(storage) = state.as_mut() {
                if storage.broker.expire(Instant::now()) {
                    let status = storage.broker.status();
                    drop(state);
                    crate::tasks::invalidate(&app);
                    let _ = app.emit("credential-vault-status", status);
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
                let status = storage.broker.status();
                drop(state);
                crate::tasks::invalidate(&app);
                let _ = app.emit("credential-vault-status", status);
            }
        }
    });
}

#[tauri::command]
pub(crate) async fn vault_status(app: AppHandle) -> std::result::Result<Status, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    vault_action(app, move |storage| {
        let before = storage.broker.status();
        // Return the locked status and its error so the user can retry or use a password.
        match storage.broker.auto_unlock() {
            Ok(()) | Err(secrets::KEYCHAIN | secrets::UNAVAILABLE) => (),
            Err(error) => return Err(error),
        }
        if !storage.broker.status().locked && before != storage.broker.status() {
            storage.on_unlocked(&legacy);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_setup(
    app: AppHandle,
    mode: Mode,
    passphrase: Zeroizing<String>,
) -> std::result::Result<Status, String> {
    vault_action(app, move |storage| storage.broker.setup(mode, passphrase)).await
}

#[tauri::command]
pub(crate) async fn vault_set_auto_lock(
    app: AppHandle,
    enabled: bool,
) -> std::result::Result<Status, String> {
    vault_action(app, move |storage| storage.broker.set_auto_lock(enabled)).await
}

#[tauri::command]
pub(crate) async fn vault_retry_device(app: AppHandle) -> std::result::Result<Status, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    vault_action(app, move |storage| {
        storage.broker.retry_device()?;
        if !storage.broker.status().locked {
            storage.on_unlocked(&legacy);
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
    let legacy = OsLegacyKeychain::for_app(&app);
    vault_action(app, move |storage| {
        storage.broker.unlock(passphrase)?;
        storage.on_unlocked(&legacy);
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
    current_passphrase: Option<Zeroizing<String>>,
) -> std::result::Result<Status, String> {
    vault_action(app, move |storage| {
        storage
            .broker
            .change_mode(mode, passphrase, current_passphrase)?;
        Ok(())
    })
    .await
}

#[tauri::command]
pub(crate) async fn vault_retry_keychain_cleanup(
    app: AppHandle,
) -> std::result::Result<Status, String> {
    let legacy = OsLegacyKeychain::for_app(&app);
    vault_action(app, move |storage| {
        storage.broker.retry_keychain_cleanup()?;
        storage.retry_legacy_provider_cleanup(&legacy)?;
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
    blocking(app.clone(), move |storage| storage.save_host(host)).await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn remove_host(
    app: AppHandle,
    id: String,
    changes: tauri::State<'_, crate::port_forwarding::RuleChanges>,
) -> std::result::Result<(), String> {
    let hosts = changes.0.lock().await;
    crate::port_forwarding::RuleChanges::ensure_stopped(&hosts, &id, None)?;
    blocking(app.clone(), move |storage| {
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
        let desktop_route: bool = storage
            .db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM connections WHERE desktop_ssh_connection_id = ?1)",
                [&id],
                |row| row.get(0),
            )
            .map_err(|_| DB_ERROR)?;
        if desktop_route {
            return Err("DESKTOP_HOST_IN_USE");
        }
        let parent: Option<(String, i64)> = storage
            .db
            .query_row(
                "SELECT host_id, revision FROM connections WHERE id = ?1",
                [&id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()
            .map_err(|_| DB_ERROR)?;
        let tx = storage.db.transaction().map_err(|_| DB_ERROR)?;
        if let Some((parent_id, rev)) = parent {
            tx.execute(
                "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
                 VALUES ('connection', ?1, ?2, unixepoch())
                 ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                    revision = excluded.revision, deleted_at = excluded.deleted_at",
                params![&id, rev + 1],
            )
            .map_err(|_| DB_ERROR)?;
            tx.execute("DELETE FROM connections WHERE id = ?1", [&id])
                .map_err(|_| DB_ERROR)?;
            let remaining: i64 = tx
                .query_row(
                    "SELECT count(*) FROM connections WHERE host_id = ?1",
                    [&parent_id],
                    |row| row.get(0),
                )
                .map_err(|_| DB_ERROR)?;
            if remaining == 0 {
                let hrev: i64 = tx
                    .query_row(
                        "SELECT revision FROM host_records WHERE id = ?1",
                        [&parent_id],
                        |row| row.get(0),
                    )
                    .optional()
                    .map_err(|_| DB_ERROR)?
                    .unwrap_or(1);
                tx.execute(
                    "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
                     VALUES ('host', ?1, ?2, unixepoch())
                     ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                        revision = excluded.revision, deleted_at = excluded.deleted_at",
                    params![&parent_id, hrev + 1],
                )
                .map_err(|_| DB_ERROR)?;
                tx.execute("DELETE FROM host_records WHERE id = ?1", [&parent_id])
                    .map_err(|_| DB_ERROR)?;
            }
        }
        tx.commit().map_err(|_| DB_ERROR)
    })
    .await?;
    drop(hosts);
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(())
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
    #[cfg(mobile)]
    let keychain = if keychain.import_file {
        if keychain.kind != SecretKind::SshKey || keychain.material.is_some() {
            return Err(secrets::INVALID_SECRET.into());
        }
        let private_key = crate::ssh_auth::import_key(app.clone()).await?;
        SaveKeychain {
            material: Some(SecretInput::SshKey {
                private_key,
                public_key: None,
            }),
            ..keychain
        }
    } else {
        keychain
    };
    blocking(app, move |storage| storage.save_keychain(keychain)).await
}

#[tauri::command]
pub(crate) async fn reveal_keychain_password(
    app: AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    expected_secret_id: Uuid,
    passphrase: Zeroizing<String>,
) -> std::result::Result<Zeroizing<String>, String> {
    if window.label() != "main" {
        return Err(secrets::UNAVAILABLE.into());
    }
    vault_value(app, move |storage| {
        storage.reveal_keychain_password(&id, expected_secret_id, passphrase)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_keychain(app: AppHandle, id: String) -> std::result::Result<(), String> {
    blocking(app, move |storage| storage.remove_keychain(&id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        agent_provider::{LegacyKeychain, Provider, ProviderKind},
        secrets::tests::{MemoryKeychain, PASSPHRASE},
        storage::assistant_data::SaveAssistantProviderInput,
    };

    const FIXTURE: &str = "plain-schema-regression-fixture";

    #[test]
    fn upgrading_v13_preserves_host_metadata_without_guessing_a_system() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let db = open_db(&path).unwrap();
        db.execute_batch(
            "ALTER TABLE host_records DROP COLUMN operating_system;
             UPDATE schema_version SET version = 13;
             INSERT INTO host_records (id, name, address, icon, favorite, revision)
             VALUES ('h', 'Windows proxy', 'proxy.example.test', 'cloud', 1, 7);",
        )
        .unwrap();
        drop(db);
        let db = open_db(&path).unwrap();
        let row: (String, bool, i64, Option<String>) = db.query_row(
            "SELECT icon, favorite, revision, operating_system FROM host_records WHERE id = 'h'",
            [], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        ).unwrap();
        assert_eq!(row, ("cloud".to_owned(), true, 7, None));
    }

    #[test]
    fn upgrading_desktop_profiles_keeps_existing_hosts_and_disables_new_devices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(SCHEMA).unwrap();
        db.execute_batch(terminal_data::SCHEMA).unwrap();
        db.execute_batch(crate::sftp::SCHEMA).unwrap();
        db.execute_batch(assistant_data::SCHEMA).unwrap();
        db.execute_batch(
            "INSERT INTO schema_version VALUES (1, 10);
            CREATE TABLE desktop_certificates (endpoint TEXT PRIMARY KEY, fingerprint TEXT NOT NULL);
            CREATE TABLE desktop_profiles (
                id TEXT PRIMARY KEY, name TEXT NOT NULL, protocol TEXT NOT NULL,
                host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL,
                tls INTEGER NOT NULL, ssh_host_id TEXT REFERENCES hosts(id) ON DELETE RESTRICT,
                keychain_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
                resolution TEXT NOT NULL
            );
            INSERT INTO desktop_profiles(id,name,protocol,host,port,username,tls,resolution)
            VALUES('p','Existing','rdp','example.test',3389,'operator',1,'1600x900');",
        )
        .unwrap();
        drop(db);
        let db = open_db(&path).unwrap();
        let json: String = db
            .query_row(
                "SELECT c.desktop_preferences FROM connections c JOIN host_records h ON h.id = c.host_id WHERE h.address='example.test'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let prefs: unified::DesktopPreferences = serde_json::from_str(&json).unwrap();
        assert!(!prefs.span && !prefs.sound && prefs.rsa == unified::DesktopRsaMode::Off);
    }

    #[test]
    fn revealing_a_saved_password_requires_fresh_proof_and_the_current_record() {
        let dir = tempfile::tempdir().unwrap();
        let mut storage = Storage {
            db: open_db(&dir.path().join(DB_FILENAME)).unwrap(),
            broker: MemoryKeychain::default().open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };
        let input = |id: &str, material: SecretInput| SaveKeychain {
            #[cfg(mobile)]
            import_file: false,
            id: id.into(),
            name: "Example".into(),
            username: "example".into(),
            kind: material.kind(),
            material: Some(material),
            passphrase: None,
            clear_passphrase: None,
            otp: None,
            clear_otp: None,
        };
        let save = || {
            input(
                "login",
                SecretInput::Password {
                    password: FIXTURE.to_owned().into(),
                },
            )
        };
        let first = storage.save_keychain(save()).unwrap().secret_ref.id;
        let proof = || Zeroizing::new(PASSPHRASE.to_owned());
        assert_eq!(
            storage
                .reveal_keychain_password("login", first, proof())
                .unwrap()
                .as_str(),
            FIXTURE
        );
        assert_eq!(
            storage
                .reveal_keychain_password("login", first, "wrong".to_owned().into())
                .err(),
            Some("VAULT_INVALID_PASSPHRASE")
        );
        let next = storage.save_keychain(save()).unwrap().secret_ref.id;
        assert!(storage
            .reveal_keychain_password("login", first, proof())
            .is_err());
        let other = storage
            .save_keychain(input(
                "other",
                SecretInput::KeyPassphrase {
                    passphrase: FIXTURE.to_owned().into(),
                },
            ))
            .unwrap()
            .secret_ref
            .id;
        assert!(storage
            .reveal_keychain_password("other", other, proof())
            .is_err());
        assert!(storage
            .reveal_keychain_password("login", other, proof())
            .is_err());
        storage
            .broker
            .change_mode(Mode::Hardened, Some(proof()), None)
            .unwrap();
        assert!(storage.broker.lock());
        assert_eq!(
            storage
                .reveal_keychain_password("login", next, proof())
                .err(),
            Some(secrets::LOCKED)
        );
        assert!(storage.broker.status().locked);
    }

    #[test]
    fn sqlite_references_vault_records_and_does_not_store_credential_material() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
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
                keepalive_seconds: None,
            },
            details: HostDetails::default(),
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
        let saved = storage.host("host").unwrap();
        assert_eq!(saved.target.username, "");
        let revision = storage.connection_record("host").unwrap().revision;
        let mut changed = input("Renamed", None);
        changed.username = "renamed".into();
        storage.save_keychain(changed).unwrap();
        assert_eq!(
            storage.ssh_credentials(&saved.target).unwrap().username,
            "renamed"
        );
        assert_eq!(
            crate::hosts::verify_revisions(&storage, "host", &[], &[revision]),
            Err("SSH_TARGET_CHANGED")
        );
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
            "SELECT (SELECT auth_method FROM connections WHERE id = 'old'), (SELECT auth_method FROM connections WHERE id = 'key')",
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
                "SELECT count(*) FROM connection_history WHERE host_id = 'old'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bindings, 1);
        db.execute(
            "UPDATE connections SET secret_id = NULL, auth_method = 'agent' WHERE id = 'old'",
            [],
        )
        .unwrap();
        assert!(db
            .execute("DELETE FROM keychains WHERE id = 'key'", [])
            .is_err());
        let migrated_version: u32 = db
            .query_row(
                "SELECT version FROM schema_version WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(migrated_version, DB_VERSION);
        let provider_rows: i64 = db
            .query_row("SELECT count(*) FROM assistant_providers", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(provider_rows, 0);
    }

    #[test]
    fn legacy_revocations_and_inherited_mcp_permissions_survive_restart() {
        use crate::{
            ai_permissions::resolve_mcp_grants,
            mcp_bridge::Grant,
            terminal_context::{AiAccessLevel, AiPermissionPolicy},
        };
        use std::collections::BTreeMap;

        let dir = tempfile::tempdir().unwrap();
        let keychain = MemoryKeychain::default();
        let open = || Storage {
            db: open_db(&dir.path().join(DB_FILENAME)).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };
        let storage = open();
        storage.db.execute("INSERT INTO host_records (id,name,address) VALUES ('h-fixture','Fixture','example.test')", []).unwrap();
        storage.db.execute("INSERT INTO connections (id,host_id,protocol,port,username,auth_method) VALUES ('fixture','h-fixture','ssh',22,'test','agent')",[]).unwrap();
        let legacy = BTreeMap::from([("fixture".into(), Grant::default())]);
        assert!(resolve_mcp_grants(&storage, &legacy).unwrap().is_empty());
        drop(storage);
        let storage = open();
        let retired = BTreeMap::new();
        assert!(resolve_mcp_grants(&storage, &retired).unwrap().is_empty());
        let mut config = storage.get_assistant_config().unwrap();
        config.permission_defaults = AiPermissionPolicy::from_level(AiAccessLevel::NoAccess);
        storage.save_assistant_config(config).unwrap();
        storage
            .update_host_ai_permissions("fixture", Some(r#"{"accessLevel":"read_only"}"#))
            .unwrap();
        assert!(resolve_mcp_grants(&storage, &retired).unwrap()["fixture"].read_output);
        storage.update_host_ai_permissions("fixture", None).unwrap();
        assert!(resolve_mcp_grants(&storage, &retired).unwrap().is_empty());
        drop(storage);
        let storage = open();
        assert!(resolve_mcp_grants(&storage, &retired).unwrap().is_empty());
        let mut config = storage.get_assistant_config().unwrap();
        config.permission_defaults = AiPermissionPolicy::from_level(AiAccessLevel::Custom);
        config.permission_defaults.mcp_tools.sftp_list = true;
        storage.save_assistant_config(config).unwrap();
        assert!(
            resolve_mcp_grants(&storage, &retired).unwrap()["fixture"]
                .tools
                .sftp_list
        );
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
            legacy_provider_absent: false,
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
                keepalive_seconds: None,
            },
            details: HostDetails::default(),
        };
        let mut storage = open();
        storage.save_host(host("first", &[])).unwrap();
        storage.save_host(host("second", &["first"])).unwrap();
        let mut target = host("target", &["first", "second"]);
        target.target.keepalive_seconds = Some(45);
        target.details = HostDetails {
            group: Some("Staging".to_owned()),
            tags: vec!["app".to_owned(), "linux".to_owned(), "app".to_owned()],
            color: Some("teal".to_owned()),
            icon: Some("cloud".to_owned()),
            operating_system: Some("Ubuntu 24.04".into()),
            ssh_options: vec!["FutureDirective preserved".to_owned()],
            ai_prompt: Some("Ubuntu 24.04 web node".to_owned()),
            ai_permissions: Some(
                serde_json::to_string(&crate::terminal_context::AiPermissionPolicy::from_level(
                    crate::terminal_context::AiAccessLevel::ReadOnly,
                ))
                .unwrap(),
            ),
            ..HostDetails::default()
        };
        storage.save_host(target).unwrap();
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
        let target = storage.host("target").unwrap();
        assert_eq!(target.target.keepalive_seconds, Some(45));
        assert_eq!(target.details.group.as_deref(), Some("Staging"));
        assert_eq!(target.details.tags, ["app", "linux"]);
        assert_eq!(target.details.color.as_deref(), Some("teal"));
        assert_eq!(target.details.icon.as_deref(), Some("cloud"));
        assert_eq!(
            target.details.operating_system.as_deref(),
            Some("Ubuntu 24.04")
        );
        assert_eq!(target.details.ssh_options, ["FutureDirective preserved"]);
        assert_eq!(
            target.details.ai_prompt.as_deref(),
            Some("Ubuntu 24.04 web node")
        );
        assert!(target.details.ai_permissions.is_some());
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
            legacy_provider_absent: false,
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
            legacy_provider_absent: false,
        };
        assert_eq!(reopened.otp_code(&otp).unwrap_err(), secrets::LOCKED);
        reopened.broker.auto_unlock().unwrap();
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

    #[derive(Clone, Default)]
    struct MemoryLegacyKeychain {
        inner: std::sync::Arc<Mutex<LegacyState>>,
    }

    #[derive(Default)]
    struct LegacyState {
        raw: Option<String>,
        fail_get: bool,
        fail_remove: bool,
    }

    impl MemoryLegacyKeychain {
        fn with_provider(kind: ProviderKind, model: &str, api_key: &str) -> Self {
            let value = serde_json::to_string(&Provider {
                kind,
                model: model.into(),
                api_key: api_key.to_owned().into(),
            })
            .unwrap();
            Self {
                inner: std::sync::Arc::new(Mutex::new(LegacyState {
                    raw: Some(value),
                    ..LegacyState::default()
                })),
            }
        }

        fn is_empty(&self) -> bool {
            self.inner.lock().unwrap().raw.is_none()
        }

        fn set_fail_remove(&self, fail: bool) {
            self.inner.lock().unwrap().fail_remove = fail;
        }

        fn set_fail_get(&self, fail: bool) {
            self.inner.lock().unwrap().fail_get = fail;
        }
    }

    impl LegacyKeychain for MemoryLegacyKeychain {
        fn get(&self) -> Result<Option<Provider>> {
            let state = self.inner.lock().unwrap();
            if state.fail_get {
                return Err("ASSISTANT_KEYCHAIN_UNAVAILABLE");
            }
            match state.raw.as_deref() {
                Some(raw) => serde_json::from_str(raw)
                    .map(Some)
                    .map_err(|_| "ASSISTANT_PROVIDER_INVALID"),
                None => Ok(None),
            }
        }

        fn remove(&self) -> Result<()> {
            let mut state = self.inner.lock().unwrap();
            if state.fail_remove {
                return Err("ASSISTANT_KEYCHAIN_UNAVAILABLE");
            }
            state.raw = None;
            Ok(())
        }
    }

    #[test]
    fn assistant_provider_stores_api_key_in_vault_and_survives_keychain_pruning() {
        const FIRST_KEY: &str = "sk-fixture-assistant-first-secret";
        const SECOND_KEY: &str = "sk-fixture-assistant-second-secret";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let legacy = MemoryLegacyKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };

        assert!(!has_vault_credentials(&storage.db).unwrap());
        assert_eq!(
            storage.save_assistant_provider(
                ProviderKind::Openai,
                "gpt-4o-mini".into(),
                "".to_owned().into(),
                &legacy,
            ),
            Err("ASSISTANT_KEY_REQUIRED")
        );
        assert_eq!(
            storage.save_assistant_provider(
                ProviderKind::Openai,
                "gpt-4o-mini".into(),
                "bad\nkey".to_owned().into(),
                &legacy,
            ),
            Err("ASSISTANT_PROVIDER_INVALID")
        );
        assert_eq!(
            storage
                .save_keychain(SaveKeychain {
                    id: "bad-kind".into(),
                    name: "Not SSH".into(),
                    kind: SecretKind::ApiKey,
                    username: String::new(),
                    material: Some(SecretInput::ApiKey {
                        api_key: FIRST_KEY.to_owned().into(),
                    }),
                    passphrase: None,
                    clear_passphrase: None,
                    otp: None,
                    clear_otp: None,
                })
                .err(),
            Some(secrets::INVALID_SECRET)
        );

        let saved = storage
            .save_assistant_provider(
                ProviderKind::Openai,
                " gpt-4o-mini ".into(),
                format!(" {FIRST_KEY} ").into(),
                &legacy,
            )
            .unwrap();
        assert_eq!(saved.kind, ProviderKind::Openai);
        assert_eq!(saved.model, "gpt-4o-mini");
        assert!(saved.has_key);
        assert!(!saved.legacy_keychain_cleanup_pending);
        assert!(!serde_json::to_string(&saved).unwrap().contains(FIRST_KEY));
        assert!(has_vault_credentials(&storage.db).unwrap());
        let first_ref = storage
            .read_default_provider_row()
            .unwrap()
            .unwrap()
            .secret_ref
            .unwrap();

        // Editing the model without a replacement key reuses the same vault record.
        let renamed = storage
            .save_assistant_provider(
                ProviderKind::Openai,
                "gpt-4.1-mini".into(),
                String::new().into(),
                &legacy,
            )
            .unwrap();
        assert_eq!(renamed.model, "gpt-4.1-mini");
        assert_eq!(
            storage
                .read_default_provider_row()
                .unwrap()
                .unwrap()
                .secret_ref
                .unwrap()
                .id,
            first_ref.id
        );
        assert_eq!(
            storage.save_assistant_provider(
                ProviderKind::Anthropic,
                "claude-sonnet".into(),
                String::new().into(),
                &legacy,
            ),
            Err("ASSISTANT_KEY_REQUIRED")
        );

        // Saving and removing an SSH keychain runs prune() and must keep the assistant API key.
        storage
            .save_keychain(SaveKeychain {
                id: "ssh-pw".into(),
                name: "SSH".into(),
                kind: SecretKind::Password,
                username: "operator".into(),
                material: Some(SecretInput::Password {
                    password: FIXTURE.to_owned().into(),
                }),
                passphrase: None,
                clear_passphrase: None,
                otp: None,
                clear_otp: None,
            })
            .unwrap();
        storage.remove_keychain("ssh-pw").unwrap();
        assert!(storage.keychains().unwrap().is_empty());
        assert_eq!(
            storage
                .load_assistant_provider(&legacy)
                .unwrap()
                .unwrap()
                .api_key
                .as_str(),
            FIRST_KEY
        );

        // Replacing the key writes a new vault record and prunes the old one.
        storage
            .save_assistant_provider(
                ProviderKind::Openai,
                "gpt-4.1-mini".into(),
                SECOND_KEY.to_owned().into(),
                &legacy,
            )
            .unwrap();
        let second_ref = storage
            .read_default_provider_row()
            .unwrap()
            .unwrap()
            .secret_ref
            .unwrap();
        assert_ne!(second_ref.id, first_ref.id);
        assert!(storage.broker.read_text(&first_ref).is_err());
        assert_eq!(
            storage
                .load_assistant_provider(&legacy)
                .unwrap()
                .unwrap()
                .api_key
                .as_str(),
            SECOND_KEY
        );

        for file in [DB_FILENAME, "vault.snap", "vault.meta.json"] {
            let data = std::fs::read(dir.path().join(file)).unwrap();
            let content = String::from_utf8_lossy(&data);
            assert!(!content.contains(FIRST_KEY));
            assert!(!content.contains(SECOND_KEY));
        }

        // Switching to Ollama removes the API key record from Stronghold.
        let ollama = storage
            .save_assistant_provider(
                ProviderKind::Ollama,
                "llama3.2".into(),
                String::new().into(),
                &legacy,
            )
            .unwrap();
        assert!(!ollama.has_key);
        assert!(!has_vault_credentials(&storage.db).unwrap());
        assert!(storage.broker.read_text(&second_ref).is_err());

        storage
            .save_assistant_provider(
                ProviderKind::Deepseek,
                "deepseek-chat".into(),
                FIRST_KEY.to_owned().into(),
                &legacy,
            )
            .unwrap();
        let third_ref = storage
            .read_default_provider_row()
            .unwrap()
            .unwrap()
            .secret_ref
            .unwrap();
        storage.clear_assistant_provider(&legacy).unwrap();
        assert!(storage
            .assistant_provider_settings(&legacy)
            .unwrap()
            .is_none());
        assert!(storage.broker.read_text(&third_ref).is_err());
        assert!(!has_vault_credentials(&storage.db).unwrap());
    }

    #[test]
    fn assistant_provider_respects_hardened_lock_and_allows_ollama() {
        const API_KEY: &str = "sk-fixture-hardened-secret";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let legacy = MemoryLegacyKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };
        storage
            .save_assistant_provider(
                ProviderKind::Anthropic,
                "claude-3-7-sonnet".into(),
                API_KEY.to_owned().into(),
                &legacy,
            )
            .unwrap();
        storage
            .broker
            .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
            .unwrap();
        assert!(storage.broker.lock());

        // Metadata remains readable while locked; secret reads and mutations are blocked.
        let meta = storage
            .assistant_provider_settings(&legacy)
            .unwrap()
            .unwrap();
        assert_eq!(meta.kind, ProviderKind::Anthropic);
        assert_eq!(meta.model, "claude-3-7-sonnet");
        assert!(meta.has_key);
        assert_eq!(
            storage.load_assistant_provider(&legacy).err(),
            Some(secrets::LOCKED)
        );
        assert_eq!(
            storage.save_assistant_provider(
                ProviderKind::Anthropic,
                "claude-4".into(),
                String::new().into(),
                &legacy,
            ),
            Err(secrets::LOCKED)
        );
        assert_eq!(
            storage.save_assistant_provider(
                ProviderKind::Ollama,
                "llama3.2".into(),
                String::new().into(),
                &legacy,
            ),
            Err(secrets::LOCKED)
        );
        assert_eq!(
            storage.clear_assistant_provider(&legacy),
            Err(secrets::LOCKED)
        );

        storage.broker.unlock(PASSPHRASE.to_owned().into()).unwrap();
        assert_eq!(
            storage
                .load_assistant_provider(&legacy)
                .unwrap()
                .unwrap()
                .api_key
                .as_str(),
            API_KEY
        );
        storage
            .save_assistant_provider(
                ProviderKind::Ollama,
                "llama3.2".into(),
                String::new().into(),
                &legacy,
            )
            .unwrap();
        assert!(storage.broker.lock());
        assert_eq!(
            storage
                .load_assistant_provider(&legacy)
                .unwrap()
                .unwrap()
                .model,
            "llama3.2"
        );
        storage
            .save_assistant_provider(
                ProviderKind::Ollama,
                "qwen2.5-coder".into(),
                String::new().into(),
                &legacy,
            )
            .unwrap();
        storage.clear_assistant_provider(&legacy).unwrap();
        assert!(storage
            .assistant_provider_settings(&legacy)
            .unwrap()
            .is_none());
    }

    #[test]
    fn migrates_legacy_assistant_provider_keychain_and_retries_cleanup() {
        const LEGACY_KEY: &str = "sk-fixture-legacy-keychain-secret";

        // 1. Standard mode migration with initial legacy delete failure and retry.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let legacy =
            MemoryLegacyKeychain::with_provider(ProviderKind::Openai, "gpt-4o-mini", LEGACY_KEY);
        legacy.set_fail_remove(true);
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };
        let settings = storage
            .assistant_provider_settings(&legacy)
            .unwrap()
            .unwrap();
        assert_eq!(settings.kind, ProviderKind::Openai);
        assert!(settings.has_key);
        assert!(settings.legacy_keychain_cleanup_pending);
        assert!(!legacy.is_empty());
        assert_eq!(
            storage.clear_assistant_provider(&legacy),
            Err("ASSISTANT_KEYCHAIN_UNAVAILABLE")
        );
        legacy.set_fail_remove(false);
        storage.retry_legacy_provider_cleanup(&legacy).unwrap();
        assert!(legacy.is_empty());
        let cleaned = storage
            .assistant_provider_settings(&legacy)
            .unwrap()
            .unwrap();
        assert!(!cleaned.legacy_keychain_cleanup_pending);
        assert_eq!(
            storage
                .load_assistant_provider(&legacy)
                .unwrap()
                .unwrap()
                .api_key
                .as_str(),
            LEGACY_KEY
        );

        // 2. Hardened locked mode defers migration without deleting the legacy entry.
        let dir2 = tempfile::tempdir().unwrap();
        let path2 = dir2.path().join(DB_FILENAME);
        let keychain2 = MemoryKeychain::default();
        let legacy2 = MemoryLegacyKeychain::with_provider(
            ProviderKind::Deepseek,
            "deepseek-chat",
            LEGACY_KEY,
        );
        let mut storage2 = Storage {
            db: open_db(&path2).unwrap(),
            broker: keychain2.open_broker(dir2.path(), false),
            legacy_provider_absent: false,
        };
        storage2.broker.auto_unlock().unwrap();
        storage2
            .broker
            .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
            .unwrap();
        assert!(storage2.broker.lock());

        let deferred = storage2
            .assistant_provider_settings(&legacy2)
            .unwrap()
            .unwrap();
        assert_eq!(deferred.kind, ProviderKind::Deepseek);
        assert!(deferred.has_key);
        assert!(!legacy2.is_empty());
        assert!(storage2.read_default_provider_row().unwrap().is_none());
        assert_eq!(
            storage2.load_assistant_provider(&legacy2).err(),
            Some(secrets::LOCKED)
        );
        assert_eq!(
            storage2.save_assistant_provider(
                ProviderKind::Deepseek,
                "deepseek-reasoner".into(),
                String::new().into(),
                &legacy2,
            ),
            Err(secrets::LOCKED)
        );

        storage2
            .broker
            .unlock(PASSPHRASE.to_owned().into())
            .unwrap();
        storage2
            .migrate_legacy_assistant_provider(&legacy2)
            .unwrap();
        assert!(legacy2.is_empty());
        assert!(storage2.read_default_provider_row().unwrap().is_some());
        assert_eq!(
            storage2
                .load_assistant_provider(&legacy2)
                .unwrap()
                .unwrap()
                .api_key
                .as_str(),
            LEGACY_KEY
        );

        // 3. Hardened mode without an OS keychain still loads empty metadata and saves Ollama.
        let dir3 = tempfile::tempdir().unwrap();
        let path3 = dir3.path().join(DB_FILENAME);
        let keychain3 = MemoryKeychain::default();
        let broken_legacy = MemoryLegacyKeychain::default();
        broken_legacy.set_fail_get(true);
        let mut storage3 = Storage {
            db: open_db(&path3).unwrap(),
            broker: keychain3.open_broker(dir3.path(), false),
            legacy_provider_absent: false,
        };
        storage3.broker.auto_unlock().unwrap();
        storage3
            .broker
            .change_mode(Mode::Hardened, Some(PASSPHRASE.to_owned().into()), None)
            .unwrap();
        assert!(storage3.broker.lock());
        assert!(storage3
            .assistant_provider_settings(&broken_legacy)
            .unwrap()
            .is_none());
        assert!(storage3
            .save_assistant_provider(
                ProviderKind::Ollama,
                "llama3.2".into(),
                String::new().into(),
                &broken_legacy,
            )
            .is_ok());
    }

    #[test]
    fn v9_multi_provider_vaults_proxy_password_and_headers_and_migrates_v8_rows() {
        const API_KEY: &str = "sk-enterprise-gateway-secret";
        const PROXY_PW: &str = "corp-socks5-proxy-secret";
        const HEADER_VAL: &str = "tenant-auth-secret-token";

        // 1. Verify v8 -> v9 lossless migration of assistant_provider.
        let dir_mig = tempfile::tempdir().unwrap();
        let path_mig = dir_mig.path().join(DB_FILENAME);
        let db = Connection::open(&path_mig).unwrap();
        db.execute_batch(
            "CREATE TABLE schema_version (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL);
             INSERT INTO schema_version VALUES (1, 8);
             CREATE TABLE keychains (id TEXT PRIMARY KEY, name TEXT NOT NULL, username TEXT NOT NULL, kind TEXT NOT NULL);
             CREATE TABLE secret_refs (id TEXT PRIMARY KEY, keychain_id TEXT NOT NULL, kind TEXT NOT NULL, created_at INTEGER NOT NULL, otp_counter INTEGER);
             CREATE TABLE host_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL);
             CREATE TABLE hosts (id TEXT PRIMARY KEY, name TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL, secret_id TEXT, auth_method TEXT NOT NULL, identity_file TEXT, agent_socket TEXT, agent_identity TEXT, group_id TEXT, color TEXT, icon TEXT, keepalive_seconds INTEGER, ssh_options TEXT NOT NULL DEFAULT '[]');
             CREATE TABLE route_hops (owner_id TEXT NOT NULL, position INTEGER NOT NULL, hop_kind TEXT NOT NULL, ref_id TEXT, PRIMARY KEY (owner_id, position));
             CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
             CREATE TABLE host_tags (host_id TEXT NOT NULL, tag_id TEXT NOT NULL, PRIMARY KEY (host_id, tag_id));
             CREATE TABLE forwarding_rules (id TEXT PRIMARY KEY, host_id TEXT NOT NULL, kind TEXT NOT NULL, protocol TEXT, bind_address TEXT NOT NULL, bind_port INTEGER NOT NULL, destination_address TEXT, destination_port INTEGER, auto_start INTEGER NOT NULL DEFAULT 0, allow_non_loopback INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE connection_history (id INTEGER PRIMARY KEY, host_id TEXT, connected_at INTEGER NOT NULL DEFAULT (unixepoch()));
             CREATE TABLE assistant_provider (id INTEGER PRIMARY KEY CHECK (id = 1), kind TEXT NOT NULL, model TEXT NOT NULL, secret_id TEXT, secret_created_at INTEGER, legacy_cleanup_pending INTEGER NOT NULL DEFAULT 0);
             INSERT INTO assistant_provider VALUES (1, 'anthropic', 'claude-sonnet-4-6', '11111111-1111-4111-8111-111111111111', 1700000000, 0);",
        )
        .unwrap();
        db.execute_batch(terminal_data::SCHEMA).unwrap();
        db.execute(
            "INSERT INTO terminal_history(host_name,command) VALUES('sample','pwd')",
            [],
        )
        .unwrap();
        drop(db);

        let migrated = open_db(&path_mig).unwrap();
        let previous: (String, Option<String>) = migrated
            .query_row("SELECT command,host_id FROM terminal_history", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(previous, ("pwd".to_owned(), None));
        let (kind, model, secret_id, model_count): (String, String, String, i64) = migrated
            .query_row(
                "SELECT p.kind, p.selected_model, p.secret_id,
                        (SELECT count(*) FROM assistant_models m WHERE m.provider_id = p.id)
                 FROM assistant_providers p WHERE p.id = 'default'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(kind, "anthropic");
        assert_eq!(model, "claude-sonnet-4-6");
        assert_eq!(secret_id, "11111111-1111-4111-8111-111111111111");
        assert_eq!(model_count, 1);

        // 2. Verify multi-provider vaulted secrets + save_keychain allowlist.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let keychain = MemoryKeychain::default();
        let legacy = MemoryLegacyKeychain::default();
        let mut storage = Storage {
            db: open_db(&path).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        };

        for forbidden in [
            SecretKind::ApiKey,
            SecretKind::ProxyPassword,
            SecretKind::CustomHeaders,
        ] {
            assert_eq!(
                storage
                    .save_keychain(SaveKeychain {
                        id: "bad".into(),
                        name: "Bad".into(),
                        kind: forbidden,
                        username: String::new(),
                        material: None,
                        passphrase: None,
                        clear_passphrase: None,
                        otp: None,
                        clear_otp: None,
                    })
                    .err(),
                Some(secrets::INVALID_SECRET)
            );
        }

        let mut custom_headers = std::collections::BTreeMap::new();
        custom_headers.insert("X-Corp-Token".into(), HEADER_VAL.into());
        custom_headers.insert("Host".into(), "evil.example.com".into());

        let profile = storage
            .save_assistant_provider_profile(
                SaveAssistantProviderInput {
                    id: None,
                    name: "Corp Gateway".into(),
                    kind: "custom-openai".into(),
                    api_compatibility: Some("openai-compatible".into()),
                    api_style: Some("responses".into()),
                    auth_style: Some("bearer".into()),
                    base_url: Some("https://llm.corp.internal/v1".into()),
                    models_url: Some("https://llm.corp.internal/models".into()),
                    proxy_mode: Some("manual".into()),
                    proxy_url: Some(format!("socks5h://alice:{PROXY_PW}@proxy.corp:1080")),
                    proxy_username: None,
                    proxy_password: None,
                    clear_proxy_password: false,
                    skip_tls_verify: true,
                    context_window_override: Some(256_000),
                    max_output_tokens: Some(8_192),
                    enabled: Some(true),
                    is_default: Some(true),
                    selected_model: Some("gpt-5.4".into()),
                    api_key: Some(API_KEY.to_owned().into()),
                    clear_api_key: false,
                    custom_headers: Some(custom_headers),
                },
                &legacy,
            )
            .unwrap();

        assert_eq!(
            profile.proxy_url.as_deref(),
            Some("socks5h://proxy.corp:1080")
        );
        assert_eq!(profile.proxy_username.as_deref(), Some("alice"));
        assert!(profile.has_proxy_password);
        assert!(profile.has_key);
        assert_eq!(profile.header_names, vec!["X-Corp-Token"]);
        assert!(has_vault_credentials(&storage.db).unwrap());

        // Pruning must retain all 3 vaulted secrets for the provider.
        storage.prune().unwrap();
        let runtime = storage
            .resolve_assistant_runtime(Some(&profile.id), None, Some("max"), &legacy)
            .unwrap()
            .unwrap();
        assert_eq!(runtime.api_key.as_str(), API_KEY);
        assert_eq!(runtime.proxy_password.as_ref().unwrap().as_str(), PROXY_PW);
        assert_eq!(
            runtime
                .custom_headers
                .get("X-Corp-Token")
                .map(String::as_str),
            Some(HEADER_VAL)
        );
        assert_eq!(runtime.reasoning_effort, "max");
        runtime.validate_chat_model().unwrap();
        storage
            .db
            .execute(
                "UPDATE assistant_models SET enabled = 0 WHERE provider_id = ?1",
                [&profile.id],
            )
            .unwrap();
        let disabled = storage
            .resolve_assistant_runtime(Some(&profile.id), Some("gpt-5.4"), None, &legacy)
            .unwrap()
            .unwrap();
        assert_eq!(
            disabled.validate_chat_model(),
            Err("ASSISTANT_MODEL_REQUIRED")
        );
        assert_eq!(
            storage
                .set_active_assistant_provider(&profile.id, Some("gpt-5.4".into()))
                .err(),
            Some("ASSISTANT_MODEL_REQUIRED")
        );
        storage
            .toggle_assistant_provider_enabled(&profile.id, false)
            .unwrap();
        assert_eq!(
            storage
                .resolve_assistant_runtime(None, None, None, &legacy)
                .err(),
            Some("ASSISTANT_PROVIDER_REQUIRED")
        );
        assert_eq!(
            storage
                .resolve_assistant_runtime_metadata(Some(&profile.id), None, &legacy)
                .unwrap()
                .unwrap()
                .validate_chat_model(),
            Err("ASSISTANT_PROVIDER_REQUIRED")
        );

        drop(storage);
        for file in [DB_FILENAME, "vault.snap", "vault.meta.json"] {
            let data = std::fs::read(dir.path().join(file)).unwrap();
            let text = String::from_utf8_lossy(&data);
            assert!(!text.contains(API_KEY));
            assert!(!text.contains(PROXY_PW));
            assert!(!text.contains(HEADER_VAL));
        }
    }
}
