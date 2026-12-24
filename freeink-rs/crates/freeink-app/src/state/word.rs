//! A Word file that is open instead of a note: editing and saving it, and never losing its edits.

mod ink;

use eframe::egui;
use freeink_core::{Item, Note, PageTemplate};
use freeink_word::{Session, WordError};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::files::{file_name, fingerprint, is_same_file};
use super::pages::PageView;
use super::FreeInkApp;
use crate::canvas::WordText;
pub(super) use ink::cut_line;

/// Which copies of unsaved Word files there are, in the library.
const COPIES: &str = "word_copies";
/// A copy is written when nothing was changed for so long, or so long after the first change.
const COPY_AFTER: Duration = Duration::from_secs(5);
const COPY_AT_LAST: Duration = Duration::from_secs(60);

/// Edits of the same kind in a row are undone together, but not `Other` ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Size,
    Other,
}

pub struct WordDoc {
    pub path: PathBuf,
    /// The `fingerprint` of the file when it was last read or written here.
    seen: Option<String>,
    pub dirty: bool,
    pub session: Session,
    /// The pages, for the tools: the ink of those in view as items. It is never drawn from here,
    /// the ink is a part of the document.
    pub note: Note,
    /// The items as they are in the document, to find what a tool changed.
    known: Vec<Vec<Arc<Item>>>,
    /// The ids that the strokes of an ink object have as items.
    ids: HashMap<String, Vec<String>>,
    /// The ink object of each item.
    owners: HashMap<String, String>,
    pub text: Option<WordText>,
    last_edit: Option<Edit>,
    /// When to write a copy of the unsaved file, and since when there are changes without one.
    copy_due: Option<Instant>,
    uncopied_since: Option<Instant>,
    /// A frame was drawn with it, so it does not crash the app right at the start.
    shown: bool,
    /// When to put the lines into the document that were just drawn. They are on one page, and
    /// shown already.
    pub ink_due: Option<Instant>,
}

/// The unsaved Word files, with the `fingerprint` of each when it was last read or written.
type Copies = BTreeMap<PathBuf, Option<String>>;

/// The engine is large and reads files of all kinds: a failed assertion there must not end the app.
fn guarded<T>(work: impl FnOnce() -> Result<T, WordError>) -> Result<T, WordError> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(WordError::Engine("it stopped".into())))
}

impl WordDoc {
    fn touch(&mut self) {
        self.dirty = true;
        let now = Instant::now();
        let since = *self.uncopied_since.get_or_insert(now);
        self.copy_due = Some((now + COPY_AFTER).min(since + COPY_AT_LAST));
    }

    /// The next edit is a new step of the history, also when it is of the same kind.
    pub fn end_step(&mut self) {
        self.last_edit = None;
    }
}

impl FreeInkApp {
    /// Opens a Word file to edit it. Unsaved edits of an earlier crash come back.
    pub fn open_word(&mut self, path: &Path) -> Result<(), WordError> {
        let unreadable = |e: std::io::Error| WordError::Engine(e.to_string());
        let mut copies = self.word_copies();
        // Taken out first: a file that crashes the app must not do so at every start.
        let copy = copies.remove(path);
        let file = self.word_copy(path);
        let copy = match copy {
            Some(seen) => {
                self.keep_word_copies(&copies);
                let bytes = file.as_ref().and_then(|f| std::fs::read(f).ok());
                bytes.map(|bytes| (bytes, seen))
            }
            None => None,
        };
        // Without an entry, FreeInk could not open it. It must not be written over.
        let lost = file.filter(|f| copy.is_none() && f.exists()).map(|file| {
            let kept = file.with_file_name(format!("unsaved-{}.docx", super::new_id()));
            std::fs::rename(&file, &kept).map_or(file, |()| kept)
        });
        let is_copy = copy.is_some();
        let (bytes, seen) = match copy {
            Some(copy) => copy,
            None => {
                // First, so that a change while the file is read is noticed later.
                let seen = fingerprint(path).map_err(unreadable)?;
                (std::fs::read(path).map_err(unreadable)?, Some(seen))
            }
        };
        let fonts = self.resources.text.borrow().font_system.db().clone();
        let wake = self.resources.pdfs.wake.clone();
        let session = guarded(|| {
            let mut session = Session::open(bytes)?;
            session.start_view(fonts, move || {
                if let Some(wake) = &wake {
                    wake();
                }
            })?;
            Ok(session)
        })?;
        let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Word");
        let mut note = Note::new(String::new(), title, PageTemplate::Blank, 0);
        note.id = None;
        let mut word = WordDoc {
            path: path.to_path_buf(),
            seen,
            dirty: false,
            session,
            note,
            known: Vec::new(),
            ids: HashMap::new(),
            owners: HashMap::new(),
            text: None,
            last_edit: None,
            copy_due: None,
            uncopied_since: None,
            shown: false,
            ink_due: None,
        };
        word.read_pages();
        if is_copy {
            word.dirty = true;
            word.copy_due = Some(Instant::now()); // another crash must not lose it
        }
        self.finish_edits();
        self.export_modal.open = false; // it was for the note
        self.word = Some(word);
        self.start_pages();
        if lost.is_some() {
            self.tell_lost_copy(path, lost);
            return Ok(());
        }
        let message = if is_copy {
            "FreeInk closed before \"{file}\" was saved. Your changes are here again; save to keep them"
        } else {
            "Opened \"{file}\""
        };
        self.show_toast(self.tf(message, "file", file_name(path)), None, None);
        Ok(())
    }

    /// Another note or file is shown from its first page.
    fn start_pages(&mut self) {
        self.current_page_idx = 0;
        self.history.clear();
        self.selection.clear();
        self.pan = egui::Vec2::ZERO;
        for view in self.views.values_mut() {
            *view = PageView::new(view.surface.scale);
        }
    }

    /// Tells what went wrong with the Word file.
    fn word_failed(&mut self, error: &WordError) {
        self.show_toast(error.to_string(), None, None);
    }

    /// Edits the text of the Word file. A change that fails is taken back.
    pub fn edit_word<T>(
        &mut self,
        kind: Edit,
        change: impl FnOnce(&mut Session) -> Result<T, WordError>,
    ) -> Option<T> {
        self.write_drawn_ink();
        let word = self.word.as_mut()?;
        if kind == Edit::Other || word.last_edit != Some(kind) {
            word.session.step();
        }
        word.last_edit = Some(kind);
        let session = &mut word.session;
        let done = guarded(|| {
            let done = change(session)?;
            session.layout()?;
            Ok(done)
        });
        word.touch();
        self.show_word_change(done)
    }

    /// Shows the pages after an edit.
    fn show_word_change<T>(&mut self, done: Result<T, WordError>) -> Option<T> {
        let word = self.word.as_mut()?;
        if done.is_err() {
            // Nothing half done may stay.
            word.last_edit = None;
            let session = &mut word.session;
            let _ = guarded(|| session.layout());
        }
        word.read_pages();
        let last = word.note.pages.len() - 1;
        let ids = &word.owners;
        self.selection.retain(|id| ids.contains_key(id));
        self.current_page_idx = self.current_page_idx.min(last);
        self.rebuild_all_pages();
        match done {
            Ok(done) => Some(done),
            Err(error) => {
                self.word_failed(&error);
                None
            }
        }
    }

    pub(super) fn undo_word(&mut self, redo: bool) {
        self.write_drawn_ink();
        let Some(word) = &mut self.word else {
            return;
        };
        word.last_edit = None;
        let session = &mut word.session;
        let done = guarded(|| {
            let before = session.letters_of_all()?;
            let done = if redo { session.redo() } else { session.undo() };
            session.layout()?;
            Ok(done.then(|| session.changed_at(&before)))
        });
        if matches!(done, Ok(None)) {
            return;
        }
        word.touch();
        let place = self.show_word_change(done).flatten().flatten();
        self.show_undone(place);
    }

    /// Writes the document to its file. Returns whether it is saved now.
    pub fn save_word(&mut self) -> bool {
        let Some(path) = self.word.as_ref().map(|w| w.path.clone()) else {
            return true;
        };
        let name = file_name(&path).to_owned();
        let now = fingerprint(&path).ok();
        let seen = self.word.as_ref().and_then(|w| w.seen.clone());
        if now.is_some() && now != seen {
            let text =
                "\"{file}\" was changed by another program. Replace those changes with yours?";
            let buttons = rfd::MessageButtons::YesNo;
            if self.ask(&self.tf(text, "file", &name), buttons) != rfd::MessageDialogResult::Yes {
                return false;
            }
        }
        self.write_word(&path)
    }

    pub fn save_word_as(&mut self) {
        let Some(old) = self.word.as_ref().map(|w| w.path.clone()) else {
            return;
        };
        let path = rfd::FileDialog::new()
            .set_file_name(file_name(&old))
            .add_filter("Word", &["docx"])
            .save_file();
        let Some(path) = path else {
            return;
        };
        if self.write_word(&path) {
            self.forget_word_copy(&old);
            if let Some(word) = &mut self.word {
                let title = path.file_stem().and_then(|s| s.to_str());
                word.note.title = title.unwrap_or("Word").into();
                word.path = path;
            }
        }
    }

    fn write_word(&mut self, path: &Path) -> bool {
        self.write_drawn_ink();
        let Some(word) = &mut self.word else {
            return true;
        };
        let session = &word.session;
        let saved = guarded(|| session.save()).map_err(|e| e.to_string());
        let saved =
            saved.and_then(|file| freeink_io::write_atomic(path, &file).map_err(|e| e.to_string()));
        if let Err(error) = saved {
            let hint = self.t("If the file is open in Word, close it there first");
            self.show_toast(
                format!("{}: {error}. {hint}", self.t("Save failed")),
                None,
                None,
            );
            return false;
        }
        word.dirty = false;
        (word.copy_due, word.uncopied_since) = (None, None);
        word.last_edit = None;
        word.seen = fingerprint(path).ok();
        self.forget_word_copy(path);
        let message = self.tf("Saved to {file}", "file", file_name(path));
        self.show_toast(message, Some(path.into()), None);
        true
    }

    /// Closes the Word file, and asks first when it has unsaved changes. Returns false when it
    /// stays open. Call this before anything else is opened.
    pub fn leave_word(&mut self) -> bool {
        if self.word.is_some() && self.drawing.is_some() {
            self.discard_gesture();
        }
        let Some(word) = &self.word else {
            return true;
        };
        let path = word.path.clone();
        if word.dirty {
            let text = self.tf("Save the changes to \"{file}\"?", "file", file_name(&path));
            match self.ask(&text, rfd::MessageButtons::YesNoCancel) {
                rfd::MessageDialogResult::Yes if self.save_word() => {}
                rfd::MessageDialogResult::No => {}
                _ => return false,
            }
        }
        self.close_word();
        true
    }

    /// Goes back to the note. Changes that were not saved are gone.
    pub(super) fn close_word(&mut self) {
        if let Some(word) = self.word.take() {
            self.forget_word_copy(&word.path);
            self.start_pages();
        }
    }

    fn ask(&self, text: &str, buttons: rfd::MessageButtons) -> rfd::MessageDialogResult {
        if cfg!(test) {
            return rfd::MessageDialogResult::Cancel;
        }
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("FreeInk")
            .set_description(text)
            .set_buttons(buttons)
            .show()
    }

    fn word_copies(&self) -> Copies {
        let store = self.store.as_ref().ok();
        let json = store.and_then(|st| st.get_meta(COPIES).ok()?);
        json.and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    fn keep_word_copies(&self, copies: &Copies) {
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(copies)) {
            let _ = st.set_meta(COPIES, &json);
        }
    }

    /// Where the copy of an unsaved file is: beside the library, and always under the same name.
    fn word_copy(&self, path: &Path) -> Option<PathBuf> {
        let name = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let name: String = name[..8].iter().map(|b| format!("{b:02x}")).collect();
        let library = self.library_path()?;
        Some(library.with_file_name(format!("unsaved-{name}.docx")))
    }

    fn forget_word_copy(&self, path: &Path) {
        let mut copies = self.word_copies();
        if copies.remove(path).is_some() {
            self.keep_word_copies(&copies);
        }
        if let Some(copy) = self.word_copy(path) {
            let _ = std::fs::remove_file(copy);
        }
    }

    /// Keeps a copy of the unsaved file, for a crash or a power cut. The file itself changes only
    /// when the user saves it.
    pub fn copy_word(&mut self, ctx: &egui::Context) {
        let Some(word) = &mut self.word else {
            return;
        };
        word.shown = true;
        let Some(due) = word.copy_due.filter(|_| self.drawing.is_none()) else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            ctx.request_repaint_after(wait);
            return;
        }
        self.write_word_copy();
    }

    /// Writes the copy now, if there are changes without one.
    pub fn write_word_copy(&mut self) {
        let word = self.word.as_mut();
        let Some(word) = word.filter(|w| w.shown && w.copy_due.is_some()) else {
            return;
        };
        (word.copy_due, word.uncopied_since) = (None, None);
        let (path, seen) = (word.path.clone(), word.seen.clone());
        let session = &word.session;
        let (Ok(bytes), Some(copy)) = (guarded(|| session.save()), self.word_copy(&path)) else {
            return;
        };
        if freeink_io::write_atomic(&copy, &bytes).is_ok() {
            let mut copies = self.word_copies();
            copies.insert(path, seen);
            self.keep_word_copies(&copies);
        }
    }

    /// Opens the Word file that was not saved when the app ended.
    pub(super) fn open_unsaved_word(&mut self) {
        let Some(path) = self.word_copies().into_keys().next() else {
            return;
        };
        if self.open_word(&path).is_err() {
            self.tell_lost_copy(&path, self.word_copy(&path));
        }
    }

    fn tell_lost_copy(&mut self, path: &Path, copy: Option<PathBuf>) {
        let text = "FreeInk closed before \"{file}\" was saved, and cannot open your changes. They are in a copy";
        self.show_toast(self.tf(text, "file", file_name(path)), copy, None);
    }

    pub(super) fn is_open_word(&self, path: &Path) -> bool {
        let word = self.word.as_ref();
        word.is_some_and(|w| is_same_file(&w.path, path))
    }

    /// Tells that something is not possible with a Word file. Returns whether one is open.
    pub fn refuse_for_word(&mut self) -> bool {
        if self.word.is_some() {
            let text = "Save the file and use Word to print or export it";
            self.show_toast(self.t(text), None, None);
        }
        self.word.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::word_tests::word_file;
    use crate::state::new_id;
    use freeink_io::NotebookStore;

    fn typed(app: &mut FreeInkApp, text: &str) {
        app.edit_word(Edit::Other, |session| {
            let (start, _) = session.ends("body")?;
            session.insert_text(&start, text)
        })
        .unwrap();
    }

    fn text(app: &FreeInkApp) -> String {
        let session = &app.word.as_ref().unwrap().session;
        let (from, to) = session.ends("body").unwrap();
        session.text(&from, &to).unwrap()
    }

    #[test]
    fn unsaved_edits_of_a_word_file_come_back_after_a_crash() {
        let folder = std::env::temp_dir().join(format!("freeink-word-{}", new_id()));
        std::fs::create_dir(&folder).unwrap();
        let start = || {
            let store = NotebookStore::open_path(folder.join("freeink.db"));
            FreeInkApp::with_store(store, Vec::new())
        };
        let copies = || {
            let names = std::fs::read_dir(&folder).unwrap();
            let names = names.map(|f| f.unwrap().file_name().into_string().unwrap());
            names.filter(|n| n.starts_with("unsaved-")).count()
        };
        let path = word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>");
        let before = std::fs::read(&path).unwrap();
        let ctx = egui::Context::default();
        let mut app = start();
        app.open_word(&path).unwrap();
        for (round, known) in ["old", "new old", "new new old"].iter().enumerate() {
            assert_eq!(text(&app), *known);
            assert_eq!(app.word.as_ref().unwrap().dirty, round > 0);
            if round > 0 {
                app.copy_word(&ctx); // the first frame
                drop(app);
                app = start(); // crashed again before anything was changed
                assert_eq!(text(&app), *known);
            }
            typed(&mut app, "new ");
            app.copy_word(&ctx);
            assert_eq!(copies(), usize::from(round > 0), "not yet");
            app.word.as_mut().unwrap().copy_due = Some(Instant::now());
            app.copy_word(&ctx);
            assert_eq!(copies(), 1);
            drop(app);
            app = start();
        }
        assert_eq!(std::fs::read(&path).unwrap(), before);
        // It crashes the app right away: it is not opened again, and nothing is lost.
        drop(app);
        let mut app = start();
        assert!(app.word.is_none());
        app.open_word(&path).unwrap();
        assert!(app.toast.as_ref().is_some_and(|t| t.reveal_path.is_some()));
        assert_eq!((text(&app).as_str(), copies()), ("old", 1));
        app.close_word();
        assert_eq!(copies(), 1);
        app.open_word(&path).unwrap();
        typed(&mut app, "new ");
        assert!(app.save_word());
        assert_eq!(copies(), 1);
        drop(app);
        let mut app = start();
        assert!(app.word.is_none());
        app.open_word(&path).unwrap();
        assert_eq!(text(&app), "new old");
        std::fs::remove_file(&path).unwrap();
        drop(app);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn steady_work_is_copied_too() {
        let path = word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>");
        let mut app = crate::state::tests::app();
        app.open_word(&path).unwrap();
        typed(&mut app, "new ");
        let word = app.word.as_mut().unwrap();
        word.uncopied_since = Instant::now().checked_sub(COPY_AT_LAST);
        word.touch();
        assert!(word.copy_due.unwrap() <= Instant::now());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn only_what_can_be_opened_closes_a_word_file() {
        let path = word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>");
        let mut app = crate::state::tests::app();
        app.export_modal.open = true;
        app.open_word(&path).unwrap();
        assert!(!app.export_modal.open);
        let other = path.with_extension("txt");
        std::fs::write(&other, "text").unwrap();
        let damaged = path.with_extension("pdf");
        std::fs::write(&damaged, "text").unwrap();
        app.import_path(&other);
        app.import_path(&damaged);
        assert!(app.word.is_some());
        // A note that is added anyway is saved.
        let note = Note::new(new_id(), "added", PageTemplate::Blank, 1);
        let id = note.id.clone().unwrap();
        app.add_note(note);
        let saved = app.store.as_ref().unwrap().list().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| n.id.as_ref() == Some(&id)));
        for file in [path, other, damaged] {
            std::fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn a_word_file_is_not_left_or_replaced_without_a_question() {
        let path = word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>");
        let mut app = crate::state::tests::app();
        app.open_word(&path).unwrap();
        typed(&mut app, "new ");
        // Questions are answered with Cancel here.
        assert!(!app.leave_word() && !app.switch_note(0) && app.word.is_some());
        std::fs::write(&path, "of another program").unwrap();
        assert!(!app.save_word());
        assert_eq!(std::fs::read(&path).unwrap(), b"of another program");
        // Without the file there is nothing to replace.
        std::fs::remove_file(&path).unwrap();
        assert!(app.save_word() && app.leave_word() && app.word.is_none());
        app.open_word(&path).unwrap();
        assert_eq!(text(&app), "new old");
        std::fs::remove_file(&path).unwrap();
    }
}
