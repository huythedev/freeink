//! The notes in the library: open, add, delete, undo and save them.

use eframe::egui::{self, Vec2};
use freeink_core::{HistorySnapshot, Note, Page, PageTemplate};
use freeink_io::IoError;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::{new_id, now_ms, FreeInkApp, PageView, WordDoc};

/// The note that is about to be shown for the first time.
const OPENING: &str = "opening_note_id";

impl FreeInkApp {
    pub fn snapshot(&self) -> HistorySnapshot {
        let n = self.current_note();
        let prev = self.history.last();
        HistorySnapshot {
            pages: n
                .pages
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    if let Some(reused) = prev.and_then(|s| s.pages.get(i)).filter(|s| s.matches(p))
                    {
                        return Arc::clone(reused);
                    }
                    Arc::new(p.into())
                })
                .collect(),
        }
    }

    pub fn push_history(&mut self) {
        if self.word.is_some() {
            // The document has a history of its own.
            return self.write_drawn_ink();
        }
        let snap = self.snapshot();
        self.history.push(snap);
    }

    pub fn can_undo(&self) -> bool {
        let word = self
            .word
            .as_ref()
            .map(|w| w.ink_due.is_some() || w.session.can_undo());
        word.unwrap_or_else(|| self.history.can_undo())
    }

    pub fn can_redo(&self) -> bool {
        let word = self.word.as_ref().map(|w| w.session.can_redo());
        word.unwrap_or_else(|| self.history.can_redo())
    }

    pub fn undo(&mut self) {
        if self.word.is_some() {
            return self.undo_word(false);
        }
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(prev) = self.history.undo(cur) {
            self.restore_snapshot(prev);
        }
    }

    pub fn redo(&mut self) {
        if self.word.is_some() {
            return self.undo_word(true);
        }
        self.commit_text_edit();
        let cur = self.snapshot();
        if let Some(next) = self.history.redo(cur) {
            self.restore_snapshot(next);
        }
    }

    pub(crate) fn restore_snapshot(&mut self, snap: HistorySnapshot) {
        let restored = snap.pages.into_iter().map(|p| {
            let p = Arc::unwrap_or_clone(p);
            Page {
                id: p.id,
                template: p.template,
                items: p.items,
                pdf: p.pdf,
            }
        });
        let before = std::mem::replace(
            &mut self.current_note_mut().pages,
            restored.collect::<Vec<_>>(),
        );
        let now = &self.current_note().pages;
        let mut changed = (0..now.len()).filter(|&i| {
            let old = before.get(i);
            !old.is_some_and(|old| old.same_content(&now[i]))
        });
        let here = self.current_page_idx.min(now.len() - 1);
        // Nothing would seem to happen while a stroke goes away on another page.
        let in_view = now.len() == before.len() && changed.clone().any(|i| i == here);
        let show = changed.next().filter(|_| !in_view);
        self.current_page_idx = here;
        self.selection.clear();
        self.mark_changed();
        self.rebuild_all_pages();
        if let Some(page) = show {
            self.go_to_page(page);
        }
    }

    /// Record an edit. `autosave` writes it after a pause, or some time after the first one.
    pub fn touch_note(&mut self, id: &str) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id.as_deref() == Some(id)) {
            n.modified = now_ms();
        }
        if let Some(link) = self.linked_files.get_mut(id) {
            link.dirty = true;
        }
        if let Some(text) = &mut self.text_edit {
            text.link_was_saved = false; // something else changed
        }
        self.unsaved.insert(id.to_string());
        // A Word file is always written as a whole.
        let (pause, at_last) = if self.word.is_some() {
            (5, 60)
        } else {
            (1, 10)
        };
        let now = Instant::now();
        let since = *self.unsaved_since.get_or_insert(now);
        let due = now + Duration::from_secs(pause);
        self.save_due = Some(due.min(since + Duration::from_secs(at_last)));
    }

    /// Write recent edits once the user pauses, so saving never interrupts writing.
    pub fn autosave(&mut self, ctx: &egui::Context) {
        let Some(due) = self.save_due.filter(|_| self.drawing.is_none()) else {
            return;
        };
        let wait = due.saturating_duration_since(Instant::now());
        if wait.is_zero() || !ctx.input(|i| i.focused) {
            self.save_pending();
        } else {
            ctx.request_repaint_after(wait);
        }
    }

    pub fn touch_current(&mut self) {
        if let Some(id) = self.current_note().id.clone() {
            self.touch_note(&id);
        }
    }

    pub fn mark_changed(&mut self) {
        self.touch_current();
        // What a swipe of the eraser takes goes into the document when it ends.
        if self.before_erasing.is_none() {
            self.save_word_ink();
        }
    }

    pub fn persist_current_note(&mut self) {
        self.unsaved.extend(self.current_note().id.clone());
        self.save_pending();
    }

    /// Write every unsaved note, including ones whose earlier save failed.
    pub fn save_pending(&mut self) {
        if self.unsaved.iter().any(|id| self.is_writing(id)) {
            self.finish_writing();
        }
        let mut error = self.keep_word().err().map(|e| e.to_string());
        let links = self.linked_files.iter();
        let changed: Vec<_> = links.filter(|(_, l)| l.dirty).map(|(id, _)| id).collect();
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&changed)) {
            let _ = st.set_meta("changed_links", &json);
        }
        let links = self.linked_files.iter();
        let versions: HashMap<_, _> = links
            .filter_map(|(id, l)| Some((id, l.seen.as_ref()?)))
            .collect();
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&versions)) {
            let _ = st.set_meta("linked_versions", &json);
        }
        // The text box stays open. Undo still takes the whole text as one step when it closes.
        let typed = self.text_edit.as_ref().map(|text| {
            let mut note = self.current_note().clone();
            text.write_to(&mut note.pages[self.current_page_idx].items);
            note
        });
        for note in &self.notes {
            let Some(id) = note.id.as_deref().filter(|id| self.unsaved.contains(*id)) else {
                continue;
            };
            let link = self.linked_files.get(id).map(|l| l.path.as_path());
            let note = typed.as_ref().filter(|n| n.id == note.id).unwrap_or(note);
            let result = match &self.store {
                Ok(st) => st.save_note(note, link).map_err(|e| e.to_string()),
                Err(e) => Err(e.clone()),
            };
            match result {
                Ok(()) => {
                    self.unsaved.remove(id);
                    let word = note.word.is_some().then(|| id.to_string());
                    self.cloud.saved(word);
                }
                Err(e) => error = Some(e),
            }
        }
        self.unsaved_since = None;
        // A failed save is tried again, but not on every frame.
        self.save_due = error
            .as_ref()
            .map(|_| Instant::now() + Duration::from_secs(5));
        self.save_error = error;
    }

    /// Finish typing and save while the current indices still point at the edited note.
    /// Call before adding, removing or switching notes.
    pub(super) fn finish_edits(&mut self) {
        if self.drawing.is_some() {
            self.discard_gesture(); // or its ink would land in the next note
        }
        self.commit_text_edit();
        self.save_pending();
        self.finish_writing();
    }

    /// Insert a note at the top, open it and save it.
    pub fn add_note(&mut self, mut note: Note) {
        self.finish_edits();
        for page in &mut note.pages {
            page.id.get_or_insert_with(new_id);
        }
        self.unsaved.extend(note.id.clone());
        self.notes.insert(0, note);
        self.activate_note(0);
        self.save_pending();
    }

    /// Returns whether the note is open now.
    pub fn switch_note(&mut self, idx: usize) -> bool {
        if idx >= self.notes.len() || !self.leave_word() {
            return false;
        }
        idx == self.current_note_idx || self.open_note(idx)
    }

    /// A copy of a note with its pages and PDFs, which are not in memory while it is closed.
    pub fn complete_note(&self, idx: usize) -> Result<Note, IoError> {
        let mut note = self.notes[idx].clone();
        if let Ok(st) = &self.store {
            st.open_note(&mut note)?;
        }
        Ok(note)
    }

    /// Open the note, or the first one after it that can be read. There is always an open note.
    pub(super) fn activate_note(&mut self, idx: usize) {
        let count = self.notes.len();
        let mut order = (0..count).map(|i| (idx + i) % count);
        if !order.any(|i| self.open_note(i)) {
            let note = Note::new(new_id(), "Untitled note", PageTemplate::Ruled, now_ms());
            self.unsaved.extend(note.id.clone());
            self.notes.insert(0, note);
            self.open_note(0);
        }
    }

    /// Returns false, and changes nothing, if the note cannot be read.
    pub(super) fn open_note(&mut self, idx: usize) -> bool {
        match self.read_note(idx) {
            Ok(word) => self.show_note(idx, word),
            Err(e) => {
                let title = &self.notes[idx].title;
                self.show_toast(format!("{title}: {e}"), None, None);
                return false;
            }
        }
        true
    }

    /// Reads what is not in memory of a note, and its Word file.
    fn read_note(&mut self, idx: usize) -> Result<Option<WordDoc>, String> {
        let note = &mut self.notes[idx];
        if let Ok(st) = &self.store {
            st.open_note(note).map_err(|e| e.to_string())?;
        }
        let Some(word) = &note.word else {
            return Ok(None);
        };
        let (id, file) = (note.id.clone(), word.data.clone());
        let file = file.ok_or("This note is damaged. It stays untouched in the library.")?;
        // If this ends the app, the next start passes over it.
        if let (Ok(st), Some(id)) = (&self.store, &id) {
            let _ = st.set_meta(OPENING, id);
        }
        let word = self.open_word(id, &file).map_err(|e| e.to_string());
        self.forget_opening();
        word.map(Some)
    }

    /// Shows a note that is in memory, and closes the others.
    pub(super) fn show_note(&mut self, idx: usize, word: Option<WordDoc>) {
        // No picture of the pages of a file may stay.
        let other_pages = self.word.is_some() || word.is_some();
        self.word = word;
        if let Ok(st) = &self.store {
            for (i, note) in self.notes.iter_mut().enumerate() {
                let saved = note.id.as_ref().is_none_or(|id| !self.unsaved.contains(id));
                if i != idx && saved && !note.pages.is_empty() {
                    st.close_note(note);
                }
            }
        }
        self.current_note_idx = idx;
        self.current_page_idx = 0;
        self.history.clear();
        self.selection.clear();
        self.resources.images.clear();
        self.resources.pdfs.clear();
        self.pan = Vec2::ZERO;
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            let _ = st.set_meta("current_note_id", id);
        }
        self.rebuild_all_pages();
        for view in self.views.values_mut().filter(|_| other_pages) {
            *view = PageView::new(view.surface.scale);
        }
        self.learn_linked_version();
    }

    /// Finishes and saves everything before another note is opened. Returns false if the open
    /// Word file has edits that cannot be written: then it must stay open.
    pub fn leave_word(&mut self) -> bool {
        self.finish_edits();
        let lost = self.word.as_ref().is_some_and(|w| w.dirty);
        if let Some(e) = self.save_error.as_ref().filter(|_| lost) {
            self.show_toast(format!("{}: {e}", self.t("Save failed")), None, None);
        }
        !lost
    }

    /// Call this before every frame, and before a note that was just opened is drawn. The library remembers a note from before its first frame
    /// until after it, so that one which crashes the app cannot do so at every start.
    pub fn note_shown(&mut self, ctx: &egui::Context) {
        let id = self.current_note().id.clone();
        let shown = self.shown.0 == id;
        if self.shown != (id.clone(), true) {
            if let Ok(st) = &self.store {
                let id = id.as_deref().filter(|_| !shown);
                let _ = st.set_meta(OPENING, id.unwrap_or_default());
            }
            self.shown = (id, shown);
            ctx.request_repaint();
        }
    }

    /// The app ends without a crash.
    pub fn forget_opening(&self) {
        if let Ok(st) = &self.store {
            let _ = st.set_meta(OPENING, "");
        }
    }

    /// Go on to the next note if the app crashed while it opened this one. Returns its id and title.
    pub(super) fn pass_over_crash(&mut self, idx: &mut usize) -> Option<(Option<String>, String)> {
        let id = self.store.as_ref().ok()?.get_meta(OPENING).ok()??;
        let crashed = self.notes.iter().position(|n| n.id.as_ref() == Some(&id))?;
        if self.notes.len() == 1 {
            let note = Note::new(new_id(), "Untitled note", PageTemplate::Ruled, now_ms());
            self.unsaved.extend(note.id.clone());
            self.notes.push(note);
        }
        *idx = (crashed + 1) % self.notes.len();
        Some((Some(id), self.notes[crashed].title.clone()))
    }

    pub fn create_note(&mut self, title: String, template: PageTemplate) {
        if !self.leave_word() {
            return;
        }
        let note = Note::new(
            new_id(),
            if title.trim().is_empty() {
                "Untitled note".into()
            } else {
                title
            },
            template,
            now_ms(),
        );
        self.add_note(note);
        self.show_toast(self.t("New note created"), None, None);
    }

    pub fn delete_note(&mut self, idx: usize) {
        if idx >= self.notes.len() {
            return;
        }
        self.finish_edits();
        if let (Ok(st), Some(id)) = (&self.store, &self.notes[idx].id) {
            if let Err(e) = st.delete_note(id) {
                self.show_toast(e.to_string(), None, None);
                return; // or it would come back at the next start
            }
        }
        self.cloud.saved(None);
        self.forget_note(idx);
        self.show_toast(self.t("Note deleted"), None, None);
    }

    /// Takes a note out of the list that is not in the library any more.
    pub(super) fn forget_note(&mut self, idx: usize) {
        if let Some(id) = self.notes.remove(idx).id {
            self.linked_files.remove(&id);
            self.unsaved.remove(&id);
        }
        if idx != self.current_note_idx {
            // Another note stays open where it was.
            self.current_note_idx -= usize::from(idx < self.current_note_idx);
            return;
        }
        self.activate_note(0);
        self.persist_current_note();
    }

    /// Save before the window closes. If that fails, ask before anything is lost.
    pub fn may_close(&mut self, ctx: &egui::Context) -> bool {
        if self.drawing.is_some() {
            self.finish_gesture(ctx);
        }
        self.commit_text_edit();
        self.save_pending();
        if self.save_error.is_none() {
            return true;
        }
        let answer = rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Warning)
            .set_title("FreeInk")
            .set_description(
                self.t("Your latest changes could not be saved. Close anyway and lose them?"),
            )
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        answer == rfd::MessageDialogResult::Yes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, has_text, typing};
    use freeink_input::InputSource;
    use freeink_io::NotebookStore;
    use std::collections::HashSet;
    use std::sync::Arc;

    #[test]
    fn edits_are_saved_after_a_pause_and_undo_shares_items() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |_| {}); // starts out unfocused
        let mut app = app();
        let text = |app: &FreeInkApp| {
            let (note, _) = &app.store.as_ref().unwrap().load_all().unwrap().notes[0];
            has_text(note, "new")
        };
        let before = app.current_page().items.clone();
        app.text_edit = typing(None, "new");
        app.commit_text_edit();
        app.autosave(&ctx);
        assert!(!text(&app) && !app.unsaved.is_empty(), "not while editing");

        app.drawing = Some(InputSource::Pen);
        app.save_due = Some(Instant::now());
        app.autosave(&ctx);
        assert!(!text(&app), "never while the pen is down");
        app.drawing = None;
        app.autosave(&ctx);
        assert!(text(&app) && app.unsaved.is_empty() && app.save_due.is_none());

        // Writing without a pause still saves within 10 s of the first change.
        app.mark_changed();
        app.unsaved_since = Instant::now().checked_sub(Duration::from_secs(10));
        app.mark_changed();
        assert!(app.save_due.unwrap() <= Instant::now());

        app.undo();
        let after = &app.current_page().items;
        assert!(before.iter().zip(after).all(|(a, b)| Arc::ptr_eq(a, b)));
    }

    #[test]
    fn unusable_database_is_never_reported_as_saved() {
        let mut app = FreeInkApp::with_store(Err(IoError::Invalid("locked".into())), Vec::new());
        assert!(app.save_error.is_some() && app.toast.is_some());
        app.mark_changed();
        assert!(app.save_error.is_some() && !app.unsaved.is_empty());
    }

    #[test]
    fn earlier_failed_note_is_retried() {
        let mut app = app();
        let store = std::mem::replace(&mut app.store, Err("disk full".into()));
        app.mark_changed();
        let first = app.current_note().id.clone().unwrap();
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(app.save_error.is_some());
        app.store = store;
        app.mark_changed();
        app.save_pending();
        assert!(app.save_error.is_none() && app.unsaved.is_empty());
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved.iter().any(|(n, _)| n.id.as_ref() == Some(&first)));
        assert_eq!(saved.len(), 2);
    }

    #[test]
    fn typed_text_stays_in_its_note() {
        let mut app = app();
        let has_text = |app: &FreeInkApp, i, text| has_text(&app.complete_note(i).unwrap(), text);
        app.text_edit = typing(None, "from create");
        app.create_note("second".into(), PageTemplate::Blank);
        assert!(!has_text(&app, 0, "from create"));
        assert!(has_text(&app, 1, "from create"));

        // Deleting another note shifts indices; the text must still land in "second".
        app.text_edit = typing(None, "from delete");
        app.delete_note(1);
        assert!(has_text(&app, 0, "from delete"));

        app.text_edit = typing(None, "from switch");
        app.add_note(Note::new(new_id(), "third", PageTemplate::Blank, 1));
        assert!(has_text(&app, 1, "from switch"));
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert!(saved
            .iter()
            .any(|(n, _)| super::super::tests::has_text(n, "from switch")));
    }

    #[test]
    fn undo_keeps_a_new_title_and_looking_at_text_changes_nothing() {
        let mut app = app();
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        app.current_note_mut().title = "renamed".into();
        app.undo();
        assert_eq!(app.current_note().title, "renamed");
        assert!(!has_text(app.current_note(), "words"));

        app.redo();
        app.save_pending();
        let id = app.current_page().items.last().unwrap().id();
        let id = id.map(String::from);
        app.text_edit = typing(id, "words");
        app.commit_text_edit();
        assert!(app.unsaved.is_empty());
    }

    #[test]
    fn a_page_keeps_its_id() {
        let mut app = app();
        app.add_note(Note::new(new_id(), "pages", PageTemplate::Ruled, 1));
        app.add_page();
        let ids = |app: &FreeInkApp| -> Vec<_> {
            let pages = app.current_note().pages.iter();
            pages.map(|p| p.id.clone().unwrap()).collect()
        };
        let two = ids(&app);
        assert_ne!(two[0], two[1]);
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        app.undo();
        assert_eq!(ids(&app), two);
        app.delete_page();
        assert_eq!(ids(&app), two[1..]);
        app.undo();
        assert_eq!(ids(&app), two);
        app.duplicate_page();
        let three: HashSet<_> = ids(&app).into_iter().collect();
        assert_eq!(three.len(), 3);
    }

    #[test]
    fn undo_shows_the_page_it_changes() {
        let mut app = app();
        app.push_history();
        let pages = &mut app.current_note_mut().pages;
        pages.resize(6, Page::new(PageTemplate::Ruled));
        app.undo();
        app.redo();
        assert_eq!(app.current_page_idx, 1, "the first new page");
        app.go_to_page(4);
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        app.go_to_page(2);
        app.undo();
        assert_eq!(app.current_page_idx, 4);
        app.redo();
        assert!(has_text(app.current_note(), "words"));
        assert_eq!(app.current_page_idx, 4);

        // Also a deleted page, but not when every page changes.
        app.delete_page();
        app.go_to_page(0);
        app.undo();
        assert_eq!(app.current_page_idx, 4);
        app.push_history();
        for page in &mut app.current_note_mut().pages {
            page.template = PageTemplate::Dots;
        }
        app.go_to_page(2);
        app.undo();
        assert_eq!(app.current_page_idx, 2);
        app.push_history();
        app.undo();
        assert_eq!(app.current_page_idx, 2, "nothing changed");
    }

    #[test]
    fn deleting_another_note_keeps_the_open_one() {
        let mut app = app();
        for title in ["c", "b", "a"] {
            app.create_note(title.into(), PageTemplate::Blank);
        }
        app.switch_note(1);
        app.delete_note(0);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(1);
        assert_eq!(app.current_note().title, "b");
        app.delete_note(0);
        assert_eq!(app.notes.len(), 1);
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert_eq!(saved.len(), 1);
    }

    #[test]
    fn only_the_open_note_is_in_memory() {
        let mut app = app();
        app.text_edit = typing(None, "words");
        app.commit_text_edit();
        let ink = app.current_note().pages.clone();
        for title in ["b", "a"] {
            app.create_note(title.into(), PageTemplate::Dots);
        }
        assert_eq!(app.notes[0].pages.len(), 1);
        assert!(app.notes[1].pages.is_empty() && app.notes[2].pages.is_empty());
        assert_eq!(app.notes[1].summary(), (1, PageTemplate::Dots));

        // A new name for a closed note does not touch its pages.
        app.notes[2].title = "renamed".into();
        let id = app.notes[2].id.clone().unwrap();
        app.touch_note(&id);
        app.save_pending();
        assert!(app.notes[2].pages.is_empty() && app.save_error.is_none());
        assert!(app.switch_note(2));
        assert_eq!(app.current_note().title, "renamed");
        assert_eq!(app.current_note().pages, ink);

        // Opening the open note again, as "Export" in the list does, keeps undo and the place.
        app.push_history();
        assert!(app.switch_note(2) && app.history.can_undo());
    }

    #[test]
    fn a_damaged_note_is_told_and_the_next_one_opens() {
        let path = std::env::temp_dir().join(format!("freeink-app-{}.db", new_id()));
        let mut app = FreeInkApp::with_store(NotebookStore::open_path(&path), Vec::new());
        app.create_note("damaged".into(), PageTemplate::Ruled);
        app.current_note_mut()
            .pages
            .push(Page::new(PageTemplate::Dots));
        app.persist_current_note();
        app.create_note("open".into(), PageTemplate::Ruled);
        let raw = rusqlite::Connection::open(&path).unwrap();
        raw.execute("UPDATE pages SET json = 'x' WHERE n = 1", [])
            .unwrap();
        // It can get another name, which neither touches its pages nor stops the others.
        app.notes[1].title = "still damaged".into();
        let id = app.notes[1].id.clone().unwrap();
        app.touch_note(&id);
        app.save_pending();
        assert!(app.save_error.is_none() && app.unsaved.is_empty());
        let row = "SELECT title || (SELECT json FROM pages WHERE note_id = id AND n = 1)
             FROM notes WHERE id = ?1";
        let row = raw.query_row(row, [&id], |row| row.get::<_, String>(0));
        assert_eq!(row.unwrap(), "still damagedx");
        app.toast = None;
        assert!(!app.switch_note(1) && app.toast.is_some());
        assert_eq!(app.current_note().title, "open");
        // A note that cannot be saved stays in memory.
        let full =
            "CREATE TRIGGER full BEFORE INSERT ON pages BEGIN SELECT RAISE(ABORT, 'full'); END";
        raw.execute_batch(full).unwrap();
        app.push_history();
        app.current_note_mut()
            .pages
            .push(Page::new(PageTemplate::Music));
        app.mark_changed();
        assert!(app.switch_note(2) && app.save_error.is_some());
        assert_eq!(app.notes[0].pages.len(), 2);
        raw.execute_batch("DROP TRIGGER full").unwrap();
        assert!(app.switch_note(0) && app.save_error.is_none());
        assert_eq!(app.current_note().pages.len(), 2);

        // The open note goes, and the damaged one is next in the list.
        app.delete_note(0);
        assert_eq!(app.current_note().title, "Welcome to FreeInk");
        app.delete_note(1);
        assert_eq!(app.current_note().title, "Untitled note");
        assert_eq!((app.notes.len(), app.notes[1].summary().0), (2, 2));
        drop((app, raw));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_note_that_crashes_the_app_does_not_open_at_every_start() {
        let ctx = egui::Context::default();
        let restart =
            |app: FreeInkApp| FreeInkApp::with_store(app.store.map_err(IoError::Invalid), vec![]);
        let mut app = app();
        let bad = app.current_note().id.clone();
        app.note_shown(&ctx);
        app.note_shown(&ctx);
        let mut app = restart(app);
        assert_eq!((app.notes.len(), &app.current_note().id), (1, &bad));

        // It crashes in the first frame, and there is no other note.
        app.note_shown(&ctx);
        let mut app = restart(app);
        assert_eq!(app.notes.len(), 2);
        assert_ne!(app.current_note().id, bad);
        assert!(app.toast.is_some());

        // Opening it again crashes again. Now there is another one.
        let idx = app.notes.iter().position(|n| n.id == bad).unwrap();
        assert!(app.switch_note(idx));
        app.note_shown(&ctx);
        let mut app = restart(app);
        assert_eq!(app.notes.len(), 2);
        assert_ne!(app.current_note().id, bad);

        // The window was closed before the note was there.
        let idx = app.notes.iter().position(|n| n.id == bad).unwrap();
        app.switch_note(idx);
        app.note_shown(&ctx);
        app.forget_opening();
        assert_eq!(restart(app).current_note().id, bad);
    }

    #[test]
    fn history_shares_unchanged_pages_and_preserves_page_ids_across_undo() {
        let mut app = app();
        app.current_note_mut().pages[0].id = Some("p0".into());
        let mut p1 = Page::new(PageTemplate::Ruled);
        p1.id = Some("p1".into());
        app.current_note_mut().pages.push(p1);

        // Two consecutive edits on page 0 must share page 1's Arc<PageSnapshot>.
        app.push_history();
        let first_p1 = Arc::clone(&app.history.last().unwrap().pages[1]);
        app.current_note_mut().pages[0].template = PageTemplate::Dots;
        app.push_history();
        let second_p1 = Arc::clone(&app.history.last().unwrap().pages[1]);
        assert!(Arc::ptr_eq(&first_p1, &second_p1));

        // Undo and redo preserve page IDs so unchanged pages are not rewritten to SQLite.
        app.undo();
        assert_eq!(app.current_note().pages[0].id.as_deref(), Some("p0"));
        assert_eq!(app.current_note().pages[1].id.as_deref(), Some("p1"));
        app.redo();
        assert_eq!(app.current_note().pages[0].id.as_deref(), Some("p0"));
        assert_eq!(app.current_note().pages[1].id.as_deref(), Some("p1"));
    }
}
