//! FreeInk from the Microsoft Store. Windows keeps what such an app writes to AppData in a folder
//! of its own, which goes when the app is uninstalled. Files that are already in AppData it opens
//! where they are, so a library there would be torn from its `-wal`, which holds the last notes.
//! That is why this app has its library outside of AppData, and why it begins with a copy of the
//! library of the FreeInk that was installed without the Store.

use crate::backup::{backups, copy_file, finish, is_good};
use crate::{IoError, NotebookStore};
use std::fs::{self, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};

/// In the folder of the user. Not in Documents, which OneDrive often copies while it is in use.
pub(crate) const FOLDER: &str = "FreeInk Notes";

/// Whether this app runs from its Microsoft Store package. The program is the same everywhere.
pub fn from_store() -> bool {
    #[cfg(windows)]
    {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
        let mut length = 0;
        // SAFETY: without a buffer, Windows only tells how long the name of the package is.
        let answer = unsafe { GetCurrentPackageFullName(&mut length, PWSTR::null()) };
        answer == ERROR_INSUFFICIENT_BUFFER
    }
    #[cfg(not(windows))]
    false
}

/// What there was to copy from the FreeInk that was installed without the Store.
#[derive(Debug, PartialEq)]
pub enum FirstNotes {
    Nothing,
    /// It is open, so its library may change at any time.
    InUse,
    Copied(usize),
}

/// Begin the library `to` with the notes of another FreeInk on this computer, whose library `from`
/// is only read. Does nothing if `to` has begun before.
pub fn copy_first_notes(from: &Path, to: &Path) -> Result<FirstNotes, IoError> {
    let has_begun = |library: &Path| library.exists() || !backups(library).is_empty();
    if has_begun(to) || !has_begun(from) {
        return Ok(FirstNotes::Nothing);
    }
    // Held until the end: the other app does not open meanwhile.
    let lock = OpenOptions::new()
        .write(true)
        .open(from.with_file_name("freeink.lock"));
    if let Ok(Err(TryLockError::WouldBlock)) = lock.as_ref().map(fs::File::try_lock) {
        return Ok(FirstNotes::InUse);
    }
    let folder = to.with_file_name("first-notes.tmp");
    let _ = fs::remove_dir_all(&folder); // of a start that did not get to its end
    let copied = copy_through(&folder, from, to);
    let _ = fs::remove_dir_all(&folder);
    copied
}

fn copy_through(folder: &Path, from: &Path, to: &Path) -> Result<FirstNotes, IoError> {
    fs::create_dir_all(folder)?;
    let copy = folder.join("freeink.db");
    for end in ["", "-wal"] {
        let with_end = |p: &Path| PathBuf::from(format!("{}{end}", p.display()));
        if with_end(from).exists() {
            fs::copy(with_end(from), with_end(&copy))?;
        }
    }
    // This puts the last notes from the `-wal` into the copy.
    let empty = NotebookStore::open_path(&copy).and_then(|store| store.load_all());
    let empty = empty.is_ok_and(|library| library.notes.is_empty() && library.skipped == 0);
    let mut copies = std::iter::once(copy.clone()).chain(backups(from));
    let Some(good) = copies.find(|copy| is_good(copy)) else {
        return if empty {
            Ok(FirstNotes::Nothing)
        } else {
            Err(IoError::Damaged("The library is damaged"))
        };
    };
    let count = NotebookStore::open_read_only(&good)?.list()?.notes.len();
    if good == copy {
        finish(&copy, to)?;
    } else {
        copy_file(&good, to)?;
    }
    Ok(FirstNotes::Copied(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{back_up_daily, open_library};
    use freeink_core::Note;

    #[test]
    fn the_first_notes_are_copied_once_and_whole() {
        let dir = std::env::temp_dir().join(format!("freeink-first-{}", uuid::Uuid::new_v4()));
        let (from, to) = (
            dir.join("installed/freeink.db"),
            dir.join("store/freeink.db"),
        );
        fs::create_dir_all(from.with_file_name("")).unwrap();
        fs::create_dir_all(to.with_file_name("")).unwrap();
        let copy = || copy_first_notes(&from, &to).unwrap();
        assert_eq!(copy(), FirstNotes::Nothing, "no other FreeInk");

        let save = |library: &Path, id: &str| {
            let store = open_library(library).unwrap().store;
            store.save_note(&Note::welcome(id.into(), 1), None).unwrap();
            store
        };
        let other = save(&from, "first");
        back_up_daily(&from).unwrap();
        let lock = fs::File::create(from.with_file_name("freeink.lock")).unwrap();
        lock.try_lock().unwrap();
        assert_eq!(copy(), FirstNotes::InUse);
        assert!(!to.exists());

        // As after the other app was ended by force: its last note is only in the `-wal`.
        lock.unlock().unwrap();
        other
            .save_note(&Note::welcome("last".into(), 2), None)
            .unwrap();
        let files = |end| fs::read(format!("{}{end}", from.display())).unwrap();
        let before = (files(""), files("-wal"));
        assert!(!before.1.is_empty());
        assert_eq!(copy(), FirstNotes::Copied(2));
        assert!((files(""), files("-wal")) == before, "only read");
        assert!(!to.with_file_name("first-notes.tmp").exists());
        assert_eq!(open_library(&to).unwrap().library.notes.len(), 2);

        // From then on, each has its own notes.
        save(&to, "own");
        assert_eq!(copy(), FirstNotes::Nothing);
        assert_eq!(open_library(&to).unwrap().library.notes.len(), 3);

        // A damaged library: its newest good copy has the notes.
        drop(other);
        fs::remove_dir_all(to.with_file_name("")).unwrap();
        fs::create_dir(to.with_file_name("")).unwrap();
        fs::write(&from, "damaged ".repeat(2000)).unwrap();
        assert_eq!(copy(), FirstNotes::Copied(1));
        assert_eq!(open_library(&to).unwrap().library.notes.len(), 1);
        fs::remove_file(&to).unwrap();
        fs::write(&backups(&from)[0], "damaged").unwrap();
        assert!(copy_first_notes(&from, &to).is_err() && !to.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
