//! Unified logical Host + multi-protocol Connection storage model (schema v14)
//! and transactional migration from legacy v12 `hosts` + `desktop_profiles`.

use super::{blocking, AuthMethod, Host, HostDetails, HostTarget, Result, Storage, DB_ERROR};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use tauri::AppHandle;

pub(crate) const SCHEMA_V14: &str = "
CREATE TABLE schema_version (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL);
CREATE TABLE keychains (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    username TEXT NOT NULL,
    kind TEXT NOT NULL,
    revision INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE secret_refs (
    id TEXT PRIMARY KEY,
    keychain_id TEXT NOT NULL REFERENCES keychains(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('PASSWORD', 'SSH_KEY', 'KEY_PASSPHRASE', 'OTP_SEED')),
    created_at INTEGER NOT NULL,
    otp_counter INTEGER,
    UNIQUE (keychain_id, kind)
);
CREATE TABLE host_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
CREATE TABLE host_records (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    address TEXT NOT NULL,
    environment TEXT,
    operating_system TEXT,
    group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL,
    color TEXT,
    icon TEXT,
    favorite INTEGER NOT NULL DEFAULT 0,
    managed_device_id TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE host_record_tags (
    host_id TEXT NOT NULL REFERENCES host_records(id) ON DELETE CASCADE,
    tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (host_id, tag_id)
);
CREATE TABLE connections (
    id TEXT PRIMARY KEY,
    host_id TEXT NOT NULL REFERENCES host_records(id) ON DELETE CASCADE,
    label TEXT NOT NULL DEFAULT '',
    protocol TEXT NOT NULL CHECK (protocol IN ('ssh', 'rdp', 'vnc')),
    host_override TEXT,
    port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
    username TEXT NOT NULL DEFAULT '',
    secret_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
    auth_method TEXT NOT NULL DEFAULT 'password',
    identity_file TEXT,
    agent_socket TEXT,
    agent_identity TEXT,
    keepalive_seconds INTEGER,
    ssh_options TEXT NOT NULL DEFAULT '[]',
    ai_prompt TEXT,
    ai_permissions TEXT,
    desktop_tls INTEGER NOT NULL DEFAULT 0,
    desktop_resolution TEXT NOT NULL DEFAULT '1920x1080',
    desktop_ssh_connection_id TEXT REFERENCES connections(id) ON DELETE RESTRICT,
    desktop_preferences TEXT NOT NULL DEFAULT '{}',
    repair_issue TEXT,
    revision INTEGER NOT NULL DEFAULT 1,
    updated_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE INDEX connections_host ON connections(host_id);
CREATE INDEX connections_keychain ON connections(secret_id);
CREATE INDEX connections_desktop_ssh ON connections(desktop_ssh_connection_id);
CREATE TABLE route_hops (
    owner_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    hop_kind TEXT NOT NULL CHECK (hop_kind IN ('ssh_host', 'proxy_system', 'proxy_profile')),
    ref_id TEXT,
    PRIMARY KEY (owner_id, position)
);
CREATE INDEX route_hops_ref ON route_hops(hop_kind, ref_id);
CREATE TABLE forwarding_rules (
    id TEXT PRIMARY KEY,
    host_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    protocol TEXT,
    bind_address TEXT NOT NULL,
    bind_port INTEGER NOT NULL,
    destination_address TEXT,
    destination_port INTEGER,
    auto_start INTEGER NOT NULL DEFAULT 0,
    allow_non_loopback INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE connection_history (
    id INTEGER PRIMARY KEY,
    host_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
    connected_at INTEGER NOT NULL DEFAULT (unixepoch())
);
CREATE TABLE desktop_certificates (
    endpoint TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL
);
CREATE TABLE migration_id_map (
    source_type TEXT NOT NULL,
    source_id TEXT NOT NULL,
    host_id TEXT NOT NULL,
    connection_id TEXT NOT NULL,
    PRIMARY KEY (source_type, source_id)
);
CREATE TABLE sync_tombstones (
    entity_type TEXT NOT NULL,
    entity_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    deleted_at INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (entity_type, entity_id)
);";

pub(crate) const SFTP_SCHEMA_V13: &str = "
CREATE TABLE IF NOT EXISTS sftp_bookmarks (
    host_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    PRIMARY KEY (host_id, path)
);
CREATE TABLE IF NOT EXISTS sftp_transfers (
    id TEXT PRIMARY KEY,
    job TEXT NOT NULL
);";

fn default_revision() -> i64 {
    1
}

fn default_resolution() -> String {
    "1920x1080".to_owned()
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum DesktopRsaMode {
    #[default]
    Off,
    Encrypted,
    LoginOnly,
}

#[derive(Clone, Default, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct DesktopPreferences {
    pub rsa: DesktopRsaMode,
    pub sound: bool,
    pub span: bool,
    pub view_only: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ConnectionProtocol {
    Ssh,
    Rdp,
    Vnc,
}

impl ConnectionProtocol {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Ssh => "ssh",
            Self::Rdp => "rdp",
            Self::Vnc => "vnc",
        }
    }

    pub(crate) fn parse(raw: &str) -> std::result::Result<Self, rusqlite::Error> {
        match raw {
            "ssh" => Ok(Self::Ssh),
            "rdp" => Ok(Self::Rdp),
            "vnc" => Ok(Self::Vnc),
            _ => Err(rusqlite::Error::InvalidQuery),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionRecord {
    pub id: String,
    pub host_id: String,
    #[serde(default)]
    pub label: String,
    pub protocol: ConnectionProtocol,
    #[serde(default)]
    pub host_override: Option<String>,
    #[serde(default)]
    pub effective_host: String,
    pub port: u16,
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub secret_id: Option<String>,
    #[serde(default)]
    pub auth_method: AuthMethod,
    #[serde(default)]
    pub identity_file: Option<String>,
    #[serde(default)]
    pub agent_socket: Option<String>,
    #[serde(default)]
    pub agent_identity: Option<String>,
    #[serde(default)]
    pub route_hops: Vec<String>,
    #[serde(default)]
    pub use_system_proxy: bool,
    #[serde(default)]
    pub keepalive_seconds: Option<u32>,
    #[serde(default)]
    pub ssh_options: Vec<String>,
    #[serde(default)]
    pub ai_prompt: Option<String>,
    #[serde(default)]
    pub ai_permissions: Option<String>,
    #[serde(default)]
    pub desktop_tls: bool,
    #[serde(default = "default_resolution")]
    pub desktop_resolution: String,
    #[serde(default)]
    pub desktop_ssh_connection_id: Option<String>,
    #[serde(default)]
    pub desktop_preferences: DesktopPreferences,
    #[serde(default)]
    pub repair_issue: Option<String>,
    #[serde(default = "default_revision")]
    pub revision: i64,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostRecord {
    pub id: String,
    pub name: String,
    pub address: String,
    #[serde(default)]
    pub environment: Option<String>,
    #[serde(default)]
    pub operating_system: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub managed_device_id: Option<String>,
    #[serde(default = "default_revision")]
    pub revision: i64,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub connections: Vec<ConnectionRecord>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MigrationIdMapping {
    pub source_type: String,
    pub source_id: String,
    pub host_id: String,
    pub connection_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AffectedConnection {
    pub connection_id: String,
    pub label: String,
    pub protocol: ConnectionProtocol,
    pub account: String,
    pub inherits_host_address: bool,
    pub previous_host: String,
    pub next_host: String,
    pub port: u16,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DependencyRef {
    pub connection_id: String,
    pub host_id: String,
    pub host_name: String,
    pub label: String,
    pub protocol: ConnectionProtocol,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ConnectionDependencies {
    pub connection_id: String,
    pub label: String,
    pub protocol: ConnectionProtocol,
    pub dependent_jumps: Vec<DependencyRef>,
    pub dependent_desktops: Vec<DependencyRef>,
    pub forwarding_rule_count: usize,
    pub blocked: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostImpactPreview {
    pub address_changed: bool,
    pub affected_connections: Vec<AffectedConnection>,
    pub removed_connections: Vec<ConnectionDependencies>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MoveConnectionPreview {
    pub connection_id: String,
    pub from_host_id: String,
    pub from_host_name: String,
    pub to_host_id: String,
    pub to_host_name: String,
    pub preserves_id: bool,
    pub inherits_host_address: bool,
    pub effective_host_before: String,
    pub effective_host_after_inherit: String,
    pub trust_scope_changes: bool,
    pub dependent_jumps: Vec<DependencyRef>,
    pub dependent_desktops: Vec<DependencyRef>,
    pub forwarding_rule_count: usize,
}

/// Deterministic UUIDv5-shaped ID derived from `(namespace, source_id)` so retried
/// migrations after interruption produce identical IDs without relying on row numbers.
pub(crate) fn deterministic_id(namespace: &str, source_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"club.geekfun.anyterm/v13/");
    hasher.update(namespace.as_bytes());
    hasher.update([0]);
    hasher.update(source_id.as_bytes());
    let digest = hasher.finalize();
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    uuid::Uuid::from_bytes(bytes).to_string()
}

fn table_exists(tx: &Transaction<'_>, name: &str) -> Result<bool> {
    tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = ?1)",
        [name],
        |row| row.get(0),
    )
    .map_err(|_| DB_ERROR)
}

fn column_exists(tx: &Transaction<'_>, table: &str, column: &str) -> Result<bool> {
    tx.column_exists(None, table, column).map_err(|_| DB_ERROR)
}

fn append_issue(issues: &mut Vec<String>, issue: String) {
    if !issues.contains(&issue) {
        issues.push(issue);
    }
}

pub(super) fn normalize_password_links(tx: &Transaction<'_>) -> Result<()> {
    // Preserve conflicting values until the operator confirms the account in the host editor.
    // Never reinterpret a key passphrase or an OTP reference as a password login.
    tx.execute_batch(
        "UPDATE connections AS c
         SET username = CASE WHEN trim(c.username) = trim(k.username) THEN '' ELSE c.username END,
             repair_issue = CASE WHEN trim(c.username) <> trim(k.username)
                THEN coalesce(c.repair_issue || ', ', '') || 'credential_account'
                ELSE c.repair_issue END,
             revision = c.revision + 1, updated_at = unixepoch()
         FROM keychains AS k
         WHERE c.secret_id = k.id AND k.kind = 'PASSWORD'
           AND (c.protocol <> 'ssh' OR c.auth_method = 'password')
           AND c.username <> '' AND instr(coalesce(c.repair_issue, ''), 'credential_account') = 0;",
    )
    .map_err(|_| DB_ERROR)
}

/// Transactional v12 -> v13 migration.
/// Runs inside `open_db`'s IMMEDIATE transaction with foreign keys OFF; verifies exact
/// record counts and `pragma_foreign_key_check` before dropping legacy tables and committing.
pub(crate) fn migrate_v12_to_v13(tx: &Transaction<'_>) -> Result<()> {
    if !column_exists(tx, "keychains", "revision")? {
        tx.execute_batch(
            "ALTER TABLE keychains ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;
             ALTER TABLE keychains ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0;
             UPDATE keychains SET updated_at = unixepoch() WHERE updated_at = 0;",
        )
        .map_err(|_| DB_ERROR)?;
    }

    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS host_groups (id TEXT PRIMARY KEY, name TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
         CREATE TABLE IF NOT EXISTS desktop_certificates (
             endpoint TEXT PRIMARY KEY,
             fingerprint TEXT NOT NULL
         );
         CREATE TABLE host_records (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             address TEXT NOT NULL,
             environment TEXT,
             group_id TEXT REFERENCES host_groups(id) ON DELETE SET NULL,
             color TEXT,
             icon TEXT,
             favorite INTEGER NOT NULL DEFAULT 0,
             managed_device_id TEXT,
             revision INTEGER NOT NULL DEFAULT 1,
             updated_at INTEGER NOT NULL DEFAULT (unixepoch())
         );
         CREATE TABLE host_record_tags (
             host_id TEXT NOT NULL REFERENCES host_records(id) ON DELETE CASCADE,
             tag_id TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
             PRIMARY KEY (host_id, tag_id)
         );
         CREATE TABLE connections (
             id TEXT PRIMARY KEY,
             host_id TEXT NOT NULL REFERENCES host_records(id) ON DELETE CASCADE,
             label TEXT NOT NULL DEFAULT '',
             protocol TEXT NOT NULL CHECK (protocol IN ('ssh', 'rdp', 'vnc')),
             host_override TEXT,
             port INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
             username TEXT NOT NULL DEFAULT '',
             secret_id TEXT REFERENCES keychains(id) ON DELETE RESTRICT,
             auth_method TEXT NOT NULL DEFAULT 'password',
             identity_file TEXT,
             agent_socket TEXT,
             agent_identity TEXT,
             keepalive_seconds INTEGER,
             ssh_options TEXT NOT NULL DEFAULT '[]',
             ai_prompt TEXT,
             ai_permissions TEXT,
             desktop_tls INTEGER NOT NULL DEFAULT 0,
             desktop_resolution TEXT NOT NULL DEFAULT '1920x1080',
             desktop_ssh_connection_id TEXT REFERENCES connections(id) ON DELETE RESTRICT,
             desktop_preferences TEXT NOT NULL DEFAULT '{}',
             repair_issue TEXT,
             revision INTEGER NOT NULL DEFAULT 1,
             updated_at INTEGER NOT NULL DEFAULT (unixepoch())
         );
         CREATE INDEX connections_host ON connections(host_id);
         CREATE INDEX connections_keychain ON connections(secret_id);
         CREATE INDEX connections_desktop_ssh ON connections(desktop_ssh_connection_id);
         CREATE TABLE migration_id_map (
             source_type TEXT NOT NULL,
             source_id TEXT NOT NULL,
             host_id TEXT NOT NULL,
             connection_id TEXT NOT NULL,
             PRIMARY KEY (source_type, source_id)
         );
         CREATE TABLE sync_tombstones (
             entity_type TEXT NOT NULL,
             entity_id TEXT NOT NULL,
             revision INTEGER NOT NULL,
             deleted_at INTEGER NOT NULL DEFAULT (unixepoch()),
             PRIMARY KEY (entity_type, entity_id)
         );",
    )
    .map_err(|_| DB_ERROR)?;

    // Gather existing keychains and groups so dangling refs can be detected cleanly.
    let keychains: HashMap<String, String> = {
        let mut stmt = tx
            .prepare("SELECT id, kind FROM keychains")
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<HashMap<_, _>>>()
            .map_err(|_| DB_ERROR)?
    };
    let groups: HashSet<String> = {
        let mut stmt = tx
            .prepare("SELECT id FROM host_groups")
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<HashSet<_>>>()
            .map_err(|_| DB_ERROR)?
    };

    // 1. Read legacy SSH hosts.
    struct LegacySsh {
        id: String,
        name: String,
        host: String,
        port: u16,
        username: String,
        secret_id: Option<String>,
        auth_method: String,
        identity_file: Option<String>,
        agent_socket: Option<String>,
        agent_identity: Option<String>,
        group_id: Option<String>,
        color: Option<String>,
        icon: Option<String>,
        keepalive_seconds: Option<u32>,
        ssh_options: String,
        ai_prompt: Option<String>,
        ai_permissions: Option<String>,
    }
    let legacy_ssh: Vec<LegacySsh> = if table_exists(tx, "hosts")? {
        let mut stmt = tx
            .prepare(
                "SELECT id, name, host, port, username, secret_id, auth_method, identity_file,
                        agent_socket, agent_identity, group_id, color, icon, keepalive_seconds,
                        ssh_options, ai_prompt, ai_permissions
                 FROM hosts ORDER BY id",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LegacySsh {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    host: row.get(2)?,
                    port: row.get(3)?,
                    username: row.get(4)?,
                    secret_id: row.get(5)?,
                    auth_method: row.get(6)?,
                    identity_file: row.get(7)?,
                    agent_socket: row.get(8)?,
                    agent_identity: row.get(9)?,
                    group_id: row.get(10)?,
                    color: row.get(11)?,
                    icon: row.get(12)?,
                    keepalive_seconds: row.get(13)?,
                    ssh_options: row.get(14)?,
                    ai_prompt: row.get(15)?,
                    ai_permissions: row.get(16)?,
                })
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?
    } else {
        Vec::new()
    };
    let ssh_ids: HashSet<String> = legacy_ssh.iter().map(|row| row.id.clone()).collect();

    // Read legacy route_hops to inspect for missing jump targets before rewriting.
    let legacy_hops: Vec<(String, i64, String, Option<String>)> = if table_exists(tx, "route_hops")?
    {
        let mut stmt = tx
            .prepare("SELECT owner_id, position, hop_kind, ref_id FROM route_hops ORDER BY owner_id, position")
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?
    } else {
        Vec::new()
    };

    let mut hop_issues: HashMap<String, Vec<String>> = HashMap::new();
    let mut valid_hops: Vec<(String, i64, String, Option<String>)> = Vec::new();
    for (owner_id, position, hop_kind, ref_id) in legacy_hops {
        if !ssh_ids.contains(&owner_id) {
            continue;
        }
        if hop_kind == "ssh_host" {
            match ref_id.as_deref() {
                Some(target) if target != owner_id && ssh_ids.contains(target) => {
                    valid_hops.push((owner_id, position, hop_kind, ref_id));
                }
                missing => {
                    let entry = hop_issues.entry(owner_id).or_default();
                    append_issue(
                        entry,
                        format!("MISSING_JUMP_HOP:{}", missing.unwrap_or("unknown")),
                    );
                }
            }
        } else {
            valid_hops.push((owner_id, position, hop_kind, ref_id));
        }
    }

    let mut ssh_host_id_map: HashMap<String, String> = HashMap::new();
    let mut used_connection_ids: HashSet<String> = HashSet::new();

    for row in &legacy_ssh {
        let host_id = deterministic_id("host-from-ssh", &row.id);
        let conn_id = row.id.clone();
        let mut issues = hop_issues.remove(&row.id).unwrap_or_default();

        let secret_id = match row.secret_id.as_deref() {
            Some(kid) if keychains.contains_key(kid) => Some(kid.to_owned()),
            Some(kid) => {
                append_issue(&mut issues, format!("MISSING_CREDENTIAL:{kid}"));
                None
            }
            None => None,
        };
        let group_id = row
            .group_id
            .as_deref()
            .filter(|gid| groups.contains(*gid))
            .map(str::to_owned);
        let repair_issue = if issues.is_empty() {
            None
        } else {
            Some(issues.join(";"))
        };

        tx.execute(
            "INSERT INTO host_records (id, name, address, group_id, color, icon)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![host_id, row.name, row.host, group_id, row.color, row.icon],
        )
        .map_err(|_| DB_ERROR)?;

        tx.execute(
            "INSERT INTO connections (
                id, host_id, label, protocol, host_override, port, username, secret_id,
                auth_method, identity_file, agent_socket, agent_identity, keepalive_seconds,
                ssh_options, ai_prompt, ai_permissions, repair_issue
             ) VALUES (?1, ?2, '', 'ssh', NULL, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                conn_id,
                host_id,
                row.port,
                row.username,
                secret_id,
                row.auth_method,
                row.identity_file,
                row.agent_socket,
                row.agent_identity,
                row.keepalive_seconds,
                row.ssh_options,
                row.ai_prompt,
                row.ai_permissions,
                repair_issue
            ],
        )
        .map_err(|_| DB_ERROR)?;

        tx.execute(
            "INSERT INTO migration_id_map (source_type, source_id, host_id, connection_id)
             VALUES ('ssh_host', ?1, ?2, ?3)",
            params![row.id, host_id, conn_id],
        )
        .map_err(|_| DB_ERROR)?;

        used_connection_ids.insert(conn_id);
        ssh_host_id_map.insert(row.id.clone(), host_id);
    }

    // Migrate host_tags -> host_record_tags when both columns exist.
    let mut legacy_tag_count: i64 = 0;
    if table_exists(tx, "host_tags")? && column_exists(tx, "host_tags", "tag_id")? {
        let mut stmt = tx
            .prepare("SELECT host_id, tag_id FROM host_tags")
            .map_err(|_| DB_ERROR)?;
        let pairs: Vec<(String, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|_| DB_ERROR)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?;
        let valid_tags: HashSet<String> = {
            let mut ts = tx.prepare("SELECT id FROM tags").map_err(|_| DB_ERROR)?;
            let mapped = ts
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(|_| DB_ERROR)?;
            mapped
                .collect::<rusqlite::Result<HashSet<_>>>()
                .map_err(|_| DB_ERROR)?
        };
        for (old_host_id, tag_id) in pairs {
            if let Some(new_host_id) = ssh_host_id_map.get(&old_host_id) {
                if valid_tags.contains(&tag_id) {
                    legacy_tag_count += tx.execute(
                        "INSERT OR IGNORE INTO host_record_tags (host_id, tag_id) VALUES (?1, ?2)",
                        params![new_host_id, tag_id],
                    )
                    .map_err(|_| DB_ERROR)? as i64;
                }
            }
        }
    }

    // 2. Read and migrate legacy desktop_profiles (never auto-merged with SSH hosts).
    struct LegacyDesktop {
        id: String,
        name: String,
        protocol: String,
        host: String,
        port: u16,
        username: String,
        tls: bool,
        ssh_host_id: Option<String>,
        keychain_id: Option<String>,
        resolution: String,
        preferences: String,
    }
    let legacy_desktops: Vec<LegacyDesktop> = if table_exists(tx, "desktop_profiles")? {
        let mut stmt = tx
            .prepare(
                "SELECT id, name, protocol, host, port, username, tls, ssh_host_id,
                        keychain_id, resolution, preferences
                 FROM desktop_profiles ORDER BY id",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(LegacyDesktop {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    protocol: row.get(2)?,
                    host: row.get(3)?,
                    port: row.get(4)?,
                    username: row.get(5)?,
                    tls: row.get(6)?,
                    ssh_host_id: row.get(7)?,
                    keychain_id: row.get(8)?,
                    resolution: row.get(9)?,
                    preferences: row.get(10)?,
                })
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?
    } else {
        Vec::new()
    };

    for row in &legacy_desktops {
        let host_id = deterministic_id("host-from-desktop", &row.id);
        let conn_id = if used_connection_ids.contains(&row.id) {
            deterministic_id("conn-from-desktop-collision", &row.id)
        } else {
            row.id.clone()
        };
        let mut issues = Vec::new();
        let ssh_conn_id = match row.ssh_host_id.as_deref() {
            Some(sid) if ssh_ids.contains(sid) => Some(sid.to_owned()),
            Some(sid) => {
                append_issue(&mut issues, format!("MISSING_SSH_ROUTE:{sid}"));
                None
            }
            None => None,
        };
        let secret_id = match row.keychain_id.as_deref() {
            Some(kid) if keychains.get(kid).map(String::as_str) == Some("PASSWORD") => {
                Some(kid.to_owned())
            }
            Some(kid) => {
                append_issue(&mut issues, format!("MISSING_CREDENTIAL:{kid}"));
                None
            }
            None => None,
        };
        let repair_issue = if issues.is_empty() {
            None
        } else {
            Some(issues.join(";"))
        };
        let prefs_json = match serde_json::from_str::<DesktopPreferences>(&row.preferences) {
            Ok(prefs) => serde_json::to_string(&prefs).map_err(|_| DB_ERROR)?,
            Err(_) => {
                append_issue(&mut issues, "INVALID_DESKTOP_PREFERENCES".into());
                "{}".to_owned()
            }
        };
        let repair_issue = if issues.is_empty() {
            repair_issue
        } else {
            Some(issues.join(";"))
        };

        tx.execute(
            "INSERT INTO host_records (id, name, address) VALUES (?1, ?2, ?3)",
            params![host_id, row.name, row.host],
        )
        .map_err(|_| DB_ERROR)?;

        tx.execute(
            "INSERT INTO connections (
                id, host_id, label, protocol, host_override, port, username, secret_id,
                auth_method, desktop_tls, desktop_resolution, desktop_ssh_connection_id,
                desktop_preferences, repair_issue
             ) VALUES (?1, ?2, '', ?3, NULL, ?4, ?5, ?6, 'password', ?7, ?8, ?9, ?10, ?11)",
            params![
                conn_id,
                host_id,
                row.protocol,
                row.port,
                row.username,
                secret_id,
                row.tls,
                row.resolution,
                ssh_conn_id,
                prefs_json,
                repair_issue
            ],
        )
        .map_err(|_| DB_ERROR)?;

        tx.execute(
            "INSERT INTO migration_id_map (source_type, source_id, host_id, connection_id)
             VALUES ('desktop_profile', ?1, ?2, ?3)",
            params![row.id, host_id, conn_id],
        )
        .map_err(|_| DB_ERROR)?;

        used_connection_ids.insert(conn_id);
    }

    // 3. Rebuild dependent tables so their foreign keys reference `connections(id)`.
    tx.execute_batch(
        "CREATE TABLE route_hops_v13 (
             owner_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
             position INTEGER NOT NULL,
             hop_kind TEXT NOT NULL CHECK (hop_kind IN ('ssh_host', 'proxy_system', 'proxy_profile')),
             ref_id TEXT,
             PRIMARY KEY (owner_id, position)
         );",
    )
    .map_err(|_| DB_ERROR)?;
    for (owner_id, position, hop_kind, ref_id) in valid_hops {
        tx.execute(
            "INSERT INTO route_hops_v13 (owner_id, position, hop_kind, ref_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![owner_id, position, hop_kind, ref_id],
        )
        .map_err(|_| DB_ERROR)?;
    }
    tx.execute_batch(
        "DROP TABLE IF EXISTS route_hops;
         ALTER TABLE route_hops_v13 RENAME TO route_hops;
         CREATE INDEX route_hops_ref ON route_hops(hop_kind, ref_id);",
    )
    .map_err(|_| DB_ERROR)?;

    let legacy_forwarding_count: i64 = if table_exists(tx, "forwarding_rules")? {
        tx.query_row(
            "SELECT count(*) FROM forwarding_rules WHERE host_id IN (SELECT id FROM connections WHERE protocol = 'ssh')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?
    } else {
        0
    };
    tx.execute_batch(
        "CREATE TABLE forwarding_rules_v13 (
             id TEXT PRIMARY KEY,
             host_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
             kind TEXT NOT NULL,
             protocol TEXT,
             bind_address TEXT NOT NULL,
             bind_port INTEGER NOT NULL,
             destination_address TEXT,
             destination_port INTEGER,
             auto_start INTEGER NOT NULL DEFAULT 0,
             allow_non_loopback INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(|_| DB_ERROR)?;
    if table_exists(tx, "forwarding_rules")? {
        tx.execute_batch(
            "INSERT INTO forwarding_rules_v13 (
                 id, host_id, kind, protocol, bind_address, bind_port,
                 destination_address, destination_port, auto_start, allow_non_loopback
             )
             SELECT id, host_id, kind, protocol, bind_address, bind_port,
                    destination_address, destination_port, auto_start, allow_non_loopback
             FROM forwarding_rules
             WHERE host_id IN (SELECT id FROM connections WHERE protocol = 'ssh');",
        )
        .map_err(|_| DB_ERROR)?;
    }
    tx.execute_batch(
        "DROP TABLE IF EXISTS forwarding_rules;
         ALTER TABLE forwarding_rules_v13 RENAME TO forwarding_rules;",
    )
    .map_err(|_| DB_ERROR)?;

    let legacy_bookmark_count: i64 = if table_exists(tx, "sftp_bookmarks")? {
        tx.query_row(
            "SELECT count(*) FROM sftp_bookmarks WHERE host_id IN (SELECT id FROM connections WHERE protocol = 'ssh')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?
    } else {
        0
    };
    tx.execute_batch(
        "CREATE TABLE sftp_bookmarks_v13 (
             host_id TEXT NOT NULL REFERENCES connections(id) ON DELETE CASCADE,
             path TEXT NOT NULL,
             PRIMARY KEY (host_id, path)
         );
         CREATE TABLE IF NOT EXISTS sftp_transfers (
             id TEXT PRIMARY KEY,
             job TEXT NOT NULL
         );",
    )
    .map_err(|_| DB_ERROR)?;
    if table_exists(tx, "sftp_bookmarks")? {
        tx.execute_batch(
            "INSERT INTO sftp_bookmarks_v13 (host_id, path)
             SELECT host_id, path FROM sftp_bookmarks
             WHERE host_id IN (SELECT id FROM connections WHERE protocol = 'ssh');",
        )
        .map_err(|_| DB_ERROR)?;
    }
    tx.execute_batch(
        "DROP TABLE IF EXISTS sftp_bookmarks;
         ALTER TABLE sftp_bookmarks_v13 RENAME TO sftp_bookmarks;",
    )
    .map_err(|_| DB_ERROR)?;

    tx.execute_batch(
        "CREATE TABLE connection_history_v13 (
             id INTEGER PRIMARY KEY,
             host_id TEXT REFERENCES connections(id) ON DELETE SET NULL,
             connected_at INTEGER NOT NULL DEFAULT (unixepoch())
         );",
    )
    .map_err(|_| DB_ERROR)?;
    if table_exists(tx, "connection_history")? {
        let has_id = column_exists(tx, "connection_history", "id")?;
        let has_connected_at = column_exists(tx, "connection_history", "connected_at")?;
        if has_id && has_connected_at {
            tx.execute_batch(
                "INSERT INTO connection_history_v13 (id, host_id, connected_at)
                 SELECT id, CASE WHEN host_id IN (SELECT id FROM connections WHERE protocol = 'ssh') THEN host_id ELSE NULL END, connected_at
                 FROM connection_history;",
            )
            .map_err(|_| DB_ERROR)?;
        } else {
            tx.execute_batch(
                "INSERT INTO connection_history_v13 (host_id)
                 SELECT CASE WHEN host_id IN (SELECT id FROM connections WHERE protocol = 'ssh') THEN host_id ELSE NULL END
                 FROM connection_history;",
            )
            .map_err(|_| DB_ERROR)?;
        }
    }
    tx.execute_batch(
        "DROP TABLE IF EXISTS connection_history;
         ALTER TABLE connection_history_v13 RENAME TO connection_history;",
    )
    .map_err(|_| DB_ERROR)?;

    // 4. Verify record counts before retiring legacy tables.
    let migrated_ssh: i64 = tx
        .query_row(
            "SELECT count(*) FROM connections WHERE protocol = 'ssh'",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    let migrated_desktop: i64 = tx
        .query_row(
            "SELECT count(*) FROM connections WHERE protocol IN ('rdp', 'vnc')",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    let migrated_hosts: i64 = tx
        .query_row("SELECT count(*) FROM host_records", [], |row| row.get(0))
        .map_err(|_| DB_ERROR)?;
    let migrated_map: i64 = tx
        .query_row("SELECT count(*) FROM migration_id_map", [], |row| {
            row.get(0)
        })
        .map_err(|_| DB_ERROR)?;
    let migrated_fw: i64 = tx
        .query_row("SELECT count(*) FROM forwarding_rules", [], |row| {
            row.get(0)
        })
        .map_err(|_| DB_ERROR)?;
    let migrated_bm: i64 = tx
        .query_row("SELECT count(*) FROM sftp_bookmarks", [], |row| row.get(0))
        .map_err(|_| DB_ERROR)?;
    let migrated_tags: i64 = tx
        .query_row("SELECT count(*) FROM host_record_tags", [], |row| {
            row.get(0)
        })
        .map_err(|_| DB_ERROR)?;

    let expected_ssh = legacy_ssh.len() as i64;
    let expected_desktop = legacy_desktops.len() as i64;
    if migrated_ssh != expected_ssh
        || migrated_desktop != expected_desktop
        || migrated_hosts != expected_ssh + expected_desktop
        || migrated_map != expected_ssh + expected_desktop
        || migrated_fw != legacy_forwarding_count
        || migrated_bm != legacy_bookmark_count
        || migrated_tags != legacy_tag_count
    {
        return Err(DB_ERROR);
    }

    // 5. Retire legacy tables and run full SQLite foreign-key integrity check.
    tx.execute_batch(
        "DROP TABLE IF EXISTS host_tags;
         DROP TABLE IF EXISTS desktop_profiles;
         DROP TABLE IF EXISTS hosts;",
    )
    .map_err(|_| DB_ERROR)?;

    let has_fk_error: bool = tx
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM pragma_foreign_key_check)",
            [],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    if has_fk_error {
        return Err(DB_ERROR);
    }
    Ok(())
}

fn read_json_vec(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<Vec<String>> {
    serde_json::from_str(row.get_ref(column)?.as_str()?).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn read_auth_method(raw: &str) -> rusqlite::Result<AuthMethod> {
    match raw {
        "password" => Ok(AuthMethod::Password),
        "savedKey" => Ok(AuthMethod::SavedKey),
        "keyFile" => Ok(AuthMethod::KeyFile),
        "agent" => Ok(AuthMethod::Agent),
        "keyboardInteractive" => Ok(AuthMethod::KeyboardInteractive),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

fn effective_address(host_address: &str, host_override: Option<&str>) -> String {
    host_override
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| host_address.trim())
        .to_owned()
}

fn read_connection_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConnectionRecord> {
    let host_address: String = row.get(22)?;
    let host_override: Option<String> = row.get(4)?;
    let effective_host = effective_address(&host_address, host_override.as_deref());
    let prefs_raw: String = row.get(18)?;
    let desktop_preferences = serde_json::from_str::<DesktopPreferences>(&prefs_raw)
        .map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(ConnectionRecord {
        id: row.get(0)?,
        host_id: row.get(1)?,
        label: row.get(2)?,
        protocol: ConnectionProtocol::parse(row.get_ref(3)?.as_str()?)?,
        host_override,
        effective_host,
        port: row.get(5)?,
        username: row.get(6)?,
        secret_id: row.get(7)?,
        auth_method: read_auth_method(row.get_ref(8)?.as_str()?)?,
        identity_file: row.get(9)?,
        agent_socket: row.get(10)?,
        agent_identity: row.get(11)?,
        keepalive_seconds: row.get(12)?,
        ssh_options: read_json_vec(row, 13)?,
        ai_prompt: row.get(14)?,
        ai_permissions: row.get(15)?,
        desktop_tls: row.get(16)?,
        desktop_resolution: row.get(17)?,
        desktop_preferences,
        desktop_ssh_connection_id: row.get(19)?,
        repair_issue: row.get(20)?,
        revision: row.get(21)?,
        updated_at: row.get(23)?,
        route_hops: Vec::new(),
        use_system_proxy: false,
    })
}

const CONNECTION_SELECT: &str = "
SELECT c.id, c.host_id, c.label, c.protocol, c.host_override, c.port, c.username, c.secret_id,
       c.auth_method, c.identity_file, c.agent_socket, c.agent_identity, c.keepalive_seconds,
       c.ssh_options, c.ai_prompt, c.ai_permissions, c.desktop_tls, c.desktop_resolution,
       c.desktop_preferences, c.desktop_ssh_connection_id, c.repair_issue, c.revision,
       h.address, c.updated_at
FROM connections c
JOIN host_records h ON h.id = c.host_id";

fn hydrate_connection_route(db: &Connection, conn: &mut ConnectionRecord) -> Result<()> {
    if conn.protocol != ConnectionProtocol::Ssh {
        return Ok(());
    }
    let mut stmt = db
        .prepare("SELECT hop_kind, ref_id FROM route_hops WHERE owner_id = ?1 ORDER BY position")
        .map_err(|_| DB_ERROR)?;
    let mut rows = stmt.query([&conn.id]).map_err(|_| DB_ERROR)?;
    while let Some(row) = rows.next().map_err(|_| DB_ERROR)? {
        match row
            .get_ref(0)
            .and_then(|value| Ok(value.as_str()?))
            .map_err(|_| DB_ERROR)?
        {
            "ssh_host" => conn.route_hops.push(row.get(1).map_err(|_| DB_ERROR)?),
            "proxy_system" => conn.use_system_proxy = true,
            _ => return Err("SSH_ROUTE_UNSUPPORTED"),
        }
    }
    Ok(())
}

pub(super) fn validate_jump_path(db: &Connection, id: &str) -> Result<()> {
    // UNION bounds traversal even when an older database contains a cycle.
    let cycle: bool = db
        .query_row(
            "WITH RECURSIVE hops(id) AS (
                SELECT ref_id FROM route_hops WHERE owner_id = ?1 AND hop_kind = 'ssh_host'
                UNION
                SELECT r.ref_id FROM route_hops r JOIN hops h ON r.owner_id = h.id
                WHERE r.hop_kind = 'ssh_host'
             ) SELECT EXISTS(SELECT 1 FROM hops WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )
        .map_err(|_| DB_ERROR)?;
    if cycle {
        return Err("SSH_JUMP_CYCLE");
    }
    Ok(())
}

pub(crate) fn valid_metadata(value: &str, limit: usize) -> bool {
    value.len() <= limit && !value.chars().any(char::is_control)
}

fn validate_desktop_connection(
    db: &Connection,
    conn: &ConnectionRecord,
    effective_host: &str,
    batch_ssh_ids: &HashSet<String>,
) -> Result<()> {
    if conn.id.is_empty()
        || conn.id.len() > 64
        || effective_host.trim().is_empty()
        || effective_host.len() > 255
        || effective_host.contains(['/', '\\'])
        || effective_host.chars().any(char::is_whitespace)
        || effective_host.chars().any(char::is_control)
        || conn.port == 0
        || conn.username.len() > 256
        || conn.username.chars().any(char::is_control)
        || conn.label.len() > 128
        || conn.label.chars().any(char::is_control)
        || (conn.desktop_preferences.rsa != DesktopRsaMode::Off
            && (conn.protocol != ConnectionProtocol::Vnc || conn.desktop_tls))
        || (conn.desktop_preferences.rsa == DesktopRsaMode::LoginOnly
            && conn.desktop_ssh_connection_id.is_none())
        || (conn.protocol == ConnectionProtocol::Rdp
            && (!conn.desktop_tls || (conn.secret_id.is_none() && conn.username.trim().is_empty())))
        || !matches!(
            conn.desktop_resolution.as_str(),
            "1280x720" | "1600x900" | "1920x1080" | "2560x1440"
        )
    {
        return Err("DESKTOP_INVALID");
    }
    if let Some(ssh_id) = conn.desktop_ssh_connection_id.as_deref() {
        if effective_host != "127.0.0.1" {
            return Err("DESKTOP_INVALID");
        }
        if !batch_ssh_ids.contains(ssh_id) {
            let exists: bool = db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM connections WHERE id = ?1 AND protocol = 'ssh')",
                    [ssh_id],
                    |row| row.get(0),
                )
                .map_err(|_| DB_ERROR)?;
            if !exists {
                return Err("SSH_HOST_NOT_FOUND");
            }
        }
    }
    if let Some(keychain_id) = conn.secret_id.as_deref() {
        super::password_account(db, keychain_id, "")?;
    }
    Ok(())
}

fn connection_to_legacy_host(host: &HostRecord, conn: &ConnectionRecord) -> Host {
    Host {
        id: conn.id.clone(),
        name: if conn.label.trim().is_empty() {
            host.name.clone()
        } else {
            format!("{} ({})", host.name, conn.label.trim())
        },
        target: HostTarget {
            host: conn.effective_host.clone(),
            port: conn.port,
            username: conn.username.clone(),
            secret_id: conn.secret_id.clone(),
            auth_method: conn.auth_method,
            identity_file: conn.identity_file.clone(),
            agent_socket: conn.agent_socket.clone(),
            agent_identity: conn.agent_identity.clone(),
            route_hops: conn.route_hops.clone(),
            use_system_proxy: conn.use_system_proxy,
            keepalive_seconds: conn.keepalive_seconds,
        },
        details: HostDetails {
            group: host.group.clone(),
            tags: host.tags.clone(),
            color: host.color.clone(),
            icon: host.icon.clone(),
            ssh_options: conn.ssh_options.clone(),
            ai_prompt: conn.ai_prompt.clone(),
            ai_permissions: conn.ai_permissions.clone(),
            host_id: Some(host.id.clone()),
            host_name: Some(host.name.clone()),
            label: (!conn.label.trim().is_empty()).then(|| conn.label.clone()),
            environment: host.environment.clone(),
            operating_system: host.operating_system.clone(),
            repair_issue: conn.repair_issue.clone(),
        },
    }
}

fn remaining_refs(
    db: &Connection,
    id: &str,
    next: &HostRecord,
) -> Result<(Vec<DependencyRef>, Vec<DependencyRef>, usize)> {
    let (mut jumps, mut desktops, count) = dependency_refs_for_connection(db, id, Some(&next.id))?;
    for c in &next.connections {
        let refs = if c.route_hops.iter().any(|hop| hop == id) {
            &mut jumps
        } else if c.desktop_ssh_connection_id.as_deref() == Some(id) {
            &mut desktops
        } else {
            continue;
        };
        refs.push(DependencyRef {
            connection_id: c.id.clone(),
            host_id: next.id.clone(),
            host_name: next.name.clone(),
            label: c.label.clone(),
            protocol: c.protocol,
        });
    }
    Ok((jumps, desktops, count))
}

fn dependency_refs_for_connection(
    db: &Connection,
    conn_id: &str,
    ignore_host_id: Option<&str>,
) -> Result<(Vec<DependencyRef>, Vec<DependencyRef>, usize)> {
    let mut jump_stmt = db
        .prepare(
            "SELECT DISTINCT c.id, c.host_id, h.name, c.label, c.protocol
             FROM route_hops r
             JOIN connections c ON c.id = r.owner_id
             JOIN host_records h ON h.id = c.host_id
             WHERE r.hop_kind = 'ssh_host' AND r.ref_id = ?1",
        )
        .map_err(|_| DB_ERROR)?;
    let jumps: Vec<DependencyRef> = jump_stmt
        .query_map([conn_id], |row| {
            Ok(DependencyRef {
                connection_id: row.get(0)?,
                host_id: row.get(1)?,
                host_name: row.get(2)?,
                label: row.get(3)?,
                protocol: ConnectionProtocol::parse(row.get_ref(4)?.as_str()?)?,
            })
        })
        .map_err(|_| DB_ERROR)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| DB_ERROR)?
        .into_iter()
        .filter(|dep| ignore_host_id != Some(dep.host_id.as_str()))
        .collect();

    let mut desktop_stmt = db
        .prepare(
            "SELECT c.id, c.host_id, h.name, c.label, c.protocol
             FROM connections c
             JOIN host_records h ON h.id = c.host_id
             WHERE c.desktop_ssh_connection_id = ?1",
        )
        .map_err(|_| DB_ERROR)?;
    let desktops: Vec<DependencyRef> = desktop_stmt
        .query_map([conn_id], |row| {
            Ok(DependencyRef {
                connection_id: row.get(0)?,
                host_id: row.get(1)?,
                host_name: row.get(2)?,
                label: row.get(3)?,
                protocol: ConnectionProtocol::parse(row.get_ref(4)?.as_str()?)?,
            })
        })
        .map_err(|_| DB_ERROR)?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|_| DB_ERROR)?
        .into_iter()
        .filter(|dep| ignore_host_id != Some(dep.host_id.as_str()))
        .collect();

    let forwarding_count: usize = db
        .query_row(
            "SELECT count(*) FROM forwarding_rules WHERE host_id = ?1",
            [conn_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| DB_ERROR)? as usize;

    Ok((jumps, desktops, forwarding_count))
}

impl Storage {
    pub(crate) fn host_records(&self) -> Result<Vec<HostRecord>> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT h.id, h.name, h.address, h.environment,
                        (SELECT name FROM host_groups WHERE id = h.group_id),
                        (SELECT json_group_array(tags.name ORDER BY tags.name)
                           FROM host_record_tags ht JOIN tags ON tags.id = ht.tag_id
                          WHERE ht.host_id = h.id),
                        h.color, h.icon, h.favorite, h.managed_device_id, h.revision, h.updated_at,
                        h.operating_system
                 FROM host_records h
                 ORDER BY h.name COLLATE NOCASE, h.id",
            )
            .map_err(|_| DB_ERROR)?;
        let mut hosts: Vec<HostRecord> = stmt
            .query_map([], |row| {
                Ok(HostRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    address: row.get(2)?,
                    environment: row.get(3)?,
                    operating_system: row.get(12)?,
                    group: row.get(4)?,
                    tags: read_json_vec(row, 5)?,
                    color: row.get(6)?,
                    icon: row.get(7)?,
                    favorite: row.get(8)?,
                    managed_device_id: row.get(9)?,
                    revision: row.get(10)?,
                    updated_at: row.get(11)?,
                    connections: Vec::new(),
                })
            })
            .map_err(|_| DB_ERROR)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?;

        let mut conn_stmt = self
            .db
            .prepare(&format!(
                "{CONNECTION_SELECT} ORDER BY c.protocol, c.label COLLATE NOCASE, c.id"
            ))
            .map_err(|_| DB_ERROR)?;
        let mut all_conns: Vec<ConnectionRecord> = conn_stmt
            .query_map([], read_connection_row)
            .map_err(|_| DB_ERROR)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?;
        for conn in &mut all_conns {
            hydrate_connection_route(&self.db, conn)?;
        }
        let mut by_host: HashMap<String, Vec<ConnectionRecord>> = HashMap::new();
        for conn in all_conns {
            by_host.entry(conn.host_id.clone()).or_default().push(conn);
        }
        for host in &mut hosts {
            if let Some(conns) = by_host.remove(&host.id) {
                host.connections = conns;
            }
        }
        Ok(hosts)
    }

    pub(crate) fn host_record(&self, id: &str) -> Result<HostRecord> {
        let mut host = self
            .db
            .query_row(
                "SELECT h.id, h.name, h.address, h.environment,
                        (SELECT name FROM host_groups WHERE id = h.group_id),
                        (SELECT json_group_array(tags.name ORDER BY tags.name)
                           FROM host_record_tags ht JOIN tags ON tags.id = ht.tag_id
                          WHERE ht.host_id = h.id),
                        h.color, h.icon, h.favorite, h.managed_device_id, h.revision, h.updated_at,
                        h.operating_system
                 FROM host_records h WHERE h.id = ?1",
                [id],
                |row| {
                    Ok(HostRecord {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        address: row.get(2)?,
                        environment: row.get(3)?,
                        operating_system: row.get(12)?,
                        group: row.get(4)?,
                        tags: read_json_vec(row, 5)?,
                        color: row.get(6)?,
                        icon: row.get(7)?,
                        favorite: row.get(8)?,
                        managed_device_id: row.get(9)?,
                        revision: row.get(10)?,
                        updated_at: row.get(11)?,
                        connections: Vec::new(),
                    })
                },
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or("SSH_HOST_NOT_FOUND")?;

        let mut stmt = self
            .db
            .prepare(&format!(
                "{CONNECTION_SELECT} WHERE c.host_id = ?1 ORDER BY c.protocol, c.label COLLATE NOCASE, c.id"
            ))
            .map_err(|_| DB_ERROR)?;
        let mut conns: Vec<ConnectionRecord> = stmt
            .query_map([&host.id], read_connection_row)
            .map_err(|_| DB_ERROR)?
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)?;
        for conn in &mut conns {
            hydrate_connection_route(&self.db, conn)?;
        }
        host.connections = conns;
        Ok(host)
    }

    pub(crate) fn connection_record(&self, id: &str) -> Result<ConnectionRecord> {
        let mut conn = self
            .db
            .query_row(
                &format!("{CONNECTION_SELECT} WHERE c.id = ?1"),
                [id],
                read_connection_row,
            )
            .optional()
            .map_err(|_| DB_ERROR)?
            .ok_or("SSH_HOST_NOT_FOUND")?;
        hydrate_connection_route(&self.db, &mut conn)?;
        Ok(conn)
    }

    pub(crate) fn ssh_hosts_view(&self) -> Result<Vec<Host>> {
        let hosts = self.host_records()?;
        let mut result = Vec::new();
        for host in &hosts {
            for conn in &host.connections {
                if conn.protocol == ConnectionProtocol::Ssh {
                    result.push(connection_to_legacy_host(host, conn));
                }
            }
        }
        Ok(result)
    }

    pub(crate) fn ssh_host_view(&self, connection_id: &str) -> Result<Host> {
        let conn = self.connection_record(connection_id)?;
        if conn.protocol != ConnectionProtocol::Ssh {
            return Err("SSH_HOST_NOT_FOUND");
        }
        let host = self.host_record(&conn.host_id)?;
        Ok(connection_to_legacy_host(&host, &conn))
    }

    pub(crate) fn migration_mappings(&self) -> Result<Vec<MigrationIdMapping>> {
        let mut stmt = self
            .db
            .prepare(
                "SELECT source_type, source_id, host_id, connection_id
                 FROM migration_id_map ORDER BY source_type, source_id",
            )
            .map_err(|_| DB_ERROR)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(MigrationIdMapping {
                    source_type: row.get(0)?,
                    source_id: row.get(1)?,
                    host_id: row.get(2)?,
                    connection_id: row.get(3)?,
                })
            })
            .map_err(|_| DB_ERROR)?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|_| DB_ERROR)
    }

    pub(crate) fn preview_host_impact(&self, next: &HostRecord) -> Result<HostImpactPreview> {
        let existing = match self.host_record(&next.id) {
            Ok(host) => Some(host),
            Err("SSH_HOST_NOT_FOUND") => None,
            Err(err) => return Err(err),
        };
        let next_ids: HashSet<&str> = next.connections.iter().map(|c| c.id.as_str()).collect();
        let address_changed = existing
            .as_ref()
            .is_some_and(|old| old.address.trim() != next.address.trim());

        let mut affected = Vec::new();
        let mut removed = Vec::new();
        if let Some(old) = &existing {
            for conn in &old.connections {
                if !next_ids.contains(conn.id.as_str()) {
                    let (remaining_jumps, remaining_desktops, fw_count) =
                        remaining_refs(&self.db, &conn.id, next)?;
                    let blocked = !remaining_jumps.is_empty() || !remaining_desktops.is_empty();
                    removed.push(ConnectionDependencies {
                        connection_id: conn.id.clone(),
                        label: conn.label.clone(),
                        protocol: conn.protocol,
                        dependent_jumps: remaining_jumps,
                        dependent_desktops: remaining_desktops,
                        forwarding_rule_count: fw_count,
                        blocked,
                    });
                } else if address_changed {
                    let next_conn = next.connections.iter().find(|c| c.id == conn.id);
                    let inherits = next_conn.is_none_or(|c| {
                        c.host_override
                            .as_deref()
                            .map(str::trim)
                            .is_none_or(str::is_empty)
                    });
                    if inherits {
                        affected.push(AffectedConnection {
                            connection_id: conn.id.clone(),
                            label: conn.label.clone(),
                            protocol: conn.protocol,
                            account: match &conn.secret_id {
                                Some(key)
                                    if (conn.protocol != ConnectionProtocol::Ssh
                                        || conn.auth_method == AuthMethod::Password)
                                        && conn.repair_issue.is_none() =>
                                {
                                    super::password_account(&self.db, key, "")?
                                }
                                _ => conn.username.clone(),
                            },
                            inherits_host_address: true,
                            previous_host: conn.effective_host.clone(),
                            next_host: next.address.trim().to_owned(),
                            port: next_conn.map_or(conn.port, |c| c.port),
                        });
                    }
                }
            }
        }

        Ok(HostImpactPreview {
            address_changed,
            affected_connections: affected,
            removed_connections: removed,
        })
    }

    pub(crate) fn preview_remove_host(&self, id: &str) -> Result<Vec<ConnectionDependencies>> {
        let host = self.host_record(id)?;
        let mut deps = Vec::new();
        for conn in &host.connections {
            let (jumps, desktops, fw_count) =
                dependency_refs_for_connection(&self.db, &conn.id, Some(id))?;
            let blocked = !jumps.is_empty() || !desktops.is_empty();
            deps.push(ConnectionDependencies {
                connection_id: conn.id.clone(),
                label: conn.label.clone(),
                protocol: conn.protocol,
                dependent_jumps: jumps,
                dependent_desktops: desktops,
                forwarding_rule_count: fw_count,
                blocked,
            });
        }
        Ok(deps)
    }

    pub(crate) fn preview_move_connection(
        &self,
        connection_id: &str,
        target_host_id: &str,
    ) -> Result<MoveConnectionPreview> {
        let conn = self.connection_record(connection_id)?;
        if conn.host_id == target_host_id {
            return Err("CONNECTION_SAME_HOST");
        }
        let from_host = self.host_record(&conn.host_id)?;
        let to_host = self.host_record(target_host_id)?;
        let inherits = conn
            .host_override
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty);
        let effective_after = if inherits {
            to_host.address.trim().to_owned()
        } else {
            conn.effective_host.clone()
        };
        let (jumps, desktops, fw_count) = dependency_refs_for_connection(&self.db, &conn.id, None)?;
        Ok(MoveConnectionPreview {
            connection_id: conn.id,
            from_host_id: from_host.id,
            from_host_name: from_host.name,
            to_host_id: to_host.id,
            to_host_name: to_host.name,
            preserves_id: true,
            inherits_host_address: inherits,
            trust_scope_changes: effective_after != conn.effective_host,
            effective_host_before: conn.effective_host,
            effective_host_after_inherit: effective_after,
            dependent_jumps: jumps,
            dependent_desktops: desktops,
            forwarding_rule_count: fw_count,
        })
    }

    pub(crate) fn move_connection_to_host(
        &mut self,
        connection_id: &str,
        target_host_id: &str,
        keep_effective_address: bool,
    ) -> Result<HostRecord> {
        let conn = self.connection_record(connection_id)?;
        if conn.host_id == target_host_id {
            return Err("CONNECTION_SAME_HOST");
        }
        let target_host = self.host_record(target_host_id)?;
        let inherits = conn
            .host_override
            .as_deref()
            .map(str::trim)
            .is_none_or(str::is_empty);
        let next_override = if !inherits {
            conn.host_override.clone()
        } else if keep_effective_address && conn.effective_host != target_host.address.trim() {
            Some(conn.effective_host.clone())
        } else {
            None
        };
        let next_effective = effective_address(&target_host.address, next_override.as_deref());
        if conn.protocol == ConnectionProtocol::Ssh {
            if next_effective.is_empty()
                || !valid_metadata(&next_effective, 255)
                || next_effective.chars().any(char::is_whitespace)
            {
                return Err("SSH_HOST_INVALID");
            }
        } else {
            validate_desktop_connection(&self.db, &conn, &next_effective, &HashSet::new())?;
        }
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        tx.execute(
            "UPDATE connections
             SET host_id = ?1, host_override = ?2, revision = revision + 1, updated_at = unixepoch()
             WHERE id = ?3",
            params![target_host_id, next_override, connection_id],
        )
        .map_err(|_| DB_ERROR)?;
        // An addressless host is valid only while every connection overrides it.
        // Preserve the last effective address and all source metadata atomically.
        tx.execute(
            "UPDATE host_records SET address = ?2
             WHERE id = ?1 AND trim(address) = ''
             AND NOT EXISTS (SELECT 1 FROM connections WHERE host_id = ?1)",
            params![conn.host_id, conn.effective_host],
        )
        .map_err(|_| DB_ERROR)?;
        tx.execute(
            "UPDATE host_records SET revision = revision + 1, updated_at = unixepoch()
             WHERE id IN (?1, ?2)",
            params![conn.host_id, target_host_id],
        )
        .map_err(|_| DB_ERROR)?;
        tx.commit().map_err(|_| DB_ERROR)?;
        self.host_record(target_host_id)
    }

    pub(crate) fn set_host_favorite(&mut self, id: &str, favorite: bool) -> Result<()> {
        let updated = self
            .db
            .execute(
                "UPDATE host_records SET favorite = ?1, revision = revision + 1, updated_at = unixepoch()
                 WHERE id = ?2",
                params![favorite, id],
            )
            .map_err(|_| DB_ERROR)?;
        if updated == 0 {
            return Err("SSH_HOST_NOT_FOUND");
        }
        Ok(())
    }

    fn save_host_record(
        &mut self,
        host: HostRecord,
        confirmed_repairs: &[String],
    ) -> Result<HostRecord> {
        let id = host.id.clone();
        self.persist_host_records(vec![host], confirmed_repairs)?;
        self.host_record(&id)
    }

    fn persist_host_records(
        &self,
        hosts: Vec<HostRecord>,
        confirmed_repairs: &[String],
    ) -> Result<()> {
        let ssh_ids = hosts
            .iter()
            .flat_map(|host| &host.connections)
            .filter(|conn| conn.protocol == ConnectionProtocol::Ssh)
            .map(|conn| conn.id.clone())
            .collect::<HashSet<_>>();
        // Validation reads through this same connection and sees all writes in the batch.
        let tx = self.db.unchecked_transaction().map_err(|_| DB_ERROR)?;
        if !hosts.is_empty() {
            // A desktop may precede its SSH tunnel in an archive. Enforce the FK at commit.
            tx.pragma_update(None, "defer_foreign_keys", true)
                .map_err(|_| DB_ERROR)?;
        }
        for host in hosts {
            self.persist_host(&tx, host, &ssh_ids, confirmed_repairs)?;
        }
        for id in ssh_ids {
            validate_jump_path(&tx, &id)?;
        }
        tx.commit().map_err(|_| DB_ERROR)
    }

    fn persist_host(
        &self,
        tx: &Transaction<'_>,
        mut host: HostRecord,
        batch_ssh_ids: &HashSet<String>,
        confirmed_repairs: &[String],
    ) -> Result<()> {
        if host.id.trim().is_empty()
            || host.name.trim().is_empty()
            || !valid_metadata(&host.name, 256)
            || !valid_metadata(&host.address, 255)
            || host
                .environment
                .as_deref()
                .is_some_and(|v| !valid_metadata(v, 128))
            || host
                .operating_system
                .as_deref()
                .is_some_and(|v| !valid_metadata(v, 128))
            || host.address.chars().any(char::is_whitespace)
        {
            return Err("SSH_HOST_INVALID");
        }
        let host_address = host.address.trim().to_owned();
        let has_empty_address_without_override = host_address.is_empty()
            && (host.connections.is_empty()
                || host.connections.iter().any(|c| {
                    c.host_override
                        .as_deref()
                        .map(str::trim)
                        .is_none_or(str::is_empty)
                }));
        if has_empty_address_without_override {
            return Err("SSH_HOST_INVALID");
        }

        let mut seen_ids = HashSet::new();
        for conn in &mut host.connections {
            if conn.id.trim().is_empty()
                || !seen_ids.insert(conn.id.clone())
                || !valid_metadata(&conn.label, 128)
                || !valid_metadata(&conn.username, 256)
                || conn
                    .host_override
                    .as_deref()
                    .is_some_and(|v| !valid_metadata(v, 255) || v.chars().any(char::is_whitespace))
                || (conn.protocol == ConnectionProtocol::Ssh
                    && conn.desktop_ssh_connection_id.is_some())
            {
                return Err("SSH_HOST_INVALID");
            }
            conn.host_id = host.id.clone();
            // Only a deliberate acknowledgement of the persisted issue may remove the block.
            let existing: Option<(String, Option<String>, i64,String)> = tx
                .query_row(
                    "SELECT host_id, repair_issue, revision, protocol FROM connections WHERE id = ?1",
                    [&conn.id],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?,row.get(3)?)),
                )
                .optional()
                .map_err(|_| DB_ERROR)?;
            if let Some((owner, issue, revision, protocol)) = existing {
                if owner != host.id || protocol != conn.protocol.as_str() {
                    return Err("SSH_HOST_INVALID");
                }
                if issue
                    .as_deref()
                    .is_some_and(|i| i.contains("credential_account"))
                    && !confirmed_repairs.contains(&conn.id)
                {
                    return Err("CONNECTION_NEEDS_REPAIR");
                }
                if confirmed_repairs.contains(&conn.id) {
                    if issue.is_none() || issue != conn.repair_issue || revision != conn.revision {
                        return Err("CONNECTION_NEEDS_REPAIR");
                    }
                    conn.repair_issue = None;
                } else {
                    conn.repair_issue = issue;
                }
            }
        }

        for conn in &mut host.connections {
            let eff = effective_address(&host_address, conn.host_override.as_deref());
            conn.effective_host = eff.clone();
            match conn.protocol {
                ConnectionProtocol::Ssh => {
                    let target = HostTarget {
                        host: eff.clone(),
                        port: conn.port,
                        username: conn.username.clone(),
                        secret_id: conn.secret_id.clone(),
                        auth_method: conn.auth_method,
                        identity_file: conn.identity_file.clone(),
                        agent_socket: conn.agent_socket.clone(),
                        agent_identity: conn.agent_identity.clone(),
                        route_hops: conn.route_hops.clone(),
                        use_system_proxy: conn.use_system_proxy,
                        keepalive_seconds: conn.keepalive_seconds,
                    }
                    .normalized();
                    if target.host.trim().is_empty()
                        || target.port == 0
                        || target.keepalive_seconds.is_some_and(|seconds| seconds < 5)
                    {
                        return Err("SSH_HOST_INVALID");
                    }
                    if target.secret_id.is_some() {
                        self.ssh_credentials(&target)?;
                    }
                    // Validate jump hops (may reference existing SSH connections or sibling SSH connections in this host).
                    let mut hop_seen = HashSet::new();
                    for hop in &target.route_hops {
                        if hop == &conn.id || !hop_seen.insert(hop) {
                            return Err("SSH_JUMP_CYCLE");
                        }
                        if !batch_ssh_ids.contains(hop) {
                            self.ssh_host_view(hop)?;
                        }
                    }
                    if conn
                        .ai_prompt
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|s| s.chars().count() > 4_000)
                    {
                        return Err("SSH_HOST_INVALID");
                    }
                    if let Some(raw_perm) = conn
                        .ai_permissions
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        serde_json::from_str::<crate::terminal_context::AiPermissionPolicy>(
                            raw_perm,
                        )
                        .map_err(|_| "SSH_HOST_INVALID")?;
                    }
                    if target.auth_method == AuthMethod::Password && target.secret_id.is_some() {
                        conn.username.clear();
                    }
                    conn.secret_id = target.secret_id;
                    conn.identity_file = target.identity_file;
                    conn.agent_socket = target.agent_socket;
                    conn.agent_identity = target.agent_identity;
                }
                ConnectionProtocol::Rdp | ConnectionProtocol::Vnc => {
                    validate_desktop_connection(tx, conn, &eff, batch_ssh_ids)?;
                    if let Some(id) = &conn.secret_id {
                        if !conn.username.is_empty() {
                            super::password_account(tx, id, &conn.username)?;
                        }
                        conn.username.clear();
                    }
                }
            }
        }

        // Check if any removed connections are still referenced as jump hops or desktop tunnels.
        let existing_conns: Vec<(String, i64)> = {
            let mut stmt = self
                .db
                .prepare("SELECT id, revision FROM connections WHERE host_id = ?1")
                .map_err(|_| DB_ERROR)?;
            let mapped = stmt
                .query_map([&host.id], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(|_| DB_ERROR)?;
            mapped
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|_| DB_ERROR)?
        };
        let removed_conns: Vec<(String, i64)> = existing_conns
            .into_iter()
            .filter(|(id, _)| !seen_ids.contains(id))
            .collect();
        for (removed_id, _) in &removed_conns {
            let (jumps, desktops, _) = remaining_refs(tx, removed_id, &host)?;
            if !jumps.is_empty() {
                return Err("SSH_JUMP_IN_USE");
            }
            if !desktops.is_empty() {
                return Err("DESKTOP_HOST_IN_USE");
            }
        }

        let group = host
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
        let environment = host
            .environment
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        tx.execute(
            "INSERT INTO host_records (
                id, name, address, environment, group_id, color, icon, favorite, managed_device_id, operating_system
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT (id) DO UPDATE SET
                name = excluded.name,
                address = excluded.address,
                environment = excluded.environment,
                operating_system = CASE
                    WHEN host_records.address = excluded.address AND host_records.revision > ?11
                    THEN COALESCE(host_records.operating_system, excluded.operating_system)
                    ELSE excluded.operating_system END,
                group_id = excluded.group_id,
                color = excluded.color,
                icon = excluded.icon,
                favorite = excluded.favorite,
                managed_device_id = COALESCE(excluded.managed_device_id, host_records.managed_device_id),
                revision = host_records.revision + 1,
                updated_at = unixepoch()",
            params![
                host.id,
                host.name.trim(),
                host_address,
                environment,
                group,
                host.color,
                host.icon,
                host.favorite,
                host.managed_device_id,
                host.operating_system.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                host.revision,
            ],
        )
        .map_err(|_| DB_ERROR)?;

        tx.execute(
            "DELETE FROM host_record_tags WHERE host_id = ?1",
            [&host.id],
        )
        .map_err(|_| DB_ERROR)?;
        for name in host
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
                params![host.id, name],
            )
            .map_err(|_| DB_ERROR)?;
        }

        // Write SSH connections first so same-host desktop connections referencing them satisfy FK.
        let mut ordered_conns: Vec<&ConnectionRecord> = host
            .connections
            .iter()
            .filter(|c| c.protocol == ConnectionProtocol::Ssh)
            .collect();
        ordered_conns.extend(
            host.connections
                .iter()
                .filter(|c| c.protocol != ConnectionProtocol::Ssh),
        );

        for conn in &ordered_conns {
            let ssh_options = serde_json::to_string(&conn.ssh_options).map_err(|_| DB_ERROR)?;
            let desktop_prefs =
                serde_json::to_string(&conn.desktop_preferences).map_err(|_| DB_ERROR)?;
            let host_override = conn
                .host_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let ai_prompt = conn
                .ai_prompt
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let ai_permissions = conn
                .ai_permissions
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty());

            tx.execute(
                "INSERT INTO connections (
                    id, host_id, label, protocol, host_override, port, username, secret_id,
                    auth_method, identity_file, agent_socket, agent_identity, keepalive_seconds,
                    ssh_options, ai_prompt, ai_permissions, desktop_tls, desktop_resolution,
                    desktop_ssh_connection_id, desktop_preferences, repair_issue
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)
                 ON CONFLICT (id) DO UPDATE SET
                    host_id = excluded.host_id,
                    label = excluded.label,
                    protocol = excluded.protocol,
                    host_override = excluded.host_override,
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
                    desktop_tls = excluded.desktop_tls,
                    desktop_resolution = excluded.desktop_resolution,
                    desktop_ssh_connection_id = excluded.desktop_ssh_connection_id,
                    desktop_preferences = excluded.desktop_preferences,
                    repair_issue = excluded.repair_issue,
                    revision = connections.revision + 1,
                    updated_at = unixepoch()",
                params![
                    conn.id,
                    host.id,
                    conn.label.trim(),
                    conn.protocol.as_str(),
                    host_override,
                    conn.port,
                    conn.username,
                    conn.secret_id,
                    conn.auth_method.name(),
                    conn.identity_file,
                    conn.agent_socket,
                    conn.agent_identity,
                    conn.keepalive_seconds,
                    ssh_options,
                    ai_prompt,
                    ai_permissions,
                    conn.desktop_tls,
                    conn.desktop_resolution,
                    conn.desktop_ssh_connection_id,
                    desktop_prefs,
                    conn.repair_issue,
                ],
            )
            .map_err(|_| DB_ERROR)?;

            tx.execute("DELETE FROM route_hops WHERE owner_id = ?1", [&conn.id])
                .map_err(|_| DB_ERROR)?;
            if conn.protocol == ConnectionProtocol::Ssh {
                if conn.use_system_proxy {
                    tx.execute(
                        "INSERT INTO route_hops VALUES (?1, 0, 'proxy_system', NULL)",
                        [&conn.id],
                    )
                    .map_err(|_| DB_ERROR)?;
                }
                for (index, hop) in conn.route_hops.iter().enumerate() {
                    tx.execute(
                        "INSERT INTO route_hops VALUES (?1, ?2, 'ssh_host', ?3)",
                        params![
                            conn.id,
                            index as i64 + i64::from(conn.use_system_proxy),
                            hop
                        ],
                    )
                    .map_err(|_| DB_ERROR)?;
                }
            }
        }

        // Remove deleted connections (desktops before SSH so intra-host desktop tunnels can be removed together).
        for (removed_id, rev) in &removed_conns {
            tx.execute(
                "DELETE FROM connections WHERE id = ?1 AND protocol != 'ssh'",
                [removed_id],
            )
            .map_err(|_| DB_ERROR)?;
            tx.execute(
                "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
                 VALUES ('connection', ?1, ?2, unixepoch())
                 ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                    revision = excluded.revision, deleted_at = excluded.deleted_at",
                params![removed_id, rev + 1],
            )
            .map_err(|_| DB_ERROR)?;
        }
        for (removed_id, _) in &removed_conns {
            tx.execute(
                "DELETE FROM connections WHERE id = ?1 AND protocol = 'ssh'",
                [removed_id],
            )
            .map_err(|_| DB_ERROR)?;
        }

        Ok(())
    }

    pub(crate) fn remove_host_record(&mut self, id: &str) -> Result<()> {
        let host = self.host_record(id)?;
        let deps = self.preview_remove_host(id)?;
        for dep in &deps {
            if !dep.dependent_jumps.is_empty() {
                return Err("SSH_JUMP_IN_USE");
            }
            if !dep.dependent_desktops.is_empty() {
                return Err("DESKTOP_HOST_IN_USE");
            }
        }
        let tx = self.db.transaction().map_err(|_| DB_ERROR)?;
        // Delete non-SSH connections first so same-host desktop -> SSH FKs clear cleanly.
        for conn in &host.connections {
            tx.execute(
                "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
                 VALUES ('connection', ?1, ?2, unixepoch())
                 ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                    revision = excluded.revision, deleted_at = excluded.deleted_at",
                params![conn.id, conn.revision + 1],
            )
            .map_err(|_| DB_ERROR)?;
            if conn.protocol != ConnectionProtocol::Ssh {
                tx.execute("DELETE FROM connections WHERE id = ?1", [&conn.id])
                    .map_err(|_| DB_ERROR)?;
            }
        }
        tx.execute(
            "INSERT INTO sync_tombstones (entity_type, entity_id, revision, deleted_at)
             VALUES ('host', ?1, ?2, unixepoch())
             ON CONFLICT (entity_type, entity_id) DO UPDATE SET
                revision = excluded.revision, deleted_at = excluded.deleted_at",
            params![host.id, host.revision + 1],
        )
        .map_err(|_| DB_ERROR)?;
        tx.execute("DELETE FROM host_records WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        tx.commit().map_err(|_| DB_ERROR)
    }

    pub(crate) fn write_host_records(&mut self, hosts: Vec<HostRecord>) -> Result<()> {
        self.persist_host_records(hosts, &[])
    }
}

#[tauri::command]
pub(crate) async fn list_host_records(
    app: AppHandle,
) -> std::result::Result<Vec<HostRecord>, String> {
    blocking(app, |storage| storage.host_records()).await
}

#[tauri::command]
pub(crate) async fn save_host_record(
    app: AppHandle,
    host: HostRecord,
    confirmed_repairs: Option<Vec<String>>,
    changes: tauri::State<'_, crate::port_forwarding::RuleChanges>,
) -> std::result::Result<HostRecord, String> {
    // Check if any removed connection has running port forwards.
    let existing = blocking(app.clone(), {
        let host_id = host.id.clone();
        move |storage| match storage.host_record(&host_id) {
            Ok(h) => Ok(Some(h)),
            Err("SSH_HOST_NOT_FOUND") => Ok(None),
            Err(e) => Err(e),
        }
    })
    .await?;
    let next_ids: HashSet<String> = host.connections.iter().map(|c| c.id.clone()).collect();
    let forwards = changes.0.lock().await;
    if let Some(old) = existing {
        for conn in &old.connections {
            if !next_ids.contains(&conn.id) {
                crate::port_forwarding::RuleChanges::ensure_stopped(&forwards, &conn.id, None)?;
            }
        }
    }
    let saved = blocking(app.clone(), move |storage| {
        storage.save_host_record(host, confirmed_repairs.as_deref().unwrap_or_default())
    })
    .await?;
    drop(forwards);
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(saved)
}

#[tauri::command]
pub(crate) async fn remove_host_record(
    app: AppHandle,
    id: String,
    changes: tauri::State<'_, crate::port_forwarding::RuleChanges>,
) -> std::result::Result<(), String> {
    let host = blocking(app.clone(), {
        let id = id.clone();
        move |storage| storage.host_record(&id)
    })
    .await?;
    let forwards = changes.0.lock().await;
    for conn in &host.connections {
        crate::port_forwarding::RuleChanges::ensure_stopped(&forwards, &conn.id, None)?;
    }
    blocking(app.clone(), move |storage| storage.remove_host_record(&id)).await?;
    drop(forwards);
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(())
}

#[tauri::command]
pub(crate) async fn preview_host_impact(
    app: AppHandle,
    host: HostRecord,
) -> std::result::Result<HostImpactPreview, String> {
    blocking(app, move |storage| storage.preview_host_impact(&host)).await
}

#[tauri::command]
pub(crate) async fn preview_remove_host(
    app: AppHandle,
    id: String,
) -> std::result::Result<Vec<ConnectionDependencies>, String> {
    blocking(app, move |storage| storage.preview_remove_host(&id)).await
}

#[tauri::command]
pub(crate) async fn preview_move_connection(
    app: AppHandle,
    connection_id: String,
    target_host_id: String,
) -> std::result::Result<MoveConnectionPreview, String> {
    blocking(app, move |storage| {
        storage.preview_move_connection(&connection_id, &target_host_id)
    })
    .await
}

#[tauri::command]
pub(crate) async fn move_connection_to_host(
    app: AppHandle,
    connection_id: String,
    target_host_id: String,
    keep_effective_address: bool,
) -> std::result::Result<HostRecord, String> {
    let saved = blocking(app.clone(), move |storage| {
        storage.move_connection_to_host(&connection_id, &target_host_id, keep_effective_address)
    })
    .await?;
    crate::mcp_bridge::refresh_grants(&app).await;
    Ok(saved)
}

#[tauri::command]
pub(crate) async fn set_host_favorite(
    app: AppHandle,
    id: String,
    favorite: bool,
) -> std::result::Result<(), String> {
    blocking(app, move |storage| storage.set_host_favorite(&id, favorite)).await
}

#[tauri::command]
pub(crate) async fn list_migration_map(
    app: AppHandle,
) -> std::result::Result<Vec<MigrationIdMapping>, String> {
    blocking(app, |storage| storage.migration_mappings()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ai_permissions::resolve_mcp_grants,
        secrets::tests::MemoryKeychain,
        storage::{open_db, DB_FILENAME},
    };
    use std::collections::BTreeMap;

    #[test]
    fn moving_last_override_preserves_an_importable_source_host() {
        let dir = tempfile::tempdir().unwrap();
        let mut storage = make_storage(&dir, &MemoryKeychain::default());
        storage.db.execute_batch(
            "INSERT INTO host_records(id,name,address) VALUES('source','Source',''),('target','Target','target.example.test');
             INSERT INTO connections(id,host_id,protocol,port,username,host_override) VALUES ('a','source','ssh',22,'ops','override.example.test');"
        ).unwrap();
        let source = storage.host_record("source").unwrap();
        storage.save_host_record(source, &[]).unwrap();
        crate::host_transfer::check_roundtrip(&storage).expect("before move");
        let before = storage.connection_record("a").unwrap().revision;
        crate::hosts::verify_revisions(&storage, "a", &[], &[before]).unwrap();
        storage
            .move_connection_to_host("a", "target", true)
            .unwrap();
        let source = storage.host_record("source").unwrap();
        assert_eq!(source.address, "override.example.test");
        assert!(source.connections.is_empty());
        assert_eq!(
            storage.connection_record("a").unwrap().effective_host,
            "override.example.test"
        );
        crate::host_transfer::check_roundtrip(&storage).expect("after move");
        assert_eq!(
            crate::hosts::verify_revisions(&storage, "a", &[], &[before]),
            Err("SSH_TARGET_CHANGED")
        );
    }

    fn make_storage(dir: &tempfile::TempDir, keychain: &MemoryKeychain) -> Storage {
        Storage {
            db: open_db(&dir.path().join(DB_FILENAME)).unwrap(),
            broker: keychain.open_broker(dir.path(), false),
            legacy_provider_absent: false,
        }
    }

    #[cfg(desktop)]
    #[test]
    fn system_observations_follow_the_saved_target_and_keep_more_specific_results() {
        use crate::host_system::Target;
        let dir = tempfile::tempdir().unwrap();
        let mut storage = make_storage(&dir, &MemoryKeychain::default());
        storage.db.execute_batch(
            "INSERT INTO host_records(id, name, address) VALUES('host', 'Example', 'example.test');
             INSERT INTO connections(id, host_id, protocol, port, username, desktop_tls) VALUES
              ('ssh', 'host', 'ssh', 22, 'ops', 0), ('rdp', 'host', 'rdp', 3389, 'ops', 1);",
        ).unwrap();
        let target = storage.host("ssh").unwrap().target;
        let ssh = || Target::ssh("ssh".into(), &target);
        let rdp = || Target::rdp("rdp".into(), "example.test".into(), 3389, None);
        let system = |store: &Storage| store.host_record("host").unwrap().operating_system;
        assert!(rdp()
            .apply(&mut storage, "Windows".into())
            .unwrap()
            .is_some());
        let mut draft = storage.host_record("host").unwrap();
        assert_eq!(draft.operating_system.as_deref(), Some("Windows"));
        let detail = "Windows 10.0.22631";
        assert!(ssh().apply(&mut storage, detail.into()).unwrap().is_some());
        assert!(rdp()
            .apply(&mut storage, "Windows".into())
            .unwrap()
            .is_none());
        assert!(ssh()
            .apply(&mut storage, "Windows".into())
            .unwrap()
            .is_none());
        assert!(ssh().apply(&mut storage, detail.into()).unwrap().is_none());
        assert_eq!(
            storage.host_record("host").unwrap().revision,
            draft.revision + 1
        );
        draft.tags.push("staging".into());
        let mut saved = storage.save_host_record(draft, &[]).unwrap();
        assert_eq!(saved.operating_system.as_deref(), Some(detail));
        saved.address = "other.example".into();
        saved.operating_system = None;
        storage.save_host_record(saved, &[]).unwrap();
        assert!(ssh()
            .apply(&mut storage, "Debian 12".into())
            .unwrap()
            .is_none());
        assert!(rdp()
            .apply(&mut storage, "Windows".into())
            .unwrap()
            .is_none());
        assert_eq!(system(&storage), None);
    }

    fn v12_base_sql() -> &'static str {
        "CREATE TABLE schema_version (id INTEGER PRIMARY KEY CHECK (id = 1), version INTEGER NOT NULL);
         INSERT INTO schema_version VALUES (1, 12);
         CREATE TABLE keychains (id TEXT PRIMARY KEY, name TEXT NOT NULL, username TEXT NOT NULL, kind TEXT NOT NULL);
         CREATE TABLE secret_refs (id TEXT PRIMARY KEY, keychain_id TEXT NOT NULL REFERENCES keychains(id) ON DELETE CASCADE, kind TEXT NOT NULL, created_at INTEGER NOT NULL, otp_counter INTEGER, UNIQUE (keychain_id, kind));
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
         CREATE TABLE route_hops (owner_id TEXT NOT NULL, position INTEGER NOT NULL, hop_kind TEXT NOT NULL, ref_id TEXT, PRIMARY KEY (owner_id, position));
         CREATE TABLE tags (id TEXT PRIMARY KEY, name TEXT NOT NULL UNIQUE);
         CREATE TABLE host_tags (host_id TEXT NOT NULL, tag_id TEXT NOT NULL, PRIMARY KEY (host_id, tag_id));
         CREATE TABLE forwarding_rules (id TEXT PRIMARY KEY, host_id TEXT NOT NULL, kind TEXT NOT NULL, protocol TEXT, bind_address TEXT NOT NULL, bind_port INTEGER NOT NULL, destination_address TEXT, destination_port INTEGER, auto_start INTEGER NOT NULL DEFAULT 0, allow_non_loopback INTEGER NOT NULL DEFAULT 0);
         CREATE TABLE connection_history (id INTEGER PRIMARY KEY, host_id TEXT, connected_at INTEGER NOT NULL DEFAULT (unixepoch()));
         CREATE TABLE desktop_certificates (endpoint TEXT PRIMARY KEY, fingerprint TEXT NOT NULL);
         CREATE TABLE desktop_profiles (id TEXT PRIMARY KEY, name TEXT NOT NULL, protocol TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL, username TEXT NOT NULL, tls INTEGER NOT NULL, ssh_host_id TEXT, keychain_id TEXT, resolution TEXT NOT NULL, preferences TEXT NOT NULL DEFAULT '{}');"
    }

    #[test]
    fn clean_install_mixed_and_desktop_only_hosts_and_impact_preview() {
        let dir = tempfile::tempdir().unwrap();
        let keychain = MemoryKeychain::default();
        let mut storage = make_storage(&dir, &keychain);

        // Save desktop-only host (RDP) and mixed host (Design workstation: 2 SSH + RDP + VNC).
        let desktop_only = HostRecord {
            id: "host-win".into(),
            name: "Render Box".into(),
            address: "render.example".into(),
            environment: Some("staging".into()),
            operating_system: Some(" Windows 11 ".into()),
            group: Some("Graphics".into()),
            tags: vec!["gpu".into()],
            color: Some("blue".into()),
            icon: Some("monitor".into()),
            favorite: true,
            managed_device_id: Some("managed-dev-99".into()),
            revision: 1,
            updated_at: 0,
            connections: vec![ConnectionRecord {
                id: "conn-rdp-only".into(),
                host_id: "host-win".into(),
                label: "Main desktop".into(),
                protocol: ConnectionProtocol::Rdp,
                host_override: None,
                effective_host: String::new(),
                port: 3389,
                username: r"STUDIO\artist".into(),
                secret_id: None,
                auth_method: AuthMethod::Password,
                identity_file: None,
                agent_socket: None,
                agent_identity: None,
                route_hops: vec![],
                use_system_proxy: false,
                keepalive_seconds: None,
                ssh_options: vec![],
                ai_prompt: None,
                ai_permissions: None,
                desktop_tls: true,
                desktop_resolution: "1920x1080".into(),
                desktop_ssh_connection_id: None,
                desktop_preferences: DesktopPreferences {
                    view_only: true,
                    sound: true,
                    ..Default::default()
                },
                repair_issue: None,
                revision: 1,
                updated_at: 0,
            }],
        };
        let saved_desktop = storage.save_host_record(desktop_only, &[]).unwrap();
        assert_eq!(saved_desktop.connections.len(), 1);
        assert_eq!(
            saved_desktop.operating_system.as_deref(),
            Some("Windows 11")
        );
        assert_eq!(
            storage.host_records().unwrap()[0].operating_system,
            saved_desktop.operating_system
        );
        assert_eq!(
            saved_desktop.connections[0].effective_host,
            "render.example"
        );
        assert!(saved_desktop.connections[0].desktop_preferences.view_only);
        assert_eq!(
            saved_desktop.managed_device_id.as_deref(),
            Some("managed-dev-99")
        );

        let mixed = HostRecord {
            id: "host-ws03".into(),
            name: "Design workstation".into(),
            address: "ws-03.example".into(),
            environment: Some("production".into()),
            operating_system: None,
            group: None,
            tags: vec!["workstation".into()],
            color: None,
            icon: None,
            favorite: false,
            managed_device_id: None,
            revision: 1,
            updated_at: 0,
            connections: vec![
                ConnectionRecord {
                    id: "conn-ssh-ops".into(),
                    host_id: "host-ws03".into(),
                    label: "Ops".into(),
                    protocol: ConnectionProtocol::Ssh,
                    host_override: None,
                    effective_host: String::new(),
                    port: 22,
                    username: "ops".into(),
                    secret_id: None,
                    auth_method: AuthMethod::Agent,
                    identity_file: None,
                    agent_socket: None,
                    agent_identity: None,
                    route_hops: vec![],
                    use_system_proxy: false,
                    keepalive_seconds: Some(30),
                    ssh_options: vec![],
                    ai_prompt: None,
                    ai_permissions: None,
                    desktop_tls: false,
                    desktop_resolution: "1920x1080".into(),
                    desktop_ssh_connection_id: None,
                    desktop_preferences: DesktopPreferences::default(),
                    repair_issue: None,
                    revision: 1,
                    updated_at: 0,
                },
                ConnectionRecord {
                    id: "conn-ssh-diag".into(),
                    host_id: "host-ws03".into(),
                    label: "Diagnostics".into(),
                    protocol: ConnectionProtocol::Ssh,
                    host_override: Some("ws-03-diag.example".into()),
                    effective_host: String::new(),
                    port: 2222,
                    username: "diag".into(),
                    secret_id: None,
                    auth_method: AuthMethod::Agent,
                    identity_file: None,
                    agent_socket: None,
                    agent_identity: None,
                    route_hops: vec![],
                    use_system_proxy: false,
                    keepalive_seconds: None,
                    ssh_options: vec![],
                    ai_prompt: None,
                    ai_permissions: None,
                    desktop_tls: false,
                    desktop_resolution: "1920x1080".into(),
                    desktop_ssh_connection_id: None,
                    desktop_preferences: DesktopPreferences::default(),
                    repair_issue: None,
                    revision: 1,
                    updated_at: 0,
                },
                ConnectionRecord {
                    id: "conn-rdp-designer".into(),
                    host_id: "host-ws03".into(),
                    label: "Designer".into(),
                    protocol: ConnectionProtocol::Rdp,
                    host_override: Some("127.0.0.1".into()),
                    effective_host: String::new(),
                    port: 3389,
                    username: "designer".into(),
                    secret_id: None,
                    auth_method: AuthMethod::Password,
                    identity_file: None,
                    agent_socket: None,
                    agent_identity: None,
                    route_hops: vec![],
                    use_system_proxy: false,
                    keepalive_seconds: None,
                    ssh_options: vec![],
                    ai_prompt: None,
                    ai_permissions: None,
                    desktop_tls: true,
                    desktop_resolution: "1920x1080".into(),
                    desktop_ssh_connection_id: Some("conn-ssh-ops".into()),
                    desktop_preferences: DesktopPreferences::default(),
                    repair_issue: None,
                    revision: 1,
                    updated_at: 0,
                },
            ],
        };
        let saved = storage.save_host_record(mixed, &[]).unwrap();
        assert_eq!(saved.connections.len(), 3);

        // Preview editing host address: only inheriting connections (conn-ssh-ops) are affected.
        let mut edited = saved.clone();
        edited.address = "ws-03-new.example".into();
        let preview = storage.preview_host_impact(&edited).unwrap();
        assert!(preview.address_changed);
        assert_eq!(preview.affected_connections.len(), 1);
        assert_eq!(
            preview.affected_connections[0].connection_id,
            "conn-ssh-ops"
        );
        assert_eq!(
            preview.affected_connections[0].next_host,
            "ws-03-new.example"
        );

        // Removing conn-ssh-ops while conn-rdp-designer still tunnels through it must be blocked.
        let mut bad_remove = saved.clone();
        bad_remove.connections.retain(|c| c.id != "conn-ssh-ops");
        let remove_preview = storage.preview_host_impact(&bad_remove).unwrap();
        assert_eq!(remove_preview.removed_connections.len(), 1);
        assert!(remove_preview.removed_connections[0].blocked);
        assert_eq!(
            remove_preview.removed_connections[0]
                .dependent_desktops
                .len(),
            1
        );
        assert_eq!(
            storage.save_host_record(bad_remove, &[]),
            Err("DESKTOP_HOST_IN_USE")
        );

        // Removing the whole host (both desktop and its same-host SSH tunnel) succeeds and records tombstones.
        storage.remove_host_record("host-ws03").unwrap();
        let tombstones: i64 = storage
            .db
            .query_row("SELECT count(*) FROM sync_tombstones", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tombstones, 4); // 1 host + 3 connections
    }

    #[test]
    fn migrates_v12_mixed_records_overlapping_ids_duplicate_names_without_merging() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(v12_base_sql()).unwrap();
        db.execute_batch(crate::storage::terminal_data::SCHEMA)
            .unwrap();
        db.execute_batch(crate::sftp::SCHEMA).unwrap();
        db.execute_batch(crate::storage::assistant_data::SCHEMA)
            .unwrap();
        db.execute_batch(
            "INSERT INTO host_groups VALUES ('Ops', 'Ops');
             INSERT INTO tags VALUES ('prod', 'prod');
             INSERT INTO keychains VALUES ('k-pw', 'Shared PW', 'ops', 'PASSWORD');
             INSERT INTO secret_refs VALUES ('11111111-1111-4111-8111-111111111111', 'k-pw', 'PASSWORD', 100, NULL);
             -- Two SSH hosts sharing identical name and address but different routes/accounts:
             INSERT INTO hosts VALUES ('bastion', 'Jump', 'jump.example', 22, 'jumpuser', NULL, 'agent', NULL, NULL, NULL, 'Ops', 'blue', 'server', 30, '[]', NULL, NULL);
             INSERT INTO hosts VALUES ('shared-id', 'App Node', '10.0.0.5', 22, 'ops', 'k-pw', 'password', NULL, NULL, NULL, 'Ops', 'teal', 'cloud', 45, '[\"ForwardAgent no\"]', 'Staging node', '{\"accessLevel\":\"read_only\"}');
             INSERT INTO hosts VALUES ('app-prod', 'App Node', '10.0.0.5', 22, 'ops', 'k-pw', 'password', NULL, NULL, NULL, 'Ops', 'rose', 'cloud', 45, '[]', NULL, NULL);
             INSERT INTO route_hops VALUES ('app-prod', 0, 'proxy_system', NULL), ('app-prod', 1, 'ssh_host', 'bastion');
             INSERT INTO host_tags VALUES ('shared-id', 'prod');
             INSERT INTO forwarding_rules VALUES ('fw-1', 'shared-id', 'local', NULL, '127.0.0.1', 8080, '127.0.0.1', 80, 1, 0);
             INSERT INTO sftp_bookmarks VALUES ('shared-id', '/var/log');
             -- Desktop profile with OVERLAPPING ID ('shared-id') AND matching name/address: must NEVER merge!
             INSERT INTO desktop_profiles VALUES ('shared-id', 'App Node', 'rdp', '127.0.0.1', 3389, 'designer', 1, 'shared-id', 'k-pw', '1920x1080', '{\"sound\":true,\"span\":false}');
             INSERT INTO desktop_profiles VALUES ('vnc-direct', 'App Node', 'vnc', '10.0.0.5', 5900, '', 1, NULL, NULL, '1280x720', '{}');
             INSERT INTO desktop_certificates VALUES ('rdp/ssh/ops@10.0.0.5:22/3389', 'AABBCC');",
        )
        .unwrap();
        drop(db);

        let keychain = MemoryKeychain::default();
        let storage = make_storage(&dir, &keychain);
        let hosts = storage.host_records().unwrap();
        // 3 SSH + 2 Desktop = 5 distinct HostRecords (never auto-merged on name/IP/loopback!).
        assert_eq!(hosts.len(), 5);

        // SSH connection retains exact legacy ID 'shared-id', forwarding, bookmark, tag, and AI grant.
        let ssh_conn = storage.connection_record("shared-id").unwrap();
        assert_eq!(ssh_conn.protocol, ConnectionProtocol::Ssh);
        assert_eq!(ssh_conn.effective_host, "10.0.0.5");
        assert_eq!(storage.forwarding_rules("shared-id").unwrap().len(), 1);
        let grants = resolve_mcp_grants(&storage, &BTreeMap::new()).unwrap();
        assert!(grants.get("shared-id").is_some_and(|g| g.read_output));
        assert!(!grants.contains_key("vnc-direct"));

        // Colliding desktop profile got a deterministic non-colliding ID recorded in migration_id_map,
        // while preserving its tunnel reference to SSH connection 'shared-id' and its preferences!
        let mappings = storage.migration_mappings().unwrap();
        assert_eq!(mappings.len(), 5);
        let dp_map = mappings
            .iter()
            .find(|m| m.source_type == "desktop_profile" && m.source_id == "shared-id")
            .unwrap();
        assert_ne!(dp_map.connection_id, "shared-id");
        let dp_conn = storage.connection_record(&dp_map.connection_id).unwrap();
        assert_eq!(dp_conn.protocol, ConnectionProtocol::Rdp);
        assert_eq!(
            dp_conn.desktop_ssh_connection_id.as_deref(),
            Some("shared-id")
        );
        assert!(dp_conn.desktop_preferences.sound);

        // Non-colliding desktop profile retained its original ID 'vnc-direct'.
        let vnc_conn = storage.connection_record("vnc-direct").unwrap();
        assert_eq!(vnc_conn.protocol, ConnectionProtocol::Vnc);

        // Certificate pin scope preserved verbatim.
        let pin: String = storage
            .db
            .query_row(
                "SELECT fingerprint FROM desktop_certificates WHERE endpoint = 'rdp/ssh/ops@10.0.0.5:22/3389'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(pin, "AABBCC");

        // Second launch opens cleanly without re-migrating or changing IDs.
        drop(storage);
        let storage2 = make_storage(&dir, &keychain);
        assert_eq!(storage2.host_records().unwrap().len(), 5);
        assert_eq!(storage2.migration_mappings().unwrap().len(), 5);
    }

    #[test]
    fn migration_flags_dangling_routes_and_credentials_for_repair_and_denies_grants() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(DB_FILENAME);
        let db = Connection::open(&path).unwrap();
        db.execute_batch(v12_base_sql()).unwrap();
        db.execute_batch(crate::storage::terminal_data::SCHEMA)
            .unwrap();
        db.execute_batch(crate::sftp::SCHEMA).unwrap();
        db.execute_batch(crate::storage::assistant_data::SCHEMA)
            .unwrap();
        db.execute_batch(
            "PRAGMA foreign_keys = OFF;
             INSERT INTO hosts VALUES ('broken-ssh', 'Broken SSH', 'app.example', 22, 'ops', 'missing-key', 'password', NULL, NULL, NULL, NULL, NULL, NULL, NULL, '[]', NULL, '{\"accessLevel\":\"read_only\"}');
             INSERT INTO route_hops VALUES ('broken-ssh', 0, 'ssh_host', 'missing-jump');
             INSERT INTO desktop_profiles VALUES ('broken-rdp', 'Broken RDP', 'rdp', '127.0.0.1', 3389, 'user', 1, 'missing-tunnel-ssh', 'missing-pw', '1920x1080', '{}');",
        )
        .unwrap();
        drop(db);

        let keychain = MemoryKeychain::default();
        let mut storage = make_storage(&dir, &keychain);
        let ssh = storage.connection_record("broken-ssh").unwrap();
        let issue = ssh.repair_issue.as_deref().unwrap();
        assert!(issue.contains("MISSING_JUMP_HOP:missing-jump"));
        assert!(issue.contains("MISSING_CREDENTIAL:missing-key"));

        // Broken SSH connection must be excluded from MCP grants until repaired.
        let grants = resolve_mcp_grants(&storage, &BTreeMap::new()).unwrap();
        assert!(!grants.contains_key("broken-ssh"));

        // Broken tunneled RDP must be flagged for repair (never silently turned into usable direct).
        let rdp = storage.connection_record("broken-rdp").unwrap();
        let rdp_issue = rdp.repair_issue.as_deref().unwrap();
        assert!(rdp_issue.contains("MISSING_SSH_ROUTE:missing-tunnel-ssh"));
        assert!(rdp_issue.contains("MISSING_CREDENTIAL:missing-pw"));

        for conn in [&ssh, &rdp] {
            let mut host = storage.host_record(&conn.host_id).unwrap();
            host.name.push_str(" renamed");
            host.connections[0].repair_issue = None;
            let saved = storage.save_host_record(host, &[]).unwrap();
            assert_eq!(saved.connections[0].repair_issue, conn.repair_issue);
            assert!(!resolve_mcp_grants(&storage, &BTreeMap::new())
                .unwrap()
                .contains_key(&conn.id));
            let mut stale = saved.clone();
            stale.connections[0].revision -= 1;
            let confirmed = std::slice::from_ref(&conn.id);
            assert_eq!(
                storage.save_host_record(stale, confirmed),
                Err("CONNECTION_NEEDS_REPAIR")
            );
            let repaired = storage.save_host_record(saved, confirmed).unwrap();
            assert!(repaired.connections[0].repair_issue.is_none());
        }
    }

    fn archive_records(value: serde_json::Value) -> Vec<HostRecord> {
        serde_json::from_value::<crate::host_transfer::Archive>(value)
            .unwrap()
            .into_saved_records()
            .unwrap()
    }

    #[test]
    fn edits_validate_the_final_connection_graph_and_keep_protocols_stable() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let mut store = make_storage(&dir, &MemoryKeychain::default());
        let mut records = archive_records(json!({"version":2,"hosts":[
            {"id":"empty","name":"Empty","host":"one.test","port":22,"username":"","authMethod":"password","connections":[]},
            {"id":"h","name":"Shared","host":"shared.test","port":22,"username":"u","authMethod":"password","connections":[
                {"id":"a","protocol":"ssh","port":22},{"id":"b","protocol":"ssh","port":22,"routeHops":["a"]},
                {"id":"d","protocol":"vnc","port":5900}]}
        ]}));
        assert!(records[0].connections.is_empty());
        let mut h = records.pop().unwrap();
        store.save_host_record(h.clone(), &[]).unwrap();
        let b = h.connections[1].id.clone();
        let a = h.connections[0].id.clone();
        let mut legacy = store.host(&a).unwrap();
        legacy.target.host = "different.test".into();
        store.save_host(legacy).unwrap();
        assert_eq!(
            store.connection_record(&a).unwrap().effective_host,
            "different.test"
        );
        assert_eq!(
            store.connection_record(&b).unwrap().effective_host,
            "shared.test"
        );
        let mut collision = store.host(&a).unwrap();
        collision.id = h.connections[2].id.clone();
        assert!(store.save_host(collision).is_err());
        let mut invalid = h.clone();
        invalid.connections[0].protocol = ConnectionProtocol::Vnc;
        assert_eq!(
            store.save_host_record(invalid, &[]).err(),
            Some("SSH_HOST_INVALID")
        );
        h.connections[0].route_hops = vec![b];
        assert_eq!(
            store.save_host_record(h.clone(), &[]).err(),
            Some("SSH_JUMP_CYCLE")
        );
        h.connections.remove(0);
        assert!(store.preview_host_impact(&h).unwrap().removed_connections[0].blocked);
        assert_eq!(
            store.save_host_record(h.clone(), &[]).err(),
            Some("SSH_JUMP_IN_USE")
        );
        h.connections[0].route_hops.clear();
        assert!(!store.preview_host_impact(&h).unwrap().removed_connections[0].blocked);
        store.save_host_record(h, &[]).unwrap();
        assert!(store.connection_record(&a).is_err());
    }

    #[test]
    fn import_validates_forward_references_and_rolls_back_the_whole_batch() {
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let mut storage = make_storage(&dir, &MemoryKeychain::default());
        let records = archive_records(json!({"version":1,"hosts":[
            {"id":"first","name":"First","host":"first.example","username":"ops","authMethod":"agent","port":22},
            {"id":"app","name":"App","host":"app.example","username":"ops","authMethod":"agent","port":22,"routeHops":["relay"]},
            {"id":"relay","name":"Relay","host":"relay.example","username":"ops","authMethod":"agent","port":22}
        ]}));
        let mut invalid = records.clone();
        invalid[2].address = "invalid address".into();
        assert_eq!(storage.write_host_records(invalid), Err("SSH_HOST_INVALID"));
        assert!(storage.host_records().unwrap().is_empty());
        let app = records[1].connections[0].id.clone();
        let relay = records[2].connections[0].id.clone();
        storage.write_host_records(records).unwrap();
        assert_eq!(storage.connection_record(&app).unwrap().route_hops, [relay]);
        let mixed = archive_records(json!({"version":2,"hosts":[
            {"id":"1","name":"Display","host":"127.0.0.1","username":"ops","authMethod":"password","port":3389,
             "connections":[{"id":"c1","protocol":"rdp","username":"ops","port":3389,"desktopTls":true,"desktopSshConnectionId":"c2"}]},
            {"id":"2","name":"Relay","host":"relay.example","username":"ops","authMethod":"agent","port":22,
             "connections":[{"id":"c2","protocol":"ssh","username":"ops","port":22}]}
        ]}));
        let display = mixed[0].connections[0].id.clone();
        let relay = mixed[1].connections[0].id.clone();
        storage.write_host_records(mixed).unwrap();
        assert_eq!(
            storage
                .connection_record(&display)
                .unwrap()
                .desktop_ssh_connection_id,
            Some(relay)
        );
    }

    #[test]
    fn archives_never_grant_mcp_access_over_local_defaults() {
        use crate::terminal_context::{AiAccessLevel, AiPermissionPolicy};
        use serde_json::json;
        let dir = tempfile::tempdir().unwrap();
        let mut storage = make_storage(&dir, &MemoryKeychain::default());
        let mut config = storage.get_assistant_config().unwrap();
        config.permission_defaults = AiPermissionPolicy::from_level(AiAccessLevel::NoAccess);
        storage.save_assistant_config(config).unwrap();
        let policy = r#"{"accessLevel":"read_only"}"#;
        for version in [1, 2] {
            let mut host = json!({"id":"1","name":"App","host":"app.example","port":22,"username":"ops","authMethod":"agent","aiPermissions":policy});
            if version == 2 {
                host["connections"] = json!([{"id":"c1","protocol":"ssh","port":22,"username":"ops","aiPermissions":policy}]);
            }
            storage
                .write_host_records(archive_records(json!({"version":version,"hosts":[host]})))
                .unwrap();
        }
        assert_eq!(storage.host_records().unwrap().len(), 2);
        assert!(resolve_mcp_grants(&storage, &BTreeMap::new())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn migration_rolls_back_on_error_and_retry_produces_identical_ids() {
        let dir1 = tempfile::tempdir().unwrap();
        let path1 = dir1.path().join(DB_FILENAME);
        let setup_v12 = |p: &std::path::Path, corrupt_protocol: bool| {
            let db = Connection::open(p).unwrap();
            db.execute_batch(v12_base_sql()).unwrap();
            db.execute_batch(crate::storage::terminal_data::SCHEMA)
                .unwrap();
            db.execute_batch(crate::sftp::SCHEMA).unwrap();
            db.execute_batch(crate::storage::assistant_data::SCHEMA)
                .unwrap();
            db.execute_batch(
                "INSERT INTO hosts VALUES ('ssh-1', 'Node', 'node.example', 22, 'ops', NULL, 'agent', NULL, NULL, NULL, NULL, NULL, NULL, NULL, '[]', NULL, NULL);",
            )
            .unwrap();
            let proto = if corrupt_protocol { "bogus" } else { "rdp" };
            db.execute(
                "INSERT INTO desktop_profiles VALUES ('ssh-1', 'Node Desktop', ?1, 'node.example', 3389, 'user', 1, NULL, NULL, '1920x1080', '{}')",
                [proto],
            )
            .unwrap();
        };

        // 1. Corrupt row fails CHECK constraint during v12->v13 and rolls back completely.
        setup_v12(&path1, true);
        assert!(open_db(&path1).is_err());

        // Verify previous v12 data is still intact and usable after rollback.
        let raw = Connection::open(&path1).unwrap();
        let version: u32 = raw
            .query_row("SELECT version FROM schema_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 12);
        let legacy_count: i64 = raw
            .query_row("SELECT count(*) FROM hosts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(legacy_count, 1);

        // 2. Fix corrupt row and retry migration.
        raw.execute(
            "UPDATE desktop_profiles SET protocol = 'rdp' WHERE id = 'ssh-1'",
            [],
        )
        .unwrap();
        drop(raw);
        let db1 = open_db(&path1).unwrap();

        // 3. Compare against a clean independent migration of the same v12 fixture: IDs must match identically.
        let dir2 = tempfile::tempdir().unwrap();
        let path2 = dir2.path().join(DB_FILENAME);
        setup_v12(&path2, false);
        let db2 = open_db(&path2).unwrap();

        let read_map = |conn: &Connection| -> Vec<(String, String, String, String)> {
            let mut s = conn
                .prepare("SELECT source_type, source_id, host_id, connection_id FROM migration_id_map ORDER BY source_type, source_id")
                .unwrap();
            s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .unwrap()
                .collect::<rusqlite::Result<Vec<_>>>()
                .unwrap()
        };
        assert_eq!(read_map(&db1), read_map(&db2));
    }

    #[test]
    fn password_links_are_converted_once_and_conflicts_need_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let keychain = MemoryKeychain::default();
        let storage = make_storage(&dir, &keychain);
        storage.db.execute_batch(
            "INSERT INTO keychains (id, name, username, kind) VALUES ('p','Shared','ops','PASSWORD');
             INSERT INTO secret_refs VALUES ('22222222-2222-4222-8222-222222222222','p','PASSWORD',100,NULL);
             INSERT INTO host_records (id,name,address) VALUES ('h','Studio','studio.example');
             INSERT INTO connections (id,host_id,protocol,port,username,secret_id,auth_method,desktop_tls)
             VALUES ('s','h','ssh',22,'ops','p','password',0),
                    ('v','h','vnc',5900,'ops','p','password',0),
                    ('r','h','rdp',3389,'designer','p','password',1),
                    ('i','h','ssh',22,'other','p','keyboardInteractive',0),
                    ('m','h','ssh',22,'manual',NULL,'password',0);"
        ).unwrap();
        drop(storage);
        let storage = make_storage(&dir, &keychain);
        for id in ["s", "v"] {
            let conn = storage.connection_record(id).unwrap();
            assert!(conn.username.is_empty());
            assert_eq!(conn.secret_id.as_deref(), Some("p"));
            assert!(conn.repair_issue.is_none());
        }
        assert_eq!(storage.connection_record("i").unwrap().username, "other");
        assert_eq!(storage.connection_record("m").unwrap().username, "manual");
        let conflict = storage.connection_record("r").unwrap();
        assert_eq!(conflict.username, "designer");
        assert_eq!(conflict.repair_issue.as_deref(), Some("credential_account"));
        drop(storage);
        let mut storage = make_storage(&dir, &keychain);
        assert_eq!(
            storage.connection_record("r").unwrap().revision,
            conflict.revision
        );
        let mut host = storage.host_record("h").unwrap();
        let row = host.connections.iter_mut().find(|c| c.id == "r").unwrap();
        row.username.clear();
        assert_eq!(
            storage.save_host_record(host.clone(), &[]).unwrap_err(),
            "CONNECTION_NEEDS_REPAIR"
        );
        let saved = storage.save_host_record(host, &["r".into()]).unwrap();
        let repaired = saved.connections.iter().find(|c| c.id == "r").unwrap();
        assert!(repaired.username.is_empty() && repaired.repair_issue.is_none());
        assert_eq!(
            super::super::password_account(&storage.db, "p", "").unwrap(),
            "ops"
        );
        crate::host_transfer::check_roundtrip(&storage).unwrap();
    }

    #[test]
    fn explicit_move_connection_preserves_id_and_keeps_shared_keychain_on_delete() {
        let dir = tempfile::tempdir().unwrap();
        let keychain = MemoryKeychain::default();
        let mut storage = make_storage(&dir, &keychain);
        storage
            .db
            .execute_batch(
                "INSERT INTO keychains (id, name, username, kind) VALUES ('shared-pw', 'Shared', 'ops', 'PASSWORD');
                 INSERT INTO secret_refs VALUES ('22222222-2222-4222-8222-222222222222', 'shared-pw', 'PASSWORD', 100, NULL);
                 INSERT INTO host_records (id, name, address) VALUES ('h-a', 'Workstation', 'ws.example'), ('h-b', 'Legacy Desktop', 'ws-alt.example');
                 INSERT INTO connections (id, host_id, protocol, port, username, secret_id, auth_method)
                 VALUES ('c-ssh', 'h-a', 'ssh', 22, 'ops', 'shared-pw', 'password');
                 INSERT INTO connections (id, host_id, protocol, port, username, secret_id, auth_method, desktop_tls, desktop_resolution)
                 VALUES ('c-rdp', 'h-b', 'rdp', 3389, 'designer', 'shared-pw', 'password', 1, '1920x1080');",
            )
            .unwrap();

        let preview = storage.preview_move_connection("c-rdp", "h-a").unwrap();
        assert!(preview.preserves_id);
        assert!(preview.trust_scope_changes);
        assert_eq!(preview.effective_host_before, "ws-alt.example");
        assert_eq!(preview.effective_host_after_inherit, "ws.example");

        let moved_host = storage
            .move_connection_to_host("c-rdp", "h-a", true)
            .unwrap();
        assert_eq!(moved_host.connections.len(), 2);
        let moved_rdp = storage.connection_record("c-rdp").unwrap();
        assert_eq!(moved_rdp.host_id, "h-a");
        assert_eq!(moved_rdp.effective_host, "ws-alt.example"); // preserved via host_override

        // Removing c-rdp leaves shared keychain and c-ssh intact.
        let mut trimmed = moved_host.clone();
        trimmed.connections.retain(|c| c.id != "c-rdp");
        storage.save_host_record(trimmed, &[]).unwrap();
        assert!(storage.connection_record("c-ssh").is_ok());
        assert!(storage.keychain("shared-pw").is_ok());
    }
}
