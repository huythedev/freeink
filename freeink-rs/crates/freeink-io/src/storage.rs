use crate::IoError;
use directories::ProjectDirs;
use freeink_core::Note;
use rusqlite::{params, Connection, OptionalExtension};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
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
    pub fn default_dir() -> Result<PathBuf, IoError> {
        let dirs = ProjectDirs::from("org", "freeink", "FreeInk").ok_or_else(|| {
            IoError::Invalid("Could not determine local app data directory".into())
        })?;
        std::fs::create_dir_all(dirs.data_local_dir())?;
        Ok(dirs.data_local_dir().to_path_buf())
    }

    pub fn open_default() -> Result<Self, IoError> {
        Self::open_path(Self::default_dir()?.join("freeink.db"))
    }

    pub fn open_path(path: impl AsRef<Path>) -> Result<Self, IoError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // A power cut must not take back what the app called saved. macOS needs the second one.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "fullfsync", true)?;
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
            CREATE TABLE IF NOT EXISTS pdfs (
                note_id TEXT NOT NULL,
                id TEXT NOT NULL,
                data BLOB NOT NULL,
                PRIMARY KEY (note_id, id)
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
        let tx = self.conn.unchecked_transaction()?;
        // PDFs are big and never change, so each is written once, not at every save.
        let mut stale = self.pdf_ids(id)?;
        let on_disk = stale.clone();
        for pdf in note.pages.iter().filter_map(|p| p.pdf.as_ref()) {
            stale.remove(&pdf.file);
        }
        for file in stale {
            tx.execute(
                "DELETE FROM pdfs WHERE note_id = ?1 AND id = ?2",
                params![id, file],
            )?;
        }
        for (file, data) in note.pdf_files() {
            if !on_disk.contains(&file) {
                tx.execute(
                    "INSERT INTO pdfs (note_id, id, data) VALUES (?1, ?2, ?3)",
                    params![id, file, *data],
                )?;
            }
        }
        tx.execute(
            "INSERT INTO notes (id, title, created, modified, json, linked_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                modified = excluded.modified,
                json = excluded.json,
                linked_path = excluded.linked_path",
            params![id, note.title, note.created, note.modified, json, linked],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn pdf_ids(&self, note_id: &str) -> Result<BTreeSet<String>, IoError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM pdfs WHERE note_id = ?1")?;
        let ids = stmt.query_map([note_id], |row| row.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// `load_all` leaves PDFs out to save memory. Read those of one note.
    pub fn load_pdfs(&self, note: &mut Note) -> Result<(), IoError> {
        let mut pdfs = note.pages.iter().filter_map(|p| p.pdf.as_ref());
        if pdfs.all(|pdf| pdf.data.is_some()) {
            return Ok(());
        }
        let mut files = note.pdf_files();
        let mut stmt = self
            .conn
            .prepare("SELECT id, data FROM pdfs WHERE note_id = ?1")?;
        let rows = stmt.query_map([&note.id], |row| {
            Ok((row.get(0)?, Arc::new(row.get::<_, Vec<u8>>(1)?)))
        })?;
        for row in rows {
            let (id, data): (String, _) = row?;
            files.entry(id).or_insert(data);
        }
        note.set_pdf_files(&files);
        Ok(())
    }

    pub fn delete_note(&self, id: &str) -> Result<(), IoError> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM pdfs WHERE note_id = ?1", params![id])?;
        tx.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
        tx.commit()?;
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
