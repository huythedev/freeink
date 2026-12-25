//! Takes over the notes of the old Electron app.

use freeink_core::{Language, Note, ValidatedBackup};
use freeink_io::load_freeink_file;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

use super::{new_id, FreeInkApp};

/// Names the notes in a folder that the old Electron app wrote for this one.
pub const OLD_LIBRARY: &str = "library.json";

#[derive(Deserialize)]
struct OldLibrary {
    notes: Vec<OldNote>,
    current: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
struct OldNote {
    file: String,
    id: String,
    title: String,
    created: i64,
    modified: i64,
}

impl FreeInkApp {
    /// Take over the notes of the old Electron app. Doing it again adds only what changed since.
    pub(super) fn import_old_notes(&mut self, dir: &Path) {
        let library = std::fs::read(dir.join(OLD_LIBRARY)).map_err(|e| e.to_string());
        let library = library.and_then(|json| {
            serde_json::from_slice::<OldLibrary>(&json).map_err(|e| e.to_string())
        });
        let mut moved = 0;
        let mut failed = Vec::new();
        let error = match library {
            Ok(library) => {
                moved = self.add_old_notes(dir, library, &mut failed);
                self.save_error.clone()
            }
            Err(e) => Some(e),
        };
        let report = serde_json::json!({ "moved": moved, "failed": failed, "error": error });
        self.old_notes_report = Some((dir.join("result.json"), report.to_string()));
        if let Some(e) = error {
            self.show_toast(format!("Save failed: {e}"), None, None);
        } else {
            let text = "{count} notes moved from the old FreeInk";
            self.show_toast(self.tf(text, "count", moved), None, None);
        }
    }

    fn add_old_notes(
        &mut self,
        dir: &Path,
        library: OldLibrary,
        failed: &mut Vec<String>,
    ) -> usize {
        self.finish_edits();
        let store = self.store.as_ref().ok();
        let meta = |key: &str| store.and_then(|st| st.get_meta(key).ok()?);
        // When each old note was last changed at the time it was taken over.
        let mut seen: HashMap<String, i64> = meta("old_notes")
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default();
        let untouched_welcome = matches!(self.notes.as_slice(),
            [n] if n.title == self.t("Welcome to FreeInk") && n.created == n.modified);
        if meta("settings").is_none() {
            self.lang = Language::from_code(library.lang.as_deref().unwrap_or("en"));
        }
        let open = self.current_note().id.clone();
        let mut current = None;
        let mut moved = 0;
        for old in library.notes.into_iter().rev() {
            if seen.get(&old.id) == Some(&old.modified) {
                continue;
            }
            let name = Path::new(&old.file).file_name().unwrap_or_default();
            let mut note = match load_freeink_file(&dir.join(name)) {
                Ok(ValidatedBackup::Note(note)) => note,
                Ok(_) => continue,
                Err(e) => {
                    failed.push(format!("{}: {e}", old.title));
                    continue;
                }
            };
            // A note that was taken over before and changed in the old app since is a second note.
            let taken = |n: &Note| n.id.as_deref() == Some(old.id.as_str());
            let id = if seen.contains_key(&old.id) || self.notes.iter().any(taken) {
                new_id()
            } else {
                old.id.clone()
            };
            if library.current.as_ref() == Some(&old.id) {
                current = Some(id.clone());
            }
            note.id = Some(id.clone());
            note.created = old.created;
            note.modified = old.modified;
            self.unsaved.insert(id);
            self.notes.insert(0, note);
            seen.insert(old.id, old.modified);
            moved += 1;
        }
        if moved == 0 {
            return 0;
        }
        self.save_pending();
        if self.save_error.is_none() {
            if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&seen)) {
                let _ = st.set_meta("old_notes", &json);
            }
            if untouched_welcome {
                if let (Ok(st), Some(id)) = (&self.store, self.notes.pop().and_then(|n| n.id)) {
                    let _ = st.delete_note(&id);
                }
            }
        }
        let show = current.or(open);
        let idx = self.notes.iter().position(|n| n.id == show);
        self.activate_note(idx.unwrap_or(0));
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use freeink_core::{Page, PageTemplate};
    use freeink_io::save_note_file;

    #[test]
    fn notes_of_the_old_app_move_over_once() {
        let dir = std::env::temp_dir().join(format!("freeink-old-{}", new_id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |notes: &[(&str, i64)]| {
            let list: Vec<_> = notes
                .iter()
                .map(|(title, modified)| {
                    let mut note = Note::new("x".into(), *title, PageTemplate::Dots, 5);
                    note.pages.push(Page::new(PageTemplate::Music));
                    save_note_file(&dir.join(format!("{title}.freeink")), &note).unwrap();
                    serde_json::json!({ "file": format!("{title}.freeink"), "id": format!("id-{title}"),
                        "title": title, "created": 5, "modified": modified })
                })
                .collect();
            let json = serde_json::json!({ "notes": list, "current": "id-hai", "lang": "vi" });
            std::fs::write(dir.join(OLD_LIBRARY), json.to_string()).unwrap();
        };
        write(&[("một", 10), ("hai", 20)]);
        let mut app = app();
        app.import_path(&dir);
        let titles = |app: &FreeInkApp| -> Vec<String> {
            app.notes.iter().map(|n| n.title.clone()).collect()
        };
        assert_eq!(titles(&app), ["một", "hai"], "the welcome note is replaced");
        assert_eq!(app.current_note().title, "hai");
        assert_eq!((app.lang, app.current_note().modified), (Language::Vi, 20));
        let report = &app.old_notes_report.as_ref().unwrap().1;
        assert!(report.contains("\"moved\":2") && report.contains("\"error\":null"));
        let saved = app.store.as_ref().unwrap().load_all().unwrap().notes;
        assert_eq!(saved.len(), 2);
        assert!(saved.iter().all(|(n, _)| n.pages.len() == 2));

        // Again: nothing twice, not even a note deleted here, but a later change is kept.
        app.delete_note(0);
        app.import_path(&dir);
        assert_eq!(titles(&app), ["hai"]);
        write(&[("một", 10), ("hai", 30)]);
        app.import_path(&dir);
        assert_eq!(titles(&app), ["hai", "hai"]);
        assert_ne!(app.notes[0].id, app.notes[1].id);

        // A damaged file is reported and does not stop the others.
        write(&[("ba", 1), ("tư", 1)]);
        std::fs::write(dir.join("ba.freeink"), "{").unwrap();
        app.import_path(&dir);
        assert_eq!(titles(&app), ["tư", "hai", "hai"]);
        assert!(app.old_notes_report.as_ref().unwrap().1.contains("ba: "));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
