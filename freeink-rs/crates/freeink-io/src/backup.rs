//! A copy of the whole library once a day, for when it is damaged or something was deleted.

use crate::{IoError, LoadedLibrary, NotebookStore};
use freeink_core::{check_pdfs, validate_page, Note};
use rusqlite::ErrorCode;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Copies hold the PDFs, too, so more of them could fill the disk.
const KEPT: usize = 3;

/// The library as it was opened.
pub struct OpenedLibrary {
    pub store: NotebookStore,
    pub library: LoadedLibrary,
    /// The copy that had to replace a damaged library, and where that one is now.
    pub replaced: Option<(PathBuf, PathBuf)>,
}

fn folder(library: &Path) -> PathBuf {
    library.with_file_name("backups")
}

/// The copies of a library, newest first.
pub fn backups(library: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder(library)).into_iter().flatten();
    let mut copies: Vec<_> = files.flatten().map(|f| f.path()).collect();
    copies.retain(|p| p.extension().is_some_and(|e| e == "db"));
    copies.sort();
    copies.reverse();
    copies
}

/// Copy a library that may be in use, unless there is a copy of today.
pub fn back_up_daily(library: &Path) -> Result<(), IoError> {
    let store = NotebookStore::open_read_only(library)?;
    let folder = folder(library);
    let copy = folder.join(format!("freeink-{}.db", store.today()?));
    if copy.exists() {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    let unfinished = folder.join("unfinished.tmp");
    let _ = fs::remove_file(&unfinished);
    // This reads everything, so a damaged library never replaces a good copy.
    store.copy_to(&unfinished)?;
    let file = fs::OpenOptions::new().write(true).open(&unfinished)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&unfinished, copy)?;
    for old in backups(library).iter().skip(KEPT) {
        fs::remove_file(old)?;
    }
    Ok(())
}

/// Open a library. The newest copy replaces a damaged one, which is kept.
pub fn open_library(path: &Path) -> Result<OpenedLibrary, IoError> {
    let open = |replaced| {
        let store = NotebookStore::open_path(path)?;
        let library = store.load_all()?;
        Ok(OpenedLibrary {
            store,
            library,
            replaced,
        })
    };
    let error = match open(None) {
        Err(e) if is_damaged(&e) => e,
        opened => return opened,
    };
    let Some(copy) = backups(path).into_iter().next() else {
        return Err(error);
    };
    // Complete before the damaged one moves: without a library the app would begin a new one.
    let new = path.with_extension("new");
    fs::copy(&copy, &new)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let damaged = path.with_file_name(format!(
        "damaged-{}.db",
        now.map(|d| d.as_secs()).unwrap_or(0)
    ));
    // The other two files belong to the damaged one, and may hold its last notes.
    for end in ["-wal", "-shm", ""] {
        let with_end = |p: &Path| PathBuf::from(format!("{}{end}", p.display()));
        if with_end(path).exists() {
            fs::rename(with_end(path), with_end(&damaged))?;
        }
    }
    fs::rename(&new, path)?;
    open(Some((copy, damaged)))
}

fn is_damaged(error: &IoError) -> bool {
    let IoError::Sqlite(e) = error else {
        return false;
    };
    let damaged = [ErrorCode::DatabaseCorrupt, ErrorCode::NotADatabase];
    e.sqlite_error_code().is_some_and(|c| damaged.contains(&c))
}

/// The notes in a copy, with their PDFs.
pub fn load_backup(path: &Path) -> Result<Vec<Note>, IoError> {
    let store = NotebookStore::open_read_only(path)?;
    let mut notes = Vec::new();
    for (mut note, _) in store.load_all()?.notes {
        store.load_pdfs(&mut note)?;
        check_pdfs(&note)?;
        for page in &note.pages {
            validate_page(&serde_json::to_value(page)?)?;
        }
        notes.push(note);
    }
    if notes.is_empty() {
        return Err(IoError::Invalid("Backup contains no notes".into()));
    }
    Ok(notes)
}
