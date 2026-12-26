//! Computers with a real server between them. `FREEINK_CLOUD` is the path of the program, which is
//! made with `cargo build` in the repository `freeink-cloud`. Without it, these tests do nothing.

use super::*;
use crate::state::tests::{has_text, typing};
use crate::state::Edit;
use freeink_core::{Page, PageTemplate};
use freeink_io::NotebookStore;
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

pub struct Server {
    program: Child,
    address: String,
    folder: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn new_folder() -> PathBuf {
    let name = format!("freeink-app-cloud-{}", crate::state::new_id());
    let folder = std::env::temp_dir().join(name);
    std::fs::create_dir(&folder).unwrap();
    folder
}

impl Server {
    fn start() -> Option<Self> {
        let program = std::env::var_os("FREEINK_CLOUD")?;
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        let place = free.local_addr().unwrap().to_string();
        drop(free);
        let folder = new_folder();
        let program = Command::new(program)
            .arg("serve")
            .env("FREEINK_DATA", &folder)
            .env("FREEINK_BIND", &place)
            .env("FREEINK_REGISTRATION", "open")
            .env("FREEINK_LOG", "error")
            .spawn()
            .unwrap();
        for _ in 0..500 {
            if TcpStream::connect(&place).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Some(Self {
            program,
            address: format!("http://{place}"),
            folder,
        })
    }
}

pub struct Computer {
    app: FreeInkApp,
    pub folder: PathBuf,
}

impl Drop for Computer {
    fn drop(&mut self) {
        self.app.store = Err("closed".into());
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The app as it starts with the library in this folder.
pub fn open(folder: &Path) -> FreeInkApp {
    let store = NotebookStore::open_path(folder.join("freeink.db"));
    FreeInkApp::with_store(store, Vec::new())
}

impl Computer {
    fn new() -> Self {
        let folder = new_folder();
        let app = open(&folder);
        Self { app, folder }
    }

    fn enter(&mut self, server: &Server, way: cloud::Way, password: &str) {
        self.app.cloud.entry = Entry {
            way,
            server: server.address.clone(),
            user: "huy".into(),
            password: password.into(),
            code: self.app.cloud.entry.code.clone(),
            ..Entry::default()
        };
        self.app.enter_cloud();
        self.answer();
    }

    fn answer(&mut self) {
        while self.app.cloud.is_asking() {
            self.app.take_cloud_answer();
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Looks for changes until the thread is done, or waits because the note is in use.
    fn look(&mut self) {
        if !self.app.cloud.is_working() {
            self.app.save_pending();
            self.app.start_cloud(false);
        }
        while self.app.cloud.is_working() {
            self.app.take_cloud_news();
            if self.app.cloud.question.is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(self.app.cloud.failures, 0, "{:?}", self.app.cloud.problems);
        self.is_like_its_library();
    }

    /// The next save writes only what changes from now on, so both must be the same.
    fn is_like_its_library(&self) {
        let app = &self.app;
        let store = NotebookStore::open_path(self.folder.join("freeink.db")).unwrap();
        let all = store.load_all().unwrap().notes;
        assert_eq!(all.len(), app.notes.len());
        for (there, _) in &all {
            let here = app.notes.iter().find(|n| n.id == there.id).unwrap();
            assert_eq!(here.title, there.title);
            assert_eq!(here.modified, there.modified);
            assert_eq!(here.summary(), there.summary());
            let file = |n: &Note| n.word.as_ref().map(|w| w.file.clone());
            assert_eq!(file(here), file(there));
            if !here.pages.is_empty() {
                let mut here = here.clone();
                here.set_files(&Default::default());
                assert_eq!(here.pages, there.pages);
            }
        }
    }

    fn open(&mut self, title: &str) {
        let idx = self.app.notes.iter().position(|n| n.title == title);
        assert!(self.app.switch_note(idx.expect(title)));
    }

    fn write(&mut self, text: &str) {
        self.app.text_edit = typing(None, text);
        self.app.commit_text_edit();
    }

    /// The texts on each page of the open note, in the order of the alphabet.
    fn pages(&self) -> Vec<String> {
        let texts = |page: &Page| {
            let text = |item: &std::sync::Arc<_>| match &**item {
                freeink_core::Item::Text { text, .. } => text.clone(),
                _ => "?".into(),
            };
            let mut texts: Vec<String> = page.items.iter().map(text).collect();
            texts.sort();
            texts.join(" ")
        };
        self.app.current_note().pages.iter().map(texts).collect()
    }

    fn titles(&self) -> Vec<&str> {
        let mut titles: Vec<_> = self.app.notes.iter().map(|n| n.title.as_str()).collect();
        titles.sort();
        titles
    }
}

/// Two computers with the same account and an open note on both, which has a page with `a`.
pub fn two_computers() -> Option<(Server, [Computer; 2])> {
    let server = Server::start()?;
    let mut both = [Computer::new(), Computer::new()];
    let [first, second] = &mut both;
    first
        .app
        .create_note("Chemistry".into(), PageTemplate::Ruled);
    first.write("a");
    first.enter(&server, cloud::Way::Create, "correct horse");
    assert_eq!(first.app.cloud.error, None);
    first.look();
    second.enter(&server, cloud::Way::SignIn, "correct horse");
    second.look();
    // The welcome note of another computer stays there.
    assert_eq!(second.titles(), ["Chemistry", "Welcome to FreeInk"]);
    second.open("Chemistry");
    assert_eq!(second.pages(), ["a"]);
    Some((server, both))
}

#[test]
fn the_open_note_takes_over_what_another_computer_wrote() {
    let Some((_server, [mut first, mut second])) = two_computers() else {
        return;
    };
    // Both write before they hear from each other.
    first.write("b");
    second.write("c");
    first.look();
    second.look();
    first.look();
    for computer in [&mut first, &mut second] {
        assert_eq!(computer.pages(), ["a b c"]);
        assert!(computer.app.unsaved.is_empty());
    }
    // Undo takes back only what was done here.
    second.app.undo();
    assert_eq!(second.pages(), ["a b"]);
    second.app.redo();
    second.app.undo();
    second.look();
    first.look();
    assert_eq!(first.pages(), ["a b"]);
    first.app.undo();
    assert_eq!(first.pages(), ["a"]);
    first.app.redo();

    // A page before the one in view. The view stays, and so does what is selected.
    let item = second.app.current_page().items[0].id().unwrap().to_string();
    second.app.selection.insert(item.clone());
    let top = second.app.page_top(0) + second.app.pan.y;
    let pages = &mut first.app.current_note_mut().pages;
    let mut page = Page::new(PageTemplate::Blank);
    page.id = Some(crate::state::new_id());
    pages.insert(0, page);
    first.app.mark_changed();
    first.write("d");
    first.look();
    second.look();
    assert_eq!(second.pages(), ["d", "a b"]);
    assert_eq!(second.app.current_page_idx, 1);
    assert_eq!(second.app.page_top(1) + second.app.pan.y, top);
    assert!(second.app.selection.contains(&item));

    // Nothing happens to the note while somebody types in it.
    first.write("e");
    first.look();
    second.app.text_edit = typing(None, "f");
    second.look();
    second.look();
    assert_eq!(second.pages(), ["d", "a b"]);
    second.app.commit_text_edit();
    second.look();
    first.look();
    let both = [first.pages(), second.pages()];
    assert_eq!(both[0], both[1]);
    assert!(both[0].concat().contains('e') && both[0].concat().contains('f'));
}

#[test]
fn closed_notes_change_and_go_away() {
    let Some((_server, [mut first, mut second])) = two_computers() else {
        return;
    };
    second.open("Welcome to FreeInk");
    first.app.notes[0].title = "Physics".into();
    first.app.touch_current();
    first.write("b");
    first.app.add_page();
    first.look();
    second.look();
    assert_eq!(second.titles(), ["Physics", "Welcome to FreeInk"]);
    let physics = second.app.notes.iter().find(|n| n.title == "Physics");
    assert_eq!(physics.unwrap().summary().0, 2);
    second.open("Physics");
    assert_eq!(second.pages(), ["a b", ""]);

    // It is open on both, and one of them deletes it.
    second.app.delete_note(second.app.current_note_idx);
    second.look();
    first.look();
    assert_eq!(first.titles(), ["Welcome to FreeInk"]);
    assert_eq!(first.app.current_note().title, "Welcome to FreeInk");
    let toast = first.app.toast.take().unwrap().message;
    assert!(toast.contains("Physics"), "{toast}");

    // Somebody writes into the welcome note now, so it is a note like others.
    first.write("mine");
    first.look();
    second.look();
    assert_eq!(second.titles().len(), 2);
    second.look();
    first.look();
    assert_eq!(first.titles().len(), 1, "that of the second is untouched");
}

#[test]
fn a_word_file_waits_while_it_is_open() {
    let Some((_server, [mut first, mut second])) = two_computers() else {
        return;
    };
    let file = crate::canvas::word_tests::word_file("<w:p><w:r><w:t>old</w:t></w:r></w:p>");
    let title = file.file_stem().unwrap().to_str().unwrap().to_string();
    first.app.add_word(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let write = |computer: &mut Computer, text: &str| {
        let written = computer.app.edit_word(Edit::Other, |session| {
            let (start, _) = session.ends("body")?;
            session.insert_text(&start, text)
        });
        written.unwrap();
    };
    let text = |computer: &Computer| {
        let session = &computer.app.word.as_ref().unwrap().session;
        let (from, to) = session.ends("body").unwrap();
        session.text(&from, &to).unwrap()
    };
    // It was changed only just now, so it is not sent before it is closed.
    first.look();
    second.look();
    assert_eq!(second.titles().len(), 2);
    first.open("Chemistry");
    first.look();
    second.look();
    second.open(&title);
    assert_eq!(text(&second), "old");

    // Another version comes while it is open.
    first.open(&title);
    write(&mut first, "new ");
    first.open("Chemistry");
    first.look();
    second.look();
    assert_eq!(text(&second), "new old");

    // Two versions cannot be one.
    first.open(&title);
    write(&mut first, "A");
    write(&mut second, "B");
    first.open("Chemistry");
    second.open("Chemistry");
    first.look();
    second.look();
    let other = format!("{title} (other version)");
    assert!(second.titles().contains(&&*other));
    let toast = second.app.toast.take().unwrap().message;
    assert!(toast.contains(&title), "{toast}");
    second.open(&title);
    assert_eq!(text(&second), "Anew old");
    second.open(&other);
    assert_eq!(text(&second), "Bnew old");
}

#[test]
fn the_cloud_can_be_left_and_entered_again() {
    let Some((server, [mut first, mut second])) = two_computers() else {
        return;
    };
    let library = second.folder.join("freeink.db");
    let file = second.folder.join("cloud").join("account.json");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::fs::metadata(file.parent().unwrap()).unwrap();
        assert_eq!(folder.permissions().mode() & 0o777, 0o700);
    }
    let is_on = || freeink_library::is_on(&NotebookStore::connect(&library).unwrap()).unwrap();

    // The first computer sends the second one away.
    first.app.ask_details();
    first.answer();
    let details = first.app.cloud.details.take().unwrap();
    assert_eq!(details.sessions.len(), 2);
    let other = details.sessions.iter().find(|s| !s.current).unwrap();
    first.app.sign_out_device(other.id);
    first.answer();
    assert_eq!(first.app.cloud.details.as_ref().unwrap().sessions.len(), 1);
    second.write("b");
    second.app.save_pending();
    second.app.start_cloud(false);
    while second.app.cloud.is_working() {
        second.app.take_cloud_news();
    }
    assert!(!second.app.cloud.is_on() && second.app.toast.is_some());
    let app = open(&second.folder);
    assert!(app.cloud.account.is_some() && !app.cloud.is_on());

    // A wrong password, then the code instead of it.
    second.enter(&server, cloud::Way::SignIn, "wrong password");
    let error = second.app.cloud.error.clone().unwrap();
    assert_eq!(error, "The user name or the password is wrong");
    second.app.cloud.entry.code = first.app.cloud.code.clone().unwrap().to_lowercase();
    second.enter(&server, cloud::Way::Recover, "battery staple");
    assert_eq!(second.app.cloud.error, None);
    second.look();
    first.look();
    assert_eq!(first.pages(), ["a b"]);

    // Leaving takes everything away but the notes.
    assert!(is_on() && file.exists());
    second.app.turn_cloud_off();
    second.answer();
    assert_eq!(second.app.cloud.error, None);
    assert!(!is_on() && !file.exists());
    assert_eq!(second.pages(), ["a b"]);
    second.write("c");
    second.app.save_pending();
    first.app.ask_details();
    first.answer();
    assert_eq!(first.app.cloud.details.as_ref().unwrap().sessions.len(), 1);
    second.enter(&server, cloud::Way::SignIn, "battery staple");
    second.look();
    first.look();
    assert_eq!(first.pages(), ["a b c"]);
    assert_eq!(second.titles(), first.titles());
}

#[test]
fn the_last_changes_leave_with_the_app() {
    let Some((server, [mut first, mut second])) = two_computers() else {
        return;
    };
    first.write("b");
    first.app.save_pending();
    assert!(first.app.cloud.has_unsent());
    first.app.finish_cloud();
    assert!(!first.app.cloud.has_unsent());
    // Written so late that it was not even saved.
    first.write("late");
    eframe::App::on_exit(&mut first.app);
    second.look();
    assert_eq!(second.pages(), ["a b late"]);
    // Without a connection the app ends at once, and the next start sends them.
    drop(server);
    first.write("c");
    first.app.save_pending();
    let start = Instant::now();
    first.app.finish_cloud();
    assert!(start.elapsed() < Duration::from_secs(5));
    assert!(first.app.cloud.has_failed() && has_text(first.app.current_note(), "c"));
}
