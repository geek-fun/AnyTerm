use super::{invalid, storage, AppHandle, Protocol};
pub(crate) use crate::storage::unified::{
    DesktopPreferences as Preferences, DesktopRsaMode as RsaMode,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Profile {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub tls: bool,
    pub ssh_host_id: Option<String>,
    pub keychain_id: Option<String>,
    pub resolution: String,
    #[serde(default)]
    pub preferences: Preferences,
}

impl Protocol {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Rdp => "rdp",
            Self::Vnc => "vnc",
        }
    }
}

impl Profile {
    pub(super) fn validate(&self) -> io::Result<()> {
        if self.host.trim().is_empty()
            || self.host.len() > 255
            || self.host.contains(['/', '\\'])
            || self.host.chars().any(char::is_whitespace)
            || self.host.chars().any(char::is_control)
            || self.port == 0
            || (self.preferences.rsa != RsaMode::Off
                && (self.protocol != Protocol::Vnc || self.tls))
            || (self.preferences.rsa == RsaMode::LoginOnly && self.ssh_host_id.is_none())
            || self.username.len() > 256
            || self.username.chars().any(char::is_control)
            || (self.ssh_host_id.is_some() && self.host != "127.0.0.1")
            || (self.protocol == Protocol::Rdp && (!self.tls || self.username.trim().is_empty()))
            || !matches!(
                self.resolution.as_str(),
                "1280x720" | "1600x900" | "1920x1080" | "2560x1440"
            )
        {
            return Err(invalid());
        }
        Ok(())
    }
}

fn list_profiles(db: &Connection) -> rusqlite::Result<Vec<Profile>> {
    let mut statement = db.prepare(
        "SELECT c.id,
                CASE WHEN trim(c.label) != '' THEN h.name || ' (' || trim(c.label) || ')' ELSE h.name END,
                c.protocol,
                COALESCE(NULLIF(trim(c.host_override), ''), h.address),
                c.port, coalesce(k.username, c.username), c.desktop_tls, c.desktop_ssh_connection_id,
                c.secret_id, c.desktop_resolution, c.desktop_preferences
         FROM connections c
         JOIN host_records h ON h.id = c.host_id
         LEFT JOIN keychains k ON k.id = c.secret_id AND k.kind = 'PASSWORD'
         WHERE c.protocol IN ('rdp', 'vnc')
         ORDER BY h.name COLLATE NOCASE, c.label COLLATE NOCASE, c.id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(Profile {
            id: row.get(0)?,
            name: row.get(1)?,
            protocol: match row.get::<_, String>(2)?.as_str() {
                "rdp" => Protocol::Rdp,
                "vnc" => Protocol::Vnc,
                _ => return Err(rusqlite::Error::InvalidQuery),
            },
            host: row.get(3)?,
            port: row.get(4)?,
            username: row.get(5)?,
            tls: row.get(6)?,
            ssh_host_id: row.get(7)?,
            keychain_id: row.get(8)?,
            resolution: row.get(9)?,
            preferences: serde_json::from_str(&row.get::<_, String>(10)?)
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
        })
    })?;
    rows.collect()
}

#[tauri::command]
pub(crate) async fn desktop_profiles(app: AppHandle) -> Result<Vec<Profile>, String> {
    storage::blocking(app, |storage| {
        storage.require_unlocked()?;
        list_profiles(&storage.db).map_err(|_| storage::DB_ERROR)
    })
    .await
}

fn save_profile(db: &Connection, mut profile: Profile) -> Result<(), &'static str> {
    if profile.name.trim().is_empty()
        || profile.name.len() > 256
        || profile.name.chars().any(char::is_control)
        || profile.id.len() > 64
        || profile.id.is_empty()
    {
        return Err("DESKTOP_INVALID");
    }
    let tx = db.unchecked_transaction().map_err(|_| storage::DB_ERROR)?;
    let db = &tx;
    if let Some(id) = &profile.ssh_host_id {
        let available: bool = db.query_row(
            "SELECT EXISTS (SELECT 1 FROM connections WHERE id = ?1 AND protocol = 'ssh' AND repair_issue IS NULL)",
            [id],
            |row| row.get(0),
        ).map_err(|_| storage::DB_ERROR)?;
        if !available {
            return Err("VNC_SSH");
        }
    }
    if let Some(id) = &profile.keychain_id {
        profile.username = storage::password_account(db, id, &profile.username)?;
    }
    profile.validate().map_err(|_| "DESKTOP_INVALID")?;
    if profile.keychain_id.is_some() {
        profile.username.clear();
    }
    let owner: Option<(String, String, Option<String>)> = db
        .query_row(
            "SELECT host_id,protocol,repair_issue FROM connections WHERE id=?1",
            [&profile.id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|_| storage::DB_ERROR)?;
    let host_id = match owner {
        Some((_, _, Some(_))) => return Err("CONNECTION_NEEDS_REPAIR"),
        Some((id, protocol, None)) if profile.protocol.name() == protocol => id,
        Some(_) => return Err("DESKTOP_INVALID"),
        None => storage::unified::deterministic_id("host-from-desktop", &profile.id),
    };
    let prefs = serde_json::to_string(&profile.preferences).map_err(|_| storage::DB_ERROR)?;
    db.execute(
        "INSERT INTO host_records (id, name, address) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            operating_system = CASE WHEN address <> excluded.address THEN NULL ELSE host_records.operating_system END,
            address = excluded.address,
            revision = host_records.revision + 1,
            updated_at = unixepoch()
            WHERE NOT EXISTS(SELECT 1 FROM connections WHERE host_id=host_records.id AND id<>?4)",
        params![host_id, profile.name.trim(), profile.host,profile.id],
    )
    .map_err(|_| storage::DB_ERROR)?;
    let host_address: String = db
        .query_row(
            "SELECT address FROM host_records WHERE id = ?1",
            [&host_id],
            |row| row.get(0),
        )
        .map_err(|_| storage::DB_ERROR)?;
    let host_override = (host_address != profile.host).then_some(profile.host.as_str());
    db.execute(
        "INSERT INTO connections
         (id, host_id, label, protocol, host_override, port, username, secret_id, auth_method,
          desktop_tls, desktop_resolution, desktop_ssh_connection_id, desktop_preferences, repair_issue)
         VALUES (?1, ?2, '', ?3, ?4, ?5, ?6, ?7, 'password', ?8, ?9, ?10, ?11, NULL)
         ON CONFLICT(id) DO UPDATE SET
            protocol = excluded.protocol,
            host_override = excluded.host_override,
            port = excluded.port,
            username = excluded.username,
            secret_id = excluded.secret_id,
            desktop_tls = excluded.desktop_tls,
            desktop_resolution = excluded.desktop_resolution,
            desktop_ssh_connection_id = excluded.desktop_ssh_connection_id,
            desktop_preferences = excluded.desktop_preferences,
            revision = connections.revision + 1,
            updated_at = unixepoch()",
        params![
            profile.id,
            host_id,
            profile.protocol.name(),
            host_override,
            profile.port,
            profile.username,
            profile.keychain_id,
            profile.tls,
            profile.resolution,
            profile.ssh_host_id,
            prefs,
        ],
    )
    .map_err(|_| storage::DB_ERROR)?;
    tx.commit().map_err(|_| storage::DB_ERROR)
}

#[tauri::command]
pub(crate) async fn save_desktop_profile(app: AppHandle, profile: Profile) -> Result<(), String> {
    storage::blocking(app, move |storage| {
        storage.require_unlocked()?;
        save_profile(&storage.db, profile)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_desktop_profile(app: AppHandle, id: String) -> Result<(), String> {
    storage::blocking(app, move |storage| {
        storage.require_unlocked()?;
        let parent: Option<String> = storage
            .db
            .query_row(
                "SELECT host_id FROM connections WHERE id = ?1 AND protocol IN ('rdp', 'vnc')",
                [&id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|_| storage::DB_ERROR)?;
        storage
            .db
            .execute(
                "DELETE FROM connections WHERE id = ?1 AND protocol IN ('rdp', 'vnc')",
                [&id],
            )
            .map_err(|_| storage::DB_ERROR)?;
        if let Some(host_id) = parent {
            let remaining: i64 = storage
                .db
                .query_row(
                    "SELECT count(*) FROM connections WHERE host_id = ?1",
                    [&host_id],
                    |row| row.get(0),
                )
                .map_err(|_| storage::DB_ERROR)?;
            if remaining == 0 {
                storage
                    .db
                    .execute("DELETE FROM host_records WHERE id = ?1", [&host_id])
                    .map_err(|_| storage::DB_ERROR)?;
            }
        }
        Ok(())
    })
    .await
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Certificate {
    endpoint: String,
    fingerprint: String,
}

#[tauri::command]
pub(crate) async fn desktop_certificates(app: AppHandle) -> Result<Vec<Certificate>, String> {
    storage::blocking(app, |storage| {
        storage.require_unlocked()?;
        let mut statement = storage
            .db
            .prepare("SELECT endpoint,fingerprint FROM desktop_certificates ORDER BY endpoint")
            .map_err(|_| storage::DB_ERROR)?;
        let rows = statement
            .query_map([], |row| {
                Ok(Certificate {
                    endpoint: row.get(0)?,
                    fingerprint: row.get(1)?,
                })
            })
            .map_err(|_| storage::DB_ERROR)?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(|_| storage::DB_ERROR)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_desktop_certificate(
    app: AppHandle,
    certificate: Certificate,
) -> Result<(), String> {
    storage::blocking(app, move |storage| {
        storage.require_unlocked()?;
        storage
            .db
            .execute(
                "DELETE FROM desktop_certificates WHERE endpoint=?1 AND fingerprint=?2",
                params![certificate.endpoint, certificate.fingerprint],
            )
            .map_err(|_| storage::DB_ERROR)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_round_trip_requires_password_keychains_and_preserves_route() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(crate::storage::unified::SCHEMA_V14)
            .unwrap();
        db.execute_batch(
            "PRAGMA foreign_keys = ON;
            INSERT INTO host_records (id, name, address) VALUES ('h-ssh', 'Bastion', 'bastion.test');
            INSERT INTO connections (id, host_id, protocol, port, username, auth_method)
            VALUES ('ssh', 'h-ssh', 'ssh', 22, 'ops', 'agent');
            INSERT INTO keychains (id, name, username, kind) VALUES ('pw', 'PW', 'user', 'PASSWORD'), ('key', 'Key', '', 'SSH_KEY');",
        )
        .unwrap();
        let profile = |key: &str| Profile {
            id: "id".into(),
            name: "work".into(),
            protocol: Protocol::Rdp,
            host: "127.0.0.1".into(),
            port: 3389,
            username: "user".into(),
            tls: true,
            ssh_host_id: Some("ssh".into()),
            keychain_id: Some(key.into()),
            resolution: "1600x900".into(),
            preferences: Preferences {
                sound: true,
                ..Default::default()
            },
        };
        assert_eq!(
            save_profile(&db, profile("key")),
            Err("SSH_CREDENTIAL_MISSING")
        );
        let mut collision = profile("pw");
        collision.id = "ssh".into();
        assert_eq!(save_profile(&db, collision), Err("DESKTOP_INVALID"));
        let mut linked = profile("pw");
        linked.username.clear();
        save_profile(&db, linked).unwrap();
        let mut stale = profile("pw");
        stale.username = "old".into();
        assert_eq!(save_profile(&db, stale), Err("CREDENTIAL_ACCOUNT_CHANGED"));
        assert_eq!(
            db.query_row(
                "SELECT username FROM connections WHERE id='id'",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            ""
        );
        assert_eq!(list_profiles(&db).unwrap()[0].username, "user");
        db.execute("UPDATE keychains SET username='new' WHERE id='pw'", [])
            .unwrap();
        assert_eq!(list_profiles(&db).unwrap()[0].username, "new");
        let mut invalid_tunnel = profile("pw");
        invalid_tunnel.ssh_host_id = Some("id".into());
        assert_eq!(save_profile(&db, invalid_tunnel), Err("VNC_SSH"));
        db.execute("UPDATE connections SET host_id='h-ssh', host_override='127.0.0.1', label='Work' WHERE id='id'",[]).unwrap();
        let mut saved = list_profiles(&db).unwrap().pop().unwrap();
        assert_eq!(saved.ssh_host_id.as_deref(), Some("ssh"));
        assert_eq!(saved.keychain_id.as_deref(), Some("pw"));
        assert!(db
            .execute("DELETE FROM keychains WHERE id='pw'", [])
            .is_err());
        assert!(saved.preferences.sound);
        saved.port = 3390;
        save_profile(&db, saved).unwrap();
        let parent: (String, String) = db
            .query_row(
                "SELECT name,address FROM host_records WHERE id='h-ssh'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(parent, ("Bastion".into(), "bastion.test".into()));
        let profiles = list_profiles(&db).unwrap();
        assert_eq!(profiles.len(), 1);
        assert_eq!(profiles[0].port, 3390);
        assert!(db
            .execute("DELETE FROM connections WHERE id='ssh'", [])
            .is_err());
        db.execute("DELETE FROM connections WHERE id='id'", [])
            .unwrap();
        db.execute("DELETE FROM connections WHERE id='ssh'", [])
            .unwrap();
    }
}
