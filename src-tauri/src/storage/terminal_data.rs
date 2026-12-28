use super::{blocking, Result, DB_ERROR};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::AppHandle;

pub(super) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS terminal_snippets (
    id TEXT PRIMARY KEY, name TEXT NOT NULL, command TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS terminal_history (
    id INTEGER PRIMARY KEY, host_name TEXT NOT NULL, host_id TEXT, command TEXT NOT NULL,
    entered_at INTEGER NOT NULL DEFAULT (unixepoch())
);";
const HISTORY_LIMIT: u32 = 1000;
const SNIPPET_LIMIT: u32 = 200;
const INVALID: &str = "TERMINAL_COMMAND_INVALID";

#[derive(Deserialize, Serialize)]
pub(crate) struct Snippet {
    id: String,
    name: String,
    command: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HistoryEntry {
    id: i64,
    host_name: String,
    host_id: Option<String>,
    command: String,
    entered_at: i64,
}

fn valid_command(command: &str) -> bool {
    !command.trim().is_empty()
        && command.len() <= 4096
        && !command
            .chars()
            .any(|ch| ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}'))
}

fn snippets(db: &Connection) -> Result<Vec<Snippet>> {
    let mut stmt = db
        .prepare("SELECT id, name, command FROM terminal_snippets ORDER BY name COLLATE NOCASE, id")
        .map_err(|_| DB_ERROR)?;
    let rows = stmt
        .query_map([], |row| {
            Ok(Snippet {
                id: row.get(0)?,
                name: row.get(1)?,
                command: row.get(2)?,
            })
        })
        .map_err(|_| DB_ERROR)?;
    rows.collect::<rusqlite::Result<_>>().map_err(|_| DB_ERROR)
}

#[tauri::command]
pub(crate) async fn list_terminal_snippets(
    app: AppHandle,
) -> std::result::Result<Vec<Snippet>, String> {
    blocking(app, |storage| snippets(&storage.db)).await
}

#[tauri::command]
pub(crate) async fn save_terminal_snippet(
    app: AppHandle,
    mut snippet: Snippet,
) -> std::result::Result<Vec<Snippet>, String> {
    blocking(app, move |storage| {
        snippet.name = snippet.name.trim().to_owned();
        if snippet.id.is_empty()
            || snippet.id.len() > 64
            || snippet.name.is_empty()
            || snippet.name.chars().count() > 80
            || snippet.name.chars().any(char::is_control)
            || !valid_command(&snippet.command)
        {
            return Err(INVALID);
        }
        let saved = storage
            .db
            .execute(
                "INSERT INTO terminal_snippets (id, name, command)
             SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM terminal_snippets WHERE id = ?1)
                 OR (SELECT count(*) FROM terminal_snippets) < ?4
             ON CONFLICT (id) DO UPDATE SET name = excluded.name, command = excluded.command",
                params![snippet.id, snippet.name, snippet.command, SNIPPET_LIMIT],
            )
            .map_err(|_| DB_ERROR)?;
        if saved == 0 {
            return Err("TERMINAL_SNIPPET_LIMIT");
        }
        snippets(&storage.db)
    })
    .await
}

#[tauri::command]
pub(crate) async fn remove_terminal_snippet(
    app: AppHandle,
    id: String,
) -> std::result::Result<Vec<Snippet>, String> {
    blocking(app, move |storage| {
        storage
            .db
            .execute("DELETE FROM terminal_snippets WHERE id = ?1", [id])
            .map_err(|_| DB_ERROR)?;
        snippets(&storage.db)
    })
    .await
}

fn history(db: &Connection) -> Result<Vec<HistoryEntry>> {
    let mut stmt = db
        .prepare("SELECT id, host_name, command, entered_at, host_id FROM terminal_history ORDER BY id DESC LIMIT ?1")
        .map_err(|_| DB_ERROR)?;
    let rows = stmt
        .query_map([HISTORY_LIMIT], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                host_name: row.get(1)?,
                host_id: row.get(4)?,
                command: row.get(2)?,
                entered_at: row.get(3)?,
            })
        })
        .map_err(|_| DB_ERROR)?;
    rows.collect::<rusqlite::Result<_>>().map_err(|_| DB_ERROR)
}

#[tauri::command]
pub(crate) async fn list_terminal_history(
    app: AppHandle,
) -> std::result::Result<Vec<HistoryEntry>, String> {
    blocking(app, |storage| history(&storage.db)).await
}

#[tauri::command]
pub(crate) async fn remember_terminal_command(
    app: AppHandle,
    connection_id: String,
    command: String,
) -> std::result::Result<(), String> {
    if !valid_command(&command)
        || command.starts_with(' ')
        || crate::terminal_context::redact(&command) != command
    {
        return Ok(());
    }
    blocking(app, move |storage| {
        remember(&mut storage.db, &connection_id, &command)
    })
    .await
}

fn remember(db: &mut Connection, connection_id: &str, command: &str) -> Result<()> {
    let tx = db.transaction().map_err(|_| DB_ERROR)?;
    tx.execute(
            "INSERT INTO terminal_history (host_name, command, host_id)
             SELECT h.name, ?2, c.id FROM connections c JOIN host_records h ON h.id = c.host_id WHERE c.id = ?1",
            params![connection_id, command],
        )
        .map_err(|_| DB_ERROR)?;
    tx.execute(
        "DELETE FROM terminal_history WHERE id <= (
                 SELECT id FROM terminal_history ORDER BY id DESC LIMIT 1 OFFSET ?1
             )",
        [HISTORY_LIMIT],
    )
    .map_err(|_| DB_ERROR)?;
    tx.commit().map_err(|_| DB_ERROR)
}

#[tauri::command]
pub(crate) async fn clear_terminal_history(app: AppHandle) -> std::result::Result<(), String> {
    blocking(app, |storage| {
        storage
            .db
            .execute("DELETE FROM terminal_history", [])
            .map_err(|_| DB_ERROR)?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::open_db;

    #[test]
    fn fresh_and_previously_broken_v14_databases_record_commands() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("storage.db");
        let mut db = open_db(&path).unwrap();
        db.execute_batch(
            "INSERT INTO host_records(id,name,address) VALUES('h','Host','test');
            INSERT INTO connections(id,host_id,protocol,port) VALUES('c','h','ssh',22);",
        )
        .unwrap();
        remember(&mut db, "c", "pwd").unwrap();
        assert_eq!(history(&db).unwrap()[0].host_id.as_deref(), Some("c"));
        db.execute_batch("ALTER TABLE terminal_history DROP COLUMN host_id")
            .unwrap();
        drop(db);
        let mut db = open_db(&path).unwrap();
        remember(&mut db, "c", "whoami").unwrap();
        let entries = history(&db).unwrap();
        assert_eq!(entries[0].host_id.as_deref(), Some("c"));
        assert_eq!(entries[1].command, "pwd");
    }

    #[test]
    fn migrates_and_reopens_terminal_data_without_losing_host_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("storage.db");
        let db = Connection::open(&path).unwrap();
        db.execute_batch(crate::storage::SCHEMA).unwrap();
        db.execute_batch(
            "INSERT INTO schema_version VALUES (1, 6);
             INSERT INTO host_groups VALUES ('g', 'Existing group');",
        )
        .unwrap();
        drop(db);
        let db = open_db(&path).unwrap();
        db.execute(
            "INSERT INTO terminal_snippets VALUES ('s', 'Location', 'pwd')",
            [],
        )
        .unwrap();
        db.execute(
            "INSERT INTO terminal_history (host_name, command) VALUES ('Example', 'pwd')",
            [],
        )
        .unwrap();
        drop(db);
        let db = open_db(&path).unwrap();
        assert_eq!(snippets(&db).unwrap()[0].name, "Location");
        assert_eq!(history(&db).unwrap()[0].command, "pwd");
        let name: String = db
            .query_row("SELECT name FROM host_groups WHERE id = 'g'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(name, "Existing group");
    }
}
