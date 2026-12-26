//! A copy of the whole library once a day, for when it is damaged or something was deleted.

use crate::files::good_notes;
use crate::{write_atomic, IoError, LoadedLibrary, NotebookStore};
use freeink_core::Note;
use rusqlite::ErrorCode;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Copies in one folder. They hold the PDFs, too, so the third one goes when all of them together
/// take more than `SPACE`. Two always stay, in case one is damaged.
const KEPT: usize = 3;
const SPACE: u64 = 1_000_000_000;
/// Beside the copies and not among the settings: those are lost with a damaged library.
const SECOND_FOLDER: &str = "second-folder.txt";
const UNFINISHED: &str = "unfinished.tmp";
const RESTORE: &str = "restore-";
/// Tells the next start to check the whole library.
const SUSPECT: &str = "check-library.tmp";
/// How long the start tries again when the library cannot be opened: without it, nothing would be
/// saved until the next start.
const PATIENCE: Duration = Duration::from_secs(3);

/// The library as it was opened.
pub struct OpenedLibrary {
    pub store: NotebookStore,
    pub library: LoadedLibrary,
    /// The day of the copy that had to replace the library, and where the damaged one is now. A lost
    /// one is nowhere.
    pub replaced: Option<(String, Option<PathBuf>)>,
    /// The library was lost, and none of its copies could be used.
    pub lost: bool,
    /// Then this is the second folder, which gets no more copies. It may only be away.
    pub away: Option<PathBuf>,
}

fn folder(library: &Path) -> PathBuf {
    library.with_file_name("backups")
}

/// The copies in a folder, newest first. Files with other names belong to the user.
fn copies(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten();
    let mut copies: Vec<_> = files.flatten().map(|f| f.path()).collect();
    copies.retain(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("freeink-") && name.ends_with(".db") && name.len() == 21
    });
    copies.sort();
    copies.reverse();
    copies
}

/// The day in a name such as `freeink-2026-12-23.db`.
fn day(copy: &Path) -> String {
    let name = copy.file_stem().unwrap_or_default().to_string_lossy();
    name.trim_start_matches("freeink-").into()
}

/// The copies of a library on this computer, newest first.
pub fn backups(library: &Path) -> Vec<PathBuf> {
    copies(&folder(library))
}

/// What the user can know about a folder with copies.
pub struct BackupFolder {
    pub path: PathBuf,
    /// The newest copy and its day.
    pub newest: Option<(PathBuf, String)>,
    pub bytes: u64,
}

/// The folder on this computer, then the second one.
pub fn backup_folders(library: &Path) -> Vec<BackupFolder> {
    let folders = [Some(folder(library)), second_folder(library)];
    let describe = |path: PathBuf| {
        let copies = copies(&path);
        let sizes = copies.iter().filter_map(|c| fs::metadata(c).ok());
        BackupFolder {
            bytes: sizes.map(|m| m.len()).sum(),
            newest: copies.first().map(|c| (c.clone(), day(c))),
            path,
        }
    };
    folders.into_iter().flatten().map(describe).collect()
}

fn second_folder(library: &Path) -> Option<PathBuf> {
    let path = fs::read_to_string(folder(library).join(SECOND_FOLDER)).ok()?;
    Some(PathBuf::from(path))
}

/// Keep copies in a folder inside `parent`, too, such as a USB drive. `None` ends that.
pub fn set_second_folder(library: &Path, parent: Option<&Path>) -> Result<(), IoError> {
    let setting = folder(library).join(SECOND_FOLDER);
    let Some(parent) = parent else {
        fs::remove_file(setting)?;
        return Ok(());
    };
    // A new one: another computer may keep its copies in the same cloud folder.
    let mut own = parent.join("FreeInk backup");
    for n in 2.. {
        if !own.exists() {
            break;
        }
        own = parent.join(format!("FreeInk backup {n}"));
    }
    let text = own
        .to_str()
        .ok_or_else(|| IoError::Invalid("Unsupported folder name".into()))?;
    fs::create_dir_all(&own)?;
    fs::create_dir_all(folder(library))?;
    write_atomic(&setting, text.as_bytes())
}

/// Copy a library that may be in use, unless there is a copy of today.
pub fn back_up_daily(library: &Path) -> Result<(), IoError> {
    copy_today(library).map_err(|error| report_damage(library, error))
}

/// The start reads only the list of notes. Damage that shows later is repaired at the next one.
pub(crate) fn report_damage(library: &Path, error: IoError) -> IoError {
    if !is_damaged(&error) {
        return error;
    }
    let _ = fs::create_dir_all(folder(library));
    let _ = fs::write(folder(library).join(SUSPECT), "");
    IoError::Damaged("The library is damaged. Restart FreeInk to go back to its last good copy.")
}

fn copy_today(library: &Path) -> Result<(), IoError> {
    let store = NotebookStore::open_read_only(library)?;
    let folder = folder(library);
    let copy = folder.join(format!("freeink-{}.db", store.today()?));
    if copy.exists() {
        return Ok(());
    }
    fs::create_dir_all(&folder)?;
    let unfinished = folder.join(UNFINISHED);
    let _ = fs::remove_file(&unfinished);
    // This reads everything, so a damaged library never replaces a good copy.
    store.copy_to(&unfinished)?;
    finish(&unfinished, &copy)?;
    remove_old(&folder, SPACE)
}

/// Bring the newest copy to the second folder, if there is one.
pub fn copy_to_second_folder(library: &Path) -> Result<(), IoError> {
    let newest = backups(library).into_iter().next();
    let (Some(second), Some(newest)) = (second_folder(library), newest) else {
        return Ok(());
    };
    if !second.is_dir() {
        return Err(std::io::Error::other("The folder cannot be reached").into());
    }
    let copy = second.join(newest.file_name().unwrap_or_default());
    if copy.exists() {
        return Ok(());
    }
    copy_file(&newest, &copy)?;
    remove_old(&second, SPACE)
}

fn remove_old(folder: &Path, space: u64) -> Result<(), IoError> {
    let mut bytes = 0;
    for (i, copy) in copies(folder).iter().enumerate() {
        bytes += fs::metadata(copy)?.len();
        if i >= KEPT || (i >= 2 && bytes > space) {
            fs::remove_file(copy)?;
        }
    }
    Ok(())
}

/// Give a file its name only when all of it is on the disk.
pub(crate) fn finish(unfinished: &Path, name: &Path) -> std::io::Result<()> {
    let file = fs::OpenOptions::new().write(true).open(unfinished)?;
    file.sync_all()?;
    drop(file);
    fs::rename(unfinished, name)
}

pub(crate) fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let unfinished = to.with_file_name(UNFINISHED);
    let copied = fs::copy(from, &unfinished).and_then(|_| finish(&unfinished, to));
    if copied.is_err() {
        let _ = fs::remove_file(&unfinished);
    }
    copied
}

/// Open a library. The newest good copy replaces a lost or a damaged one, which is kept.
pub fn open_library(path: &Path) -> Result<OpenedLibrary, IoError> {
    // The computer stopped while a copy took the place of the library.
    let files = fs::read_dir(path.with_file_name("")).into_iter().flatten();
    for file in files.flatten() {
        if let Some(rest) = file.file_name().to_string_lossy().strip_prefix(RESTORE) {
            return restore(path, &file.path(), rest);
        }
    }
    // Gone or empty. Opening it would begin a new library, and delete the `-wal` of the lost one.
    let lost = match fs::metadata(path) {
        Ok(file) => file.len() == 0,
        Err(e) => e.kind() == ErrorKind::NotFound,
    };
    let opened = (!lost).then(|| open(path, None));
    let suspect = folder(path).join(SUSPECT);
    let damaged = match &opened {
        Some(Ok(opened)) => suspect.exists() && !opened.store.is_intact(),
        Some(Err(e)) => is_damaged(e),
        None => true,
    };
    if damaged || matches!(opened, Some(Ok(_))) {
        let _ = fs::remove_file(suspect);
    }
    let or_new = |opened: Option<_>| opened.unwrap_or_else(|| open(path, None));
    if !damaged {
        return or_new(opened);
    }
    let mut copies_everywhere = backups(path);
    copies_everywhere.extend(second_folder(path).iter().flat_map(|f| copies(f)));
    copies_everywhere.sort_by_key(|copy| std::cmp::Reverse(day(copy)));
    let had_copies = !copies_everywhere.is_empty();
    let Some(copy) = copies_everywhere.into_iter().find(|copy| is_good(copy)) else {
        let opened = or_new(opened)?;
        let away = second_folder(path).filter(|_| lost);
        if away.is_some() {
            // It may be on a drive that is not connected. Copies of the new library would push
            // out the old ones there.
            let _ = set_second_folder(path, None);
        }
        return Ok(OpenedLibrary {
            lost: lost && (had_copies || away.is_some()),
            away,
            ..opened
        });
    };
    drop(opened);
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let rest = format!("{}-{}", now.map_or(0, |d| d.as_secs()), day(&copy));
    let new = path.with_file_name(format!("{RESTORE}{rest}"));
    copy_file(&copy, &new)?;
    restore(path, &new, &rest)
}

/// Put a complete copy in the place of a damaged or lost library. Its name is
/// `restore-<time>-<day>`, so that the next start can go on from any step.
fn restore(path: &Path, new: &Path, name: &str) -> Result<OpenedLibrary, IoError> {
    let (time, day) = name.split_once('-').unwrap_or((name, ""));
    let damaged = path.with_file_name(format!("damaged-{time}.db"));
    // The other two files belong to the damaged one, and may hold its last notes.
    for end in ["-wal", "-shm", ""] {
        let with_end = |p: &Path| PathBuf::from(format!("{}{end}", p.display()));
        if with_end(path).exists() {
            fs::rename(with_end(path), with_end(&damaged))?;
        }
    }
    fs::rename(new, path)?;
    let kept = fs::metadata(&damaged).is_ok_and(|file| file.len() > 0);
    open(path, Some((day.into(), kept.then_some(damaged))))
}

fn open(
    path: &Path,
    replaced: Option<(String, Option<PathBuf>)>,
) -> Result<OpenedLibrary, IoError> {
    let read = || {
        let store = NotebookStore::open_path(path)?;
        let library = store.list()?;
        Ok((store, library))
    };
    let give_up = Instant::now() + PATIENCE;
    let mut opened = read();
    while opened.as_ref().is_err_and(may_pass) && Instant::now() < give_up {
        std::thread::sleep(Duration::from_millis(100));
        opened = read();
    }
    let (store, library) = opened?;
    Ok(OpenedLibrary {
        store,
        library,
        replaced,
        lost: false,
        away: None,
    })
}

/// Whether every byte of a copy can be read and the app can open notes in it.
pub(crate) fn is_good(copy: &Path) -> bool {
    let store = NotebookStore::open_read_only(copy);
    let has_notes = |store: &NotebookStore| store.load_all().is_ok_and(|l| !l.notes.is_empty());
    store.is_ok_and(|store| store.is_intact() && has_notes(&store))
}

fn is_damaged(error: &IoError) -> bool {
    is_one_of(
        error,
        &[ErrorCode::DatabaseCorrupt, ErrorCode::NotADatabase],
    )
}

/// Another program, such as an antivirus, may be using the file.
fn may_pass(error: &IoError) -> bool {
    use ErrorCode::*;
    let codes = [
        DatabaseBusy,
        DatabaseLocked,
        CannotOpen,
        PermissionDenied,
        SystemIoFailure,
    ];
    is_one_of(error, &codes)
}

fn is_one_of(error: &IoError, codes: &[ErrorCode]) -> bool {
    let IoError::Sqlite(e) = error else {
        return false;
    };
    e.sqlite_error_code().is_some_and(|c| codes.contains(&c))
}

/// The notes in a copy, with their PDFs, and how many damaged ones had to be left out.
pub fn load_backup(path: &Path) -> Result<(Vec<Note>, usize), IoError> {
    let store = NotebookStore::open_read_only(path)?;
    let library = store.load_all()?;
    let whole = |(mut note, _)| store.load_files(&mut note).map(|()| note);
    let (notes, left_out) = good_notes(library.notes.into_iter().map(whole))?;
    Ok((notes, left_out + library.skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder with a library that holds one note, and its copy of today.
    fn library() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("freeink-backup-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let library = dir.join("freeink.db");
        let store = open_library(&library).unwrap().store;
        let note = Note::welcome("good".into(), 1);
        store.save_note(&note, None).unwrap();
        back_up_daily(&library).unwrap();
        (dir, library)
    }

    fn names(dir: &Path) -> Vec<String> {
        let files = fs::read_dir(dir).unwrap();
        let mut names: Vec<_> = files
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_lost_or_empty_library_comes_back_from_its_newest_good_copy() {
        for empty in [false, true] {
            for only_in_second in [false, true] {
                let (dir, library) = library();
                set_second_folder(&library, Some(&dir)).unwrap();
                copy_to_second_folder(&library).unwrap();
                let copy = backups(&library).remove(0);
                if only_in_second {
                    fs::remove_file(&copy).unwrap();
                }
                // Newer, but without notes.
                let new = dir.join("backups/freeink-2999-01-01.db");
                drop(NotebookStore::open_path(&new).unwrap());
                fs::remove_file(&library).unwrap();
                if empty {
                    fs::write(&library, "").unwrap();
                }
                fs::write(dir.join("freeink.db-wal"), "last notes").unwrap();

                let opened = open_library(&library).unwrap();
                assert_eq!(opened.library.notes[0].0.id.as_deref(), Some("good"));
                assert_eq!(opened.replaced, Some((day(&copy), None)), "nothing to show");
                let lost = |name: &String| name.starts_with("damaged-") && name.ends_with("-wal");
                let wal = names(&dir).into_iter().find(lost).unwrap();
                assert_eq!(fs::read(dir.join(wal)).unwrap(), b"last notes");
                drop(opened);
                assert!(open_library(&library).unwrap().replaced.is_none());
                fs::remove_dir_all(dir).unwrap();
            }
        }
    }

    #[test]
    fn a_library_begins_when_there_is_no_good_copy() {
        for empty in [false, true] {
            let (dir, library) = library();
            fs::write(&backups(&library)[0], "damaged").unwrap();
            fs::remove_file(&library).unwrap();
            if empty {
                fs::write(&library, "").unwrap();
            }
            let opened = open_library(&library).unwrap();
            assert!(opened.replaced.is_none() && opened.library.notes.is_empty());
            let note = Note::welcome("new".into(), 1);
            opened.store.save_note(&note, None).unwrap();
            drop(opened);
            assert_eq!(open_library(&library).unwrap().library.notes.len(), 1);
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_new_library_leaves_the_copies_on_a_drive_that_was_away() {
        let (dir, library) = library();
        let (drive, away) = (dir.join("drive"), dir.join("away"));
        fs::create_dir(&drive).unwrap();
        set_second_folder(&library, Some(&drive)).unwrap();
        copy_to_second_folder(&library).unwrap();
        let old = names(&drive.join("FreeInk backup"));
        fs::rename(&drive, &away).unwrap();
        fs::remove_file(&backups(&library)[0]).unwrap();
        fs::remove_file(&library).unwrap();

        // A start that fails does not forget the drive.
        fs::create_dir(library.with_extension("db-wal")).unwrap();
        fs::write(&library, "").unwrap();
        let failed = open_library(&library).is_err();
        fs::remove_dir(library.with_extension("db-wal")).unwrap();
        fs::remove_file(&library).unwrap();
        assert!(failed && second_folder(&library).is_some());

        let opened = open_library(&library).unwrap();
        assert!(opened.library.notes.is_empty());
        assert_eq!(opened.away, Some(drive.join("FreeInk backup")), "told once");
        drop(opened);
        assert_eq!(open_library(&library).unwrap().away, None);
        fs::rename(&away, &drive).unwrap();
        for day in ["2999-01-01", "2999-01-02", "2999-01-03"] {
            fs::write(dir.join(format!("backups/freeink-{day}.db")), "new").unwrap();
            copy_to_second_folder(&library).unwrap();
        }
        assert_eq!(names(&drive.join("FreeInk backup")), old);
        // When it is chosen again, it gets a folder of its own.
        set_second_folder(&library, Some(&drive)).unwrap();
        assert!(backup_folders(&library)[1]
            .path
            .ends_with("FreeInk backup 2"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_library_is_replaced_by_its_newest_good_copy() {
        let (dir, library) = library();
        let copy = |day: &str| dir.join("backups").join(format!("freeink-{day}.db"));
        fs::rename(&backups(&library)[0], copy("2020-01-01")).unwrap();
        // Damaged at the start, only inside, and empty.
        let good = fs::read(copy("2020-01-01")).unwrap();
        let mut inside = good.clone();
        inside[4096..].fill(7);
        fs::write(copy("2020-01-02"), inside).unwrap();
        fs::write(copy("2020-01-03"), vec![7; 9000]).unwrap();
        fs::write(copy("2020-01-04"), "").unwrap();
        // So is the library, at its start or only inside. It is kept.
        for part in [0..4096, 4096..good.len()] {
            let mut damaged = fs::read(&library).unwrap();
            damaged[part].fill(7);
            fs::write(&library, &damaged).unwrap();
            let opened = open_library(&library).unwrap();
            let (day, kept) = opened.replaced.unwrap();
            assert_eq!(
                (day.as_str(), opened.library.notes.len()),
                ("2020-01-01", 1)
            );
            let kept = kept.unwrap();
            assert!(fs::read(&kept).unwrap() == damaged);
            fs::remove_file(kept).unwrap();
            drop(opened.store);
            assert_eq!(
                names(&dir),
                ["backups", "freeink.db"],
                "nothing else is left"
            );
        }

        // Without a copy, the damaged library stays where it is.
        fs::remove_dir_all(dir.join("backups")).unwrap();
        fs::write(&library, "damaged beyond repair").unwrap();
        assert!(open_library(&library).is_err() && load_backup(&library).is_err());
        assert_eq!(names(&dir), ["freeink.db"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn damage_that_shows_later_is_repaired_at_the_next_start() {
        let (dir, library) = library();
        back_up_daily(&library).unwrap();
        // Enough pages that only the last ones are damaged, not the list of notes.
        let store = NotebookStore::open_path(&library).unwrap();
        let mut long = Note::welcome("long".into(), 2);
        long.pages = vec![long.pages[0].clone(); 200];
        store.save_note(&long, None).unwrap();
        drop(store);
        let mut bytes = fs::read(&library).unwrap();
        let half = bytes.len() / 2;
        bytes[half..].fill(7);
        fs::write(&library, bytes).unwrap();

        let opened = open_library(&library).unwrap();
        assert!(opened.replaced.is_none() && opened.library.notes.len() == 2);
        let mut notes = opened.library.notes.into_iter().map(|(note, _)| note);
        let mut long = notes.find(|n| n.id.as_deref() == Some("long")).unwrap();
        let error = opened.store.open_note(&mut long).unwrap_err();
        assert!(matches!(error, IoError::Damaged(text) if text.contains("Restart")));
        drop(opened.store);
        let opened = open_library(&library).unwrap();
        assert!(opened.replaced.is_some());
        assert_eq!(opened.library.notes.len(), 1);
        assert!(!folder(&library).join(SUSPECT).exists());
        drop(opened);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_restore_goes_on_after_the_computer_stopped() {
        for step in 0..=3 {
            let (dir, library) = library();
            let day = day(&backups(&library)[0]);
            fs::copy(&backups(&library)[0], dir.join(format!("restore-5-{day}"))).unwrap();
            for (i, end) in ["-wal", "-shm", ""].iter().enumerate() {
                let damaged = if i < step { "damaged-5" } else { "freeink" };
                let _ = fs::remove_file(dir.join(format!("freeink.db{end}")));
                fs::write(dir.join(format!("{damaged}.db{end}")), format!("old{end}")).unwrap();
            }
            let opened = open_library(&library).unwrap();
            assert_eq!(opened.library.notes.len(), 1, "after {step} steps");
            assert_eq!(opened.replaced, Some((day, Some(dir.join("damaged-5.db")))));
            drop(opened.store);
            let kept = ["damaged-5.db", "damaged-5.db-shm", "damaged-5.db-wal"];
            assert_eq!(names(&dir)[1..4], kept);
            assert_eq!(names(&dir)[4..], ["freeink.db"]);
            assert_eq!(fs::read(dir.join(kept[2])).unwrap(), b"old-wal");
            assert!(open_library(&library).unwrap().replaced.is_none());
            fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn a_library_that_cannot_be_opened_for_a_moment_is_tried_again() {
        let (dir, library) = library();
        let away = dir.with_extension("away");
        fs::rename(&dir, &away).unwrap();
        let back = std::thread::spawn({
            let dir = dir.clone();
            move || {
                std::thread::sleep(Duration::from_millis(500));
                fs::rename(away, dir).unwrap();
            }
        });
        let opened = open_library(&library).unwrap();
        assert_eq!(opened.library.notes.len(), 1);
        back.join().unwrap();
        drop(opened);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_second_folder_gets_every_copy_and_can_replace_the_library() {
        let (dir, library) = library();
        let drive = dir.join("USB ễ");
        fs::create_dir_all(drive.join("FreeInk backup")).unwrap();
        copy_to_second_folder(&library).unwrap();
        set_second_folder(&library, Some(&drive)).unwrap();
        // The other folder was there before, perhaps from another computer.
        let second = drive.join("FreeInk backup 2");
        copy_to_second_folder(&library).unwrap();
        assert_eq!(names(&second), names(&dir.join("backups"))[..1]);
        assert!(names(&drive.join("FreeInk backup")).is_empty());
        let folders = backup_folders(&library);
        assert_eq!(folders[1].path, second);
        assert!(folders[1].bytes > 0 && folders[1].newest.is_some());

        // Both the library and the copies beside it are damaged.
        fs::write(&backups(&library)[0], "damaged").unwrap();
        fs::write(&library, vec![7; 9000]).unwrap();
        let opened = open_library(&library).unwrap();
        assert_eq!(opened.library.notes.len(), 1);
        assert!(opened.replaced.is_some());

        // A drive that is gone is an error, and never gets a new folder in its place.
        fs::remove_dir_all(&drive).unwrap();
        assert!(copy_to_second_folder(&library).is_err());
        assert!(!drive.exists());
        set_second_folder(&library, None).unwrap();
        copy_to_second_folder(&library).unwrap();
        assert_eq!(backup_folders(&library).len(), 1);
        drop(opened.store);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn large_copies_leave_two_and_other_files_stay() {
        let dir = std::env::temp_dir().join(format!("freeink-old-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("freeink-2020-01-01 keep.db"), "mine").unwrap();
        for day in 1..=5 {
            fs::write(dir.join(format!("freeink-2020-02-0{day}.db")), [0; 10]).unwrap();
        }
        remove_old(&dir, 30).unwrap();
        assert_eq!(copies(&dir).len(), 3);
        remove_old(&dir, 29).unwrap();
        remove_old(&dir, 1).unwrap();
        let left = [
            "freeink-2020-01-01 keep.db",
            "freeink-2020-02-04.db",
            "freeink-2020-02-05.db",
        ];
        assert_eq!(names(&dir), left);
        fs::remove_dir_all(dir).unwrap();
    }
}
