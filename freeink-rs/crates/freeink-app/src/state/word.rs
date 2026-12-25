//! The Word file of the open note: editing it, and putting the edits into the note.

mod ink;

use eframe::egui;
use freeink_core::{Item, Note, Page, PageTemplate, WordFile};
use freeink_io::NotebookStore;
use freeink_word::{Session, WordError};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use super::files::fingerprint;
use super::{new_id, now_ms, FreeInkApp, LinkedFile};
use crate::canvas::WordText;
use crate::print::WordPages;
pub(super) use ink::cut_line;

/// Edits of the same kind in a row are undone together, but not `Other` ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Size,
    Other,
}

pub struct WordDoc {
    /// There are edits that the note in the library does not have yet.
    pub dirty: bool,
    pub session: Session,
    /// The pages, for the tools: the ink of those in view as items. It is never drawn from here,
    /// the ink is a part of the document. Its id is that of the note in the library.
    pub note: Note,
    /// The items as they are in the document, to find what a tool changed.
    known: Vec<Vec<Arc<Item>>>,
    /// The ids that the strokes of an ink object have as items.
    ids: HashMap<String, Vec<String>>,
    /// The ink object of each item.
    owners: HashMap<String, String>,
    pub text: Option<WordText>,
    last_edit: Option<Edit>,
    /// When to put the lines into the document that were just drawn. They are on one page, and
    /// shown already.
    pub ink_due: Option<Instant>,
}

/// The engine is large and reads files of all kinds: a failed assertion there must not end the app.
fn guarded<T>(work: impl FnOnce() -> Result<T, WordError>) -> Result<T, WordError> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(WordError::Engine("it stopped".into())))
}

/// Whether a path is that of a Word file.
pub(super) fn is_docx(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("docx"))
}

impl WordDoc {
    /// Gives a note this file, and as many blank pages.
    fn put_in(&self, note: &mut Note, file: Vec<u8>) {
        note.pages = vec![Page::new(PageTemplate::Blank); self.note.pages.len()];
        note.word = Some(WordFile {
            file: new_id(),
            data: Some(Arc::new(file)),
        });
    }

    /// The next edit is a new step of the history, also when it is of the same kind.
    pub fn end_step(&mut self) {
        self.last_edit = None;
    }
}

impl FreeInkApp {
    /// Opens the Word file of a note.
    pub(super) fn open_word(&self, id: Option<String>, file: &[u8]) -> Result<WordDoc, WordError> {
        let fonts = self.resources.text.borrow().font_system.db().clone();
        let wake = self.resources.pdfs.wake.clone();
        let session = guarded(|| {
            let mut session = Session::open(file.to_vec())?;
            session.start_view(fonts, move || {
                if let Some(wake) = &wake {
                    wake();
                }
            })?;
            Ok(session)
        })?;
        let mut note = Note::new(String::new(), "", PageTemplate::Blank, 0);
        note.id = id;
        let mut word = WordDoc {
            dirty: false,
            session,
            note,
            known: Vec::new(),
            ids: HashMap::new(),
            owners: HashMap::new(),
            text: None,
            last_edit: None,
            ink_due: None,
        };
        word.read_pages();
        Ok(word)
    }

    /// Reads a Word file as a note, which is not in the library yet.
    pub(super) fn read_word(&self, path: &Path) -> Result<(Note, WordDoc), WordError> {
        let file = std::fs::read(path).map_err(|e| WordError::Engine(e.to_string()))?;
        let id = Some(new_id());
        let word = self.open_word(id.clone(), &file)?;
        let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Word");
        let mut note = Note::new(String::new(), title, PageTemplate::Blank, now_ms());
        note.id = id;
        word.put_in(&mut note, file);
        Ok((note, word))
    }

    /// Adds a Word file to the notes and opens it.
    pub fn add_word(&mut self, path: &Path) -> Result<(), WordError> {
        // First, so that a change while the file is read is noticed later.
        let seen = fingerprint(path).ok();
        let (note, word) = self.read_word(path)?;
        self.finish_edits();
        let link = LinkedFile {
            path: path.to_path_buf(),
            dirty: false,
            seen,
        };
        self.linked_files
            .extend(note.id.clone().map(|id| (id, link)));
        self.unsaved.extend(note.id.clone());
        self.notes.insert(0, note);
        self.show_note(0, Some(word));
        self.save_pending();
        Ok(())
    }

    /// Puts the edits of the open Word file into its note, which is saved like any other. If that
    /// fails, the file must stay open.
    pub(super) fn keep_word(&mut self) -> Result<(), WordError> {
        self.write_drawn_ink();
        let Some(word) = self.word.as_mut().filter(|w| w.dirty) else {
            return Ok(());
        };
        let file = guarded(|| word.session.save())?;
        word.dirty = false;
        let note = self.notes.iter_mut().find(|n| n.id == word.note.id);
        word.put_in(note.ok_or(WordError::Damaged)?, file);
        Ok(())
    }

    /// Like `touch_current`, for a change of the document.
    fn touch_word(&mut self) {
        if let Some(word) = &mut self.word {
            word.dirty = true;
        }
        self.touch_current();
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
        let before = session.revision();
        let done = guarded(|| {
            let done = change(session)?;
            session.layout()?;
            Ok(done)
        });
        if done.is_err() {
            let _ = guarded(|| {
                session.take_back(before);
                Ok(())
            });
        }
        self.touch_word();
        self.show_word_change(done)
    }

    /// Shows the pages after an edit.
    fn show_word_change<T>(&mut self, done: Result<T, WordError>) -> Option<T> {
        let word = self.word.as_mut()?;
        if done.is_err() {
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
        self.touch_word();
        let place = self.show_word_change(done).flatten().flatten();
        self.show_undone(place);
    }

    /// FreeInk 1.7.0 kept the edits of a Word file that was not saved in a copy beside the library.
    pub(super) fn take_over_word_copies(&mut self) {
        const COPIES: &str = "word_copies";
        let copies = |st: &NotebookStore| st.get_meta(COPIES).ok()?;
        let Some(json) = self.store.as_ref().ok().and_then(copies) else {
            return;
        };
        let copies: BTreeMap<PathBuf, Option<String>> =
            serde_json::from_str(&json).unwrap_or_default();
        for (path, seen) in copies {
            let name = Sha256::digest(path.as_os_str().as_encoded_bytes());
            let name: String = name[..8].iter().map(|b| format!("{b:02x}")).collect();
            let library = self.library_path().unwrap_or_default();
            let copy = library.with_file_name(format!("unsaved-{name}.docx"));
            if self.add_word(&copy).is_err() {
                continue; // the copy stays where it is
            }
            let title = path.file_stem().and_then(|s| s.to_str());
            self.notes[0].title = title.unwrap_or("Word").into();
            let link = LinkedFile {
                path,
                dirty: true,
                seen,
            };
            self.linked_files
                .extend(self.notes[0].id.clone().map(|id| (id, link)));
            self.persist_current_note();
            if self.save_error.is_none() {
                let _ = std::fs::remove_file(copy);
            }
        }
        if let Ok(st) = &self.store {
            let _ = st.set_meta(COPIES, "{}");
        }
    }

    /// Makes pages for the printer of the Word file that is open, on another thread: that takes a
    /// while in a long file.
    pub fn word_pages(&mut self, ctx: &egui::Context) -> Result<Option<WordPages>, WordError> {
        if self.word.is_none() {
            return Ok(None);
        }
        self.keep_word()?;
        let file = self.library_note().word.as_ref();
        let file = file.and_then(|w| w.data.clone());
        let file = file.ok_or(WordError::Damaged)?;
        let fonts = self.resources.text.borrow().font_system.db().clone();
        let (done, pages) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let work = || freeink_word::pages_to_print(file.to_vec(), fonts, &new_id());
            let _ = done.send(guarded(work));
            ctx.request_repaint();
        });
        Ok(Some(pages))
    }

    /// Tells that something is not possible with a Word file. Returns whether one is open.
    pub fn refuse_for_word(&mut self) -> bool {
        if self.word.is_some() {
            let text = "Save it as a Word file, and export it in Word";
            self.show_toast(self.t(text), None, None);
        }
        self.word.is_some()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::word_tests::word_file;
    use crate::state::tests::app;
    use std::time::Duration;

    fn typed(app: &mut FreeInkApp, text: &str) {
        app.edit_word(Edit::Other, |session| {
            let (start, _) = session.ends("body")?;
            session.insert_text(&start, text)
        })
        .unwrap();
    }

    fn text(app: &FreeInkApp) -> String {
        let session = &app.word.as_ref().expect("an open Word file").session;
        let (from, to) = session.ends("body").unwrap();
        session.text(&from, &to).unwrap()
    }

    fn old_file() -> PathBuf {
        word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>")
    }

    /// A folder for a library, and how to start the app with it.
    fn library() -> (PathBuf, impl Fn() -> FreeInkApp) {
        let folder = std::env::temp_dir().join(format!("freeink-word-{}", new_id()));
        std::fs::create_dir(&folder).unwrap();
        let file = folder.join("freeink.db");
        let start = move || FreeInkApp::with_store(NotebookStore::open_path(&file), Vec::new());
        (folder, start)
    }

    #[test]
    fn a_word_file_is_a_note_that_saves_itself() {
        let (folder, start) = library();
        let path = old_file();
        let before = std::fs::read(&path).unwrap();
        let mut app = start();
        let notes = app.notes.len();
        app.import_path(&path);
        assert_eq!(app.notes.len(), notes + 1);
        assert_eq!(
            app.library_note().title,
            path.file_stem().unwrap().to_str().unwrap()
        );
        typed(&mut app, "new ");
        assert!(app.save_due.unwrap() > Instant::now() + Duration::from_secs(4));
        // Another note, and back.
        assert!(app.switch_note(1) && app.word.is_none());
        assert!(
            app.notes[0].word.as_ref().unwrap().data.is_none(),
            "not in memory"
        );
        assert!(app.switch_note(0));
        assert_eq!(text(&app), "new old");
        app.notes[0].title = "homework".into();
        typed(&mut app, "2 ");
        app.save_pending();
        drop(app);
        let mut app = start();
        assert_eq!(
            (text(&app).as_str(), app.notes.len()),
            ("2 new old", notes + 1)
        );
        assert_eq!(app.library_note().title, "homework");
        assert_eq!(
            std::fs::read(&path).unwrap(),
            before,
            "only saving changes it"
        );
        assert!(app.current_link().unwrap().dirty);
        app.smart_save();
        assert!(!app.current_link().unwrap().dirty);
        // The file again is not a second note.
        app.switch_note(1);
        app.import_path(&path);
        assert_eq!(
            (text(&app).as_str(), app.notes.len()),
            ("2 new old", notes + 1)
        );
        app.linked_files.clear();
        app.import_path(&path);
        assert_eq!(
            (text(&app).as_str(), app.notes.len()),
            ("2 new old", notes + 2)
        );
        app.delete_note(0);
        assert_eq!(
            (text(&app).as_str(), app.notes.len()),
            ("2 new old", notes + 1)
        );
        app.delete_note(0);
        assert!(app.word.is_none());
        drop(app); // Windows deletes no open library
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_word_file_is_printed_as_it_is_on_the_screen() {
        let mut app = app();
        let path = word_file(&"<w:p><w:r><w:t>old</w:t></w:r></w:p>".repeat(120));
        app.import_path(&path);
        std::fs::remove_file(path).unwrap();
        typed(&mut app, "new\n");
        // A line that is not in the document yet.
        let line = r##"{"kind":"stroke","tool":"pen","color":"#1144dd","width":3,"points":[[200,200,0.5],[240,210,0.5]]}"##;
        app.add_word_ink(Arc::new(serde_json::from_str(line).unwrap()));

        let ctx = egui::Context::default();
        let word = app.word_pages(&ctx).unwrap();
        app.open_print_dialog(word);
        assert!(app.pages_to_print().unwrap().is_empty(), "not ready");
        for _ in 0..600 {
            app.receive_word_print(&ctx);
            if app.print_dialog.as_ref().unwrap().word.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(app.pages_to_print().unwrap(), [0, 1, 2]);
        assert_eq!(app.current_note().pages.len(), 3);
        let pages = &app.print_dialog.as_ref().unwrap().pages;
        assert_eq!(pages[0].items.len(), 1);
        let file = &app.library_note().word.as_ref().unwrap().file;
        assert!(app.unsaved.is_empty() || !file.is_empty());

        // The text is that of the document, also what was just typed.
        let first = pages[0].pdf.clone().unwrap();
        let lines = app.resources.pdfs.text(&first).len();
        let second = pages[1].pdf.clone().unwrap();
        assert!(lines > 30 && app.resources.pdfs.text(&second).len() > 30);
    }

    #[test]
    fn a_word_note_goes_into_a_freeink_file_and_a_backup_and_back() {
        let path = old_file();
        let mut app = app();
        app.import_path(&path);
        typed(&mut app, "new ");
        let (single, all) = (path.with_extension("freeink"), path.with_extension("json"));
        app.save_to(&single, false);
        assert!(app.current_link().unwrap().dirty, "it is a copy");
        typed(&mut app, "2 ");
        app.back_up_to(&all);
        for (file, wanted) in [(&single, "new old"), (&all, "2 new old")] {
            let mut other = crate::state::tests::app();
            other.import_path(file);
            other.switch_note(0);
            assert_eq!(text(&other), wanted);
            typed(&mut other, "3 ");
            other.save_pending();
            assert!(other.save_error.is_none());
        }
        for file in [path, single, all] {
            std::fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn the_picture_of_a_page_that_is_gone_can_come_while_ink_waits() {
        let path = word_file(
            r#"<w:p><w:r><w:t>one</w:t></w:r></w:p><w:p><w:r><w:br w:type="page"/><w:t>two</w:t></w:r></w:p>"#,
        );
        let mut app = app();
        app.import_path(&path);
        assert_eq!(app.current_note().pages.len(), 2);
        app.edit_word(Edit::Other, |session| {
            let (start, end) = session.ends("body")?;
            session.delete(&start, &end)
        })
        .unwrap();
        app.current_page_idx = 0;
        let item: Item = serde_json::from_str(
            r##"{"kind":"stroke","color":"#000000","width":3,"points":[[5,5,0.2],[60,12,0.9]]}"##,
        )
        .unwrap();
        app.add_word_ink(Arc::new(item));
        let word = app.word.as_ref().unwrap();
        assert_eq!((word.drawn(0).len(), word.drawn(1).len()), (1, 0));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_word_file_that_another_program_changed_is_not_lost() {
        let path = old_file();
        let theirs = word_file("<w:p><w:r><w:t>theirs</w:t></w:r></w:p>");
        let mut app = app();
        app.import_path(&path);
        // Without edits here, theirs are taken.
        std::fs::copy(&theirs, &path).unwrap();
        app.smart_save();
        assert_eq!(text(&app), "theirs");
        // With some, both stay.
        typed(&mut app, "mine ");
        std::fs::remove_file(&path).unwrap();
        std::fs::rename(old_file(), &path).unwrap();
        let notes = app.notes.len();
        app.smart_save();
        assert_eq!(
            (text(&app).as_str(), app.notes.len()),
            ("mine theirs", notes + 1)
        );
        app.switch_note(1);
        assert_eq!(text(&app), "old");
        app.import_path(&path);
        assert_eq!(text(&app), "mine theirs");
        // What cannot be read is not replaced.
        std::fs::write(&path, "of another program").unwrap();
        typed(&mut app, "2 ");
        app.smart_save();
        assert_eq!(std::fs::read(&path).unwrap(), b"of another program");
        for file in [path, theirs] {
            std::fs::remove_file(file).unwrap();
        }
    }

    #[test]
    fn a_word_note_that_ends_the_app_does_not_do_so_at_every_start() {
        let (folder, start) = library();
        let path = old_file();
        let mut app = start();
        app.import_path(&path);
        let id = app.current_note().id.clone().unwrap();
        // As the app leaves it when it ends while the file is opened.
        app.store
            .as_ref()
            .unwrap()
            .set_meta("opening_note_id", &id)
            .unwrap();
        drop(app);
        let mut app = start();
        assert!(app.word.is_none());
        assert!(app.switch_note(0) && app.word.is_some());
        app.forget_opening();
        drop(app);
        assert!(start().word.is_some());
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn unsaved_edits_of_the_last_version_become_a_note() {
        let (folder, start) = library();
        let (path, edited) = (
            old_file(),
            word_file("<w:p><w:r><w:t>edited</w:t></w:r></w:p>"),
        );
        let name = Sha256::digest(path.as_os_str().as_encoded_bytes());
        let name: String = name[..8].iter().map(|b| format!("{b:02x}")).collect();
        let copy = folder.join(format!("unsaved-{name}.docx"));
        std::fs::rename(&edited, &copy).unwrap();
        let app = start();
        let copies = BTreeMap::from([(&path, fingerprint(&path).ok())]);
        let copies = serde_json::to_string(&copies).unwrap();
        app.store
            .as_ref()
            .unwrap()
            .set_meta("word_copies", &copies)
            .unwrap();
        drop(app);
        for _ in 0..2 {
            let mut app = start();
            assert_eq!((text(&app).as_str(), app.notes.len()), ("edited", 2));
            assert!(app
                .current_link()
                .is_some_and(|l| l.path == path && l.dirty));
            assert!(!copy.exists());
            app.persist_current_note();
        }
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_what_can_be_opened_closes_a_word_file() {
        let path = old_file();
        let mut app = app();
        app.import_path(&path);
        let other = path.with_extension("txt");
        std::fs::write(&other, "text").unwrap();
        let damaged = path.with_extension("pdf");
        std::fs::write(&damaged, "text").unwrap();
        app.import_path(&other);
        app.import_path(&damaged);
        assert!(app.word.is_some());
        for file in [path, other, damaged] {
            std::fs::remove_file(file).unwrap();
        }
    }
}
