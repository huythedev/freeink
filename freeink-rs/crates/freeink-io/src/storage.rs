use crate::backup::report_damage;
use crate::{store, IoError};
use directories::{BaseDirs, ProjectDirs};
use freeink_core::{ErasureMask, Item, Note, Page, PageTemplate};
use rayon::prelude::*;
use rusqlite::{
    params, Connection, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use uuid::Uuid;

const LIBRARY: &str = "freeink.db";

#[derive(Debug)]
pub struct LoadedLibrary {
    pub notes: Vec<(Note, Option<PathBuf>)>,
    pub current_id: Option<String>,
    /// Rows that could not be read. They stay in the database.
    pub skipped: usize,
}

/// SQLite store in WAL mode. Each save of a note is one transaction, but writes only the pages that
/// changed: a full notebook has more than 100 MB of ink. Pages keep the JSON of `.freeink` files.
pub struct NotebookStore {
    conn: Connection,
    /// The pages of each note as they are on the disk. They share their items with the note.
    on_disk: RefCell<HashMap<String, Vec<Page>>>,
}

/// The pages without their PDFs, which would stay in memory.
fn without_pdfs(pages: &[Page]) -> Vec<Page> {
    let mut pages = pages.to_vec();
    for pdf in pages.iter_mut().filter_map(|p| p.pdf.as_mut()) {
        pdf.data = None;
    }
    pages
}

/// Up to 1.5.0 a picture could lose its place and size while it was resized, and up to 1.5.1 its
/// eraser marks. They were saved as `null`, which keeps the whole note from opening. Nobody could see such an item or eraser mark any
/// more, so only that is left out.
fn without_lost_items(json: &str) -> serde_json::Result<Page> {
    let mut page: Value = serde_json::from_str(json)?;
    if let Some(items) = page.get_mut("items").and_then(Value::as_array_mut) {
        items.retain_mut(|item| {
            if let Some(marks) = item.get_mut("erasures").and_then(Value::as_array_mut) {
                marks.retain(|mark| !is_lost::<ErasureMask>(mark));
            }
            !is_lost::<Item>(item)
        });
    }
    serde_json::from_value(page)
}

/// Whether lost numbers are all that keeps this from being read. An item that only a newer version
/// knows is not lost.
fn is_lost<T: DeserializeOwned>(json: &Value) -> bool {
    fn fill(json: &mut Value) {
        match json {
            Value::Null => *json = 0.into(),
            Value::Array(list) => list.iter_mut().for_each(fill),
            Value::Object(fields) => fields.values_mut().for_each(fill),
            _ => {}
        }
    }
    let mut filled = json.clone();
    fill(&mut filled);
    T::deserialize(json).is_err() && T::deserialize(filled).is_ok()
}

/// The value of a row, or `None` if it is damaged.
fn readable<T>(row: rusqlite::Result<T>) -> Result<Option<T>, IoError> {
    match row {
        Ok(row) => Ok(Some(row)),
        Err(
            rusqlite::Error::InvalidColumnType(..) | rusqlite::Error::FromSqlConversionFailure(..),
        ) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

impl NotebookStore {
    pub fn default_dir() -> Result<PathBuf, IoError> {
        let dir = if store::from_store() {
            BaseDirs::new().map(|dirs| dirs.home_dir().join(store::FOLDER))
        } else {
            Self::installed_dir()
        };
        let dir = dir.ok_or_else(|| {
            IoError::Invalid("Could not determine local app data directory".into())
        })?;
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    /// Where every FreeInk but the one from the Microsoft Store keeps the notes.
    fn installed_dir() -> Option<PathBuf> {
        let dirs = ProjectDirs::from("org", "freeink", "FreeInk")?;
        Some(dirs.data_local_dir().to_path_buf())
    }

    /// The file with the notes of this user.
    pub fn default_path() -> Result<PathBuf, IoError> {
        Ok(Self::default_dir()?.join(LIBRARY))
    }

    /// The same of a FreeInk that was installed without the Microsoft Store.
    pub fn installed_path() -> Option<PathBuf> {
        Some(Self::installed_dir()?.join(LIBRARY))
    }

    pub fn open_path(path: impl AsRef<Path>) -> Result<Self, IoError> {
        Self::init(Self::connect(path)?)
    }

    /// For what works on the library beside its store.
    pub fn connect(path: impl AsRef<Path>) -> Result<Connection, IoError> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // A power cut must not take back what the app called saved. macOS needs the second one.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "fullfsync", true)?;
        Ok(conn)
    }

    pub fn open_in_memory() -> Result<Self, IoError> {
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    /// For copies, and to copy a library that is in use.
    pub(crate) fn open_read_only(path: &Path) -> Result<Self, IoError> {
        Ok(Self {
            conn: Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?,
            on_disk: RefCell::default(),
        })
    }

    /// The file of this store, unless it is only in memory.
    pub fn path(&self) -> Option<PathBuf> {
        let path = self.conn.path().filter(|p| !p.is_empty());
        path.map(PathBuf::from)
    }

    /// Today in the time zone of the user, such as `2026-12-23`.
    pub(crate) fn today(&self) -> Result<String, IoError> {
        let today = "SELECT date('now', 'localtime')";
        Ok(self.conn.query_row(today, [], |row| row.get(0))?)
    }

    /// Read the whole file, also the PDFs that `load_all` leaves out.
    pub(crate) fn is_intact(&self) -> bool {
        let check = "PRAGMA quick_check(1)";
        let answer = self.conn.query_row(check, [], |r| r.get::<_, String>(0));
        answer.is_ok_and(|answer| answer == "ok")
    }

    pub(crate) fn copy_to(&self, path: &Path) -> Result<(), IoError> {
        self.conn
            .execute("VACUUM INTO ?1", [path.to_string_lossy()])?;
        Ok(())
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
            CREATE TABLE IF NOT EXISTS pages (
                note_id TEXT NOT NULL,
                n INTEGER NOT NULL,
                json TEXT NOT NULL,
                PRIMARY KEY (note_id, n)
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
        Ok(Self {
            conn,
            on_disk: RefCell::default(),
        })
    }

    /// Every note with its pages, but without PDFs.
    pub fn load_all(&self) -> Result<LoadedLibrary, IoError> {
        let mut library = self.list()?;
        for (mut note, link) in std::mem::take(&mut library.notes) {
            if self.load_pages(&mut note)? {
                library.notes.push((note, link));
            } else {
                library.skipped += 1;
            }
        }
        Ok(library)
    }

    /// Every note, closed: a library of handwriting is much larger than the note in use.
    /// One without a readable first page has no pages.
    pub fn list(&self) -> Result<LoadedLibrary, IoError> {
        self.list_some(|_| true)
    }

    /// Those of them whose id is `wanted`.
    pub fn list_some(&self, wanted: impl Fn(&str) -> bool) -> Result<LoadedLibrary, IoError> {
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
            let Some((id, json, linked)) = readable(row)? else {
                skipped += 1;
                continue;
            };
            if !wanted(&id) {
                continue;
            }
            let Ok(mut note) = serde_json::from_str::<Note>(&json) else {
                skipped += 1;
                continue;
            };
            // Up to 1.2 the pages were in the note itself. The next save moves them out.
            let summary = if note.pages.is_empty() {
                self.summary(&id)?.unwrap_or_default()
            } else {
                note.summary()
            };
            // The row id is the key every save and delete uses.
            note.id = Some(id);
            self.close_note(&mut note);
            note.closed = Some(summary);
            notes.push((note, linked.map(PathBuf::from)));
        }
        Ok(LoadedLibrary {
            notes,
            current_id: self.get_meta("current_note_id")?,
            skipped,
        })
    }

    /// `None` if there is no first page, or it is damaged.
    fn summary(&self, note_id: &str) -> Result<Option<(usize, PageTemplate)>, IoError> {
        #[derive(Deserialize)]
        struct Paper {
            #[serde(default)]
            template: PageTemplate,
        }
        let mut stmt = self.conn.prepare_cached(
            "SELECT json, (SELECT count(*) FROM pages WHERE note_id = ?1)
             FROM pages WHERE note_id = ?1 ORDER BY n LIMIT 1",
        )?;
        let read = |row: &Row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?));
        let first = readable(stmt.query_row([note_id], read).optional())?.flatten();
        Ok(first.and_then(|(json, count)| {
            let paper: Paper = serde_json::from_str(&json).ok()?;
            Some((count as usize, paper.template))
        }))
    }

    /// Open a closed note. Returns false if one of its pages is damaged.
    fn load_pages(&self, note: &mut Note) -> Result<bool, IoError> {
        if !note.pages.is_empty() {
            return Ok(true);
        }
        let id = note.id.clone().unwrap_or_default();
        let mut stmt = self
            .conn
            .prepare_cached("SELECT json FROM pages WHERE note_id = ?1 ORDER BY n")?;
        let rows = stmt.query_map([&id], |row| row.get::<_, String>(0))?;
        let read = |json: Option<String>| {
            let json = json?;
            let page = serde_json::from_str(&json);
            page.or_else(|_| without_lost_items(&json)).ok()
        };
        let (done, pages) = std::sync::mpsc::channel();
        // Read each page while the next one comes from the disk, and drop its text at once: that
        // of a full notebook takes as much memory as its ink.
        rayon::in_place_scope(|cores| {
            for (n, row) in rows.enumerate() {
                let (json, done) = (readable(row)?, done.clone());
                cores.spawn(move |_| drop(done.send((n, read(json)))));
            }
            Ok::<_, IoError>(())
        })?;
        drop(done);
        let pages: BTreeMap<usize, Option<Page>> = pages.into_iter().collect();
        let Some(pages) = pages.into_values().collect::<Option<Vec<_>>>() else {
            return Ok(false);
        };
        let moved_out = !pages.is_empty();
        note.pages = if moved_out {
            pages
        } else {
            let whole = "SELECT json FROM notes WHERE id = ?1";
            let json = self.conn.query_row(whole, [&id], |row| row.get(0));
            let json: Option<String> = readable(json)?;
            let whole = json.and_then(|json| serde_json::from_str::<Note>(&json).ok());
            whole.map_or_else(Vec::new, |whole| whole.pages)
        };
        if note.pages.is_empty() {
            return Ok(false);
        }
        note.closed = None;
        note.ensure_item_ids(|| Uuid::new_v4().to_string());
        if moved_out {
            self.now_on_disk(note);
        }
        Ok(true)
    }

    /// Read what a closed note leaves on the disk: its pages and PDFs.
    pub fn open_note(&self, note: &mut Note) -> Result<(), IoError> {
        let pages = self.need_pages(note);
        let read = pages.and_then(|()| self.load_files(note));
        read.map_err(|e| self.report_damage(e))
    }

    fn need_pages(&self, note: &mut Note) -> Result<(), IoError> {
        if self.load_pages(note)? {
            return Ok(());
        }
        Err(IoError::Damaged(
            "This note is damaged. It stays untouched in the library.",
        ))
    }

    fn report_damage(&self, error: IoError) -> IoError {
        match self.path() {
            Some(path) => report_damage(&path, error),
            None => error,
        }
    }

    /// Free the memory of a saved note.
    pub fn close_note(&self, note: &mut Note) {
        note.closed = Some(note.summary());
        note.pages = Vec::new();
        if let Some(word) = &mut note.word {
            word.data = None;
        }
        if let Some(id) = &note.id {
            self.on_disk.borrow_mut().remove(id);
        }
    }

    pub fn save_note(&self, note: &Note, linked_path: Option<&Path>) -> Result<(), IoError> {
        let saved = if note.pages.is_empty() {
            self.save_closed(note, linked_path)
        } else {
            self.write_note(note, linked_path)
        };
        saved.map_err(|e| self.report_damage(e))
    }

    /// Save the new name or file of a closed note. Its pages stay as they are, even damaged ones,
    /// unless they still have to move out of the note.
    fn save_closed(&self, note: &Note, linked_path: Option<&Path>) -> Result<(), IoError> {
        let moved_out = "SELECT EXISTS (SELECT 1 FROM pages WHERE note_id = ?1)";
        if self.conn.query_row(moved_out, [&note.id], |r| r.get(0))? {
            return self.write_row(note, linked_path);
        }
        let mut open = note.clone();
        if !self.load_pages(&mut open)? {
            return self.write_row(note, linked_path);
        }
        let saved = self.write_note(&open, linked_path);
        self.close_note(&mut open);
        saved
    }

    fn write_note(&self, note: &Note, linked_path: Option<&Path>) -> Result<(), IoError> {
        let id = note
            .id
            .as_deref()
            .ok_or_else(|| IoError::Invalid("Note is missing an id".into()))?;
        // It reads before it writes. If another connection wrote in between, it could only fail.
        let tx = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        // Files are big, so each is written once, not at every save. One that changes gets a new id.
        let mut stale = self.file_ids(id)?;
        let stored = stale.clone();
        for (file, _) in note.file_ids() {
            stale.remove(file);
        }
        for file in stale {
            tx.execute(
                "DELETE FROM pdfs WHERE note_id = ?1 AND id = ?2",
                params![id, file],
            )?;
        }
        for (file, data) in note.files() {
            if !stored.contains(&file) {
                tx.execute(
                    "INSERT INTO pdfs (note_id, id, data) VALUES (?1, ?2, ?3)",
                    params![id, file, *data],
                )?;
            }
        }
        // If this save fails, the next one writes every page.
        let before = self.on_disk.borrow_mut().remove(id).unwrap_or_default();
        let same = |(old, new): &(&Page, &Page)| old.id == new.id && old.same_content(new);
        // Pages behind a new or deleted one only move. Their text may be 100 MB.
        let start = before.iter().zip(&note.pages).take_while(same).count();
        let most = before.len().min(note.pages.len()) - start;
        let ends = before.iter().rev().zip(note.pages.iter().rev());
        let moved = ends.take(most).take_while(same).count();
        let (old_end, new_end) = (before.len() - moved, note.pages.len() - moved);
        if moved > 0 && old_end != new_end {
            tx.execute(
                "DELETE FROM pages WHERE note_id = ?1 AND n >= ?2 AND n < ?3",
                params![id, new_end as i64, old_end as i64],
            )?;
            // In two steps: no two rows may have one number, not even for a moment.
            tx.execute(
                "UPDATE pages SET n = -1 - n WHERE note_id = ?1 AND n >= ?2",
                params![id, old_end as i64],
            )?;
            tx.execute(
                "UPDATE pages SET n = ?2 - 1 - n WHERE note_id = ?1 AND n < 0",
                params![id, new_end as i64 - old_end as i64],
            )?;
        }
        let before = &before[..old_end];
        let mut changed: Vec<_> = note.pages[..new_end].iter().enumerate().collect();
        changed.retain(|(n, page)| !before.get(*n).is_some_and(|old| same(&(old, page))));
        // On all cores, but only some at a time: the text of a long note may be 100 MB.
        for some in changed.chunks(16) {
            let texts = some.par_iter().map(|(_, page)| serde_json::to_string(page));
            let texts = texts.collect::<Result<Vec<_>, _>>()?;
            for ((n, _), json) in some.iter().zip(texts) {
                tx.execute(
                    "INSERT OR REPLACE INTO pages (note_id, n, json) VALUES (?1, ?2, ?3)",
                    params![id, *n as i64, json],
                )?;
            }
        }
        tx.execute(
            "DELETE FROM pages WHERE note_id = ?1 AND n >= ?2",
            params![id, note.pages.len() as i64],
        )?;
        self.write_row(note, linked_path)?;
        tx.commit()?;
        self.now_on_disk(note);
        Ok(())
    }

    /// The library has this note as it is here. What is saved next is only what changes from now on.
    pub fn now_on_disk(&self, note: &Note) {
        let id = note.id.clone().unwrap_or_default();
        let pages = without_pdfs(&note.pages);
        self.on_disk.borrow_mut().insert(id, pages);
    }

    /// Everything about a note but its pages.
    fn write_row(&self, note: &Note, linked_path: Option<&Path>) -> Result<(), IoError> {
        let json = serde_json::to_string(&Note {
            id: note.id.clone(),
            title: note.title.clone(),
            created: note.created,
            modified: note.modified,
            pages: Vec::new(),
            word: note.word.clone(),
            closed: None,
        })?;
        let linked = linked_path.and_then(|p| p.to_str());
        self.conn.execute(
            "INSERT INTO notes (id, title, created, modified, json, linked_path)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                title = excluded.title,
                modified = excluded.modified,
                json = excluded.json,
                linked_path = excluded.linked_path",
            params![
                note.id,
                note.title,
                note.created,
                note.modified,
                json,
                linked
            ],
        )?;
        Ok(())
    }

    fn file_ids(&self, note_id: &str) -> Result<BTreeSet<String>, IoError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id FROM pdfs WHERE note_id = ?1")?;
        let ids = stmt.query_map([note_id], |row| row.get(0))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// Read the PDFs and the Word file of a note with pages from `load_all`.
    pub fn load_files(&self, note: &mut Note) -> Result<(), IoError> {
        if note.file_ids().all(|(_, data)| data.is_some()) {
            return Ok(());
        }
        let mut files = note.files();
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
        note.set_files(&files);
        Ok(())
    }

    pub fn delete_note(&self, id: &str) -> Result<(), IoError> {
        let tx = self.conn.unchecked_transaction()?;
        self.on_disk.borrow_mut().remove(id);
        tx.execute("DELETE FROM pdfs WHERE note_id = ?1", params![id])?;
        tx.execute("DELETE FROM pages WHERE note_id = ?1", params![id])?;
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
