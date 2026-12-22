use crate::IoError;
use directories::ProjectDirs;
use freeink_core::Note;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug)]
pub struct LoadedLibrary {
    pub notes: Vec<(Note, Option<PathBuf>)>,
    pub current_id: Option<String>,
    /// Rows that could not be read. They stay in the database.
    pub skipped: usize,
}

/// Per-note atomic SQLite store running in WAL mode.
/// Preserves exact `.freeink` v2 JSON per row for zero-loss interoperability.
pub struct NotebookStore {
    conn: Connection,
}

impl NotebookStore {
    pub fn open_default() -> Result<Self, IoError> {
        let dirs = ProjectDirs::from("org", "freeink", "FreeInk").ok_or_else(|| {
            IoError::Invalid("Could not determine local app data directory".into())
        })?;
        let data_dir = dirs.data_local_dir();
        std::fs::create_dir_all(data_dir)?;
        Self::open_path(data_dir.join("freeink.db"))
    }

    pub fn open_path(path: impl AsRef<Path>) -> Result<Self, IoError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self, IoError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self, IoError> {
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                created INTEGER NOT NULL,
                modified INTEGER NOT NULL,
                json TEXT NOT NULL,
                linked_path TEXT
            );
            CREATE TABLE IF NOT EXISTS meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );",
        )?;
        Ok(Self { conn })
    }

    pub fn load_all(&self) -> Result<LoadedLibrary, IoError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, json, linked_path FROM notes ORDER BY modified DESC")?;
        let rows = stmt.query_map([], |row| {
            let id: String = row.get(0)?;
            let json: String = row.get(1)?;
            let linked: Option<String> = row.get(2)?;
            Ok((id, json, linked))
        })?;
        let mut notes = Vec::new();
        let mut skipped = 0;
        for row in rows {
            let (id, json, linked) = match row {
                Ok(row) => row,
                Err(
                    rusqlite::Error::InvalidColumnType(..)
                    | rusqlite::Error::FromSqlConversionFailure(..),
                ) => {
                    skipped += 1;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            match serde_json::from_str::<Note>(&json) {
                Ok(mut note) if !note.pages.is_empty() => {
                    // The row id is the key every save and delete uses.
                    note.id = Some(id);
                    note.ensure_item_ids(|| Uuid::new_v4().to_string());
                    notes.push((note, linked.map(PathBuf::from)));
                }
                _ => skipped += 1,
            }
        }
        Ok(LoadedLibrary {
            notes,
            current_id: self.get_meta("current_note_id")?,
            skipped,
        })
    }

    pub fn save_note(&self, note: &Note, linked_path: Option<&Path>) -> Result<(), IoError> {
        let id = note
            .id
            .as_deref()
            .ok_or_else(|| IoError::Invalid("Note is missing an id".into()))?;
        let json = serde_json::to_string(note)?;
        let linked = linked_path.and_then(|p| p.to_str());
        self.conn.execute(
            "INSERT INTO notes (id, title, created, modified, json, linked_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                modified = excluded.modified,
                json = excluded.json,
                linked_path = excluded.linked_path",
            params![id, note.title, note.created, note.modified, json, linked],
        )?;
        Ok(())
    }

    pub fn delete_note(&self, id: &str) -> Result<(), IoError> {
        self.conn
            .execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>, IoError> {
        let val = self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        Ok(val)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<(), IoError> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}
