//! The work with FreeInk Cloud, on threads of its own: the network, the encryption and the library.
//! `state/cloud.rs` begins it, and answers when it wants to write a note.

use crate::updater::CURRENT_VERSION;
use freeink_core::{Item, Page};
use freeink_io::{IoError, NotebookStore};
use freeink_library::{Gate, Notebook, Release};
use freeink_sync::api::{Api, Http, Request, Secret};
use freeink_sync::client::{Change, Client, Report};
use freeink_sync::content::Reader;
use freeink_sync::crypto::Key;
use freeink_sync::wire::{self, MANIFEST, PROTOCOL};
use freeink_sync::Error;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use uuid::Uuid;

/// No answer is larger: a list of changes, or one object.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// Who is signed in on this computer. It has a file of its own, because copies of the library go to
/// other places.
#[derive(Clone, Serialize, Deserialize)]
pub struct Account {
    pub server: String,
    pub user: String,
    key: String,
    /// `None` after the session ended: sign in again.
    pub token: Option<String>,
}

fn account_file(library: &Path) -> PathBuf {
    library.with_file_name("cloud").join("account.json")
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Library(error.to_string())
}

impl Account {
    pub fn load(library: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(account_file(library)).ok()?).ok()
    }

    pub fn save(&self, library: &Path) -> Result<(), IoError> {
        let file = account_file(library);
        let mut folder = std::fs::DirBuilder::new();
        folder.recursive(true);
        // Whoever has the key can read all notes in the cloud. On Windows the folder of the
        // library belongs to the user already.
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut folder, 0o700);
        folder.create(file.with_file_name(""))?;
        freeink_io::write_atomic(&file, &serde_json::to_vec(self)?)
    }

    fn api(&self, stop: &Arc<AtomicBool>) -> Api<Net> {
        Api::new(Net::new(&self.server, stop), self.token.clone())
    }
}

/// The address of a server as somebody typed it. Only on this computer it works without encryption.
fn address(typed: &str) -> Option<String> {
    let typed = typed.trim().trim_end_matches('/');
    let address = match typed.contains("://") {
        true => typed.to_string(),
        false => format!("https://{typed}"),
    };
    let (kind, rest) = address.split_once("://")?;
    let host = rest.split('/').next()?;
    let name = host.rsplit_once(':').map_or(host, |(name, _)| name);
    let is_here = ["localhost", "127.0.0.1", "[::1]"].contains(&name);
    let is_good = !name.is_empty() && !address.contains(['@', ' ', '?', '#']);
    (is_good && (kind == "https" || kind == "http" && is_here)).then_some(address)
}

struct Net {
    agent: ureq::Agent,
    server: String,
    stop: Arc<AtomicBool>,
}

impl Net {
    fn new(server: &str, stop: &Arc<AtomicBool>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .user_agent(&format!("FreeInk/{CURRENT_VERSION}"))
            .timeout_connect(Duration::from_secs(10))
            .timeout_read(Duration::from_secs(60))
            .timeout_write(Duration::from_secs(60))
            // Nothing may go to an address that the user did not type.
            .redirects(0)
            .build();
        Self {
            agent,
            server: server.into(),
            stop: stop.clone(),
        }
    }
}

impl Http for Net {
    fn send(&mut self, request: Request) -> Result<(u16, Vec<u8>), String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err("stopped".into());
        }
        let address = format!("{}{}", self.server, request.path);
        let mut call = self.agent.request(request.method, &address);
        if let Some(token) = request.token {
            call = call.set("Authorization", &format!("Bearer {token}"));
        }
        let sent = match request.body.is_empty() {
            true => call.call(),
            false => call.send_bytes(&request.body),
        };
        let answer = match sent {
            Ok(answer) | Err(ureq::Error::Status(_, answer)) => answer,
            Err(e) => return Err(e.to_string()),
        };
        let status = answer.status();
        let mut body = Vec::new();
        let mut reader = answer.into_reader().take(MAX_ANSWER + 1);
        reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
        if body.len() as u64 > MAX_ANSWER {
            return Err("the answer is too long".into());
        }
        Ok((status, body))
    }
}

/// What this version makes of pages and items.
struct Types;

fn as_saved<T: Serialize + DeserializeOwned>(json: &Value) -> Option<Value> {
    let read = T::deserialize(json).ok()?;
    // As text, because numbers of 32 bits look different there.
    serde_json::from_str(&serde_json::to_string(&read).ok()?).ok()
}

impl Reader for Types {
    fn page(&self, page: &Value) -> Option<Value> {
        as_saved::<Page>(page)
    }

    fn item(&self, item: &Value) -> Option<Value> {
        as_saved::<Item>(item)
    }
}

/// The thread waits until it may write a note. Say whether the note is open, or drop this to refuse.
pub struct Question {
    pub note: String,
    pub is_open: Sender<bool>,
    /// Closed without a message if nothing was written.
    pub written: Receiver<Written>,
}

pub enum Written {
    Deleted,
    Changed(Changed),
    /// Read the whole note again.
    All,
}

/// An open note after a change from another device.
pub struct Changed {
    pub title: String,
    pub created: i64,
    pub modified: i64,
    pub word: Option<String>,
    /// All pages in their order. `None` is as before.
    pub pages: Vec<(String, Option<Page>)>,
}

fn written(change: Option<&Change>) -> Written {
    let Some(change) = change else {
        return Written::All;
    };
    if change.delete {
        return Written::Deleted;
    }
    changed(change).map_or(Written::All, Written::Changed)
}

fn changed(change: &Change) -> Option<Changed> {
    let docs: HashMap<_, _> = change.local.iter().map(|(part, doc)| (part, doc)).collect();
    let manifest = docs.get(&MANIFEST)?;
    let page = |id: &Value| {
        let id: Uuid = id.as_str()?.parse().ok()?;
        let page = docs.get(&id).map(|doc| Page::deserialize(*doc));
        let mut page = page.transpose().ok()?;
        if let Some(page) = &mut page {
            page.id = Some(id.to_string());
        }
        Some((id.to_string(), page))
    };
    Some(Changed {
        title: manifest["title"].as_str()?.into(),
        created: manifest["created"].as_f64()? as i64,
        modified: change.modified,
        word: manifest["word"].as_str().map(String::from),
        pages: (manifest["pages"].as_array()?.iter().map(page)).collect::<Option<_>>()?,
    })
}

pub enum News {
    MayWrite(Question),
    /// The library has a note that the app does not know.
    New,
    Done(Result<Report, Error>),
}

/// Brings changes in both directions, once.
pub struct Job {
    pub library: PathBuf,
    pub account: Account,
    /// The notes that the app has in its list.
    pub known: HashSet<Uuid>,
    /// Not sent until somebody writes in them.
    pub leave_out: Vec<Uuid>,
    /// Not sent this time.
    pub later: HashSet<Uuid>,
    /// Behind the title of a Word file that was changed on two devices.
    pub other_version: String,
}

pub struct Working {
    pub news: Receiver<News>,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Working {
    /// It ends as soon as it can.
    pub fn stop(self) -> JoinHandle<()> {
        self.stop.store(true, Ordering::Relaxed);
        self.thread
    }
}

impl Job {
    pub fn start(self, wake: Wake) -> Working {
        let (tell, news) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let thread = std::thread::spawn(move || {
            let done = self.run(tell.clone(), wake.clone(), &stopped);
            let _ = tell.send(News::Done(done));
            drop(tell);
            wake();
        });
        Working { news, stop, thread }
    }

    fn run(
        mut self,
        tell: Sender<News>,
        wake: Wake,
        stop: &Arc<AtomicBool>,
    ) -> Result<Report, Error> {
        let conn = NotebookStore::connect(&self.library).map_err(failed)?;
        if !freeink_library::is_on(&conn).map_err(failed)? {
            freeink_library::turn_on(&conn, &self.leave_out).map_err(failed)?;
        }
        let key = Key::from_text(&self.account.key)?;
        let gate = gate(std::mem::take(&mut self.known), tell, wake);
        let mut library = Notebook::new(conn, key.clone(), gate);
        library.other_version = self.other_version;
        library.later = self.later;
        Client {
            library: &mut library,
            api: &mut self.account.api(stop),
            reader: &Types,
            key: &key,
            program: CURRENT_VERSION,
        }
        .sync()
    }
}

/// Asks the app before a note is written that it knows.
fn gate(known: HashSet<Uuid>, tell: Sender<News>, wake: Wake) -> Gate {
    let known = RefCell::new(known);
    Box::new(move |note, change| {
        let wake = wake.clone();
        // A note from here gets its ids first, without a change. So this one comes from elsewhere.
        if known.borrow_mut().insert(note) && change.is_some() {
            let tell = tell.clone();
            return Ok(Box::new(move |written| {
                if written {
                    let _ = tell.send(News::New);
                    wake();
                }
            }));
        }
        let (is_open, answer) = channel();
        let (done, was_written) = channel();
        let question = Question {
            note: note.to_string(),
            is_open,
            written: was_written,
        };
        let refused = || Error::Library("The note is in use".into());
        tell.send(News::MayWrite(question)).map_err(|_| refused())?;
        wake();
        let is_open = answer.recv().map_err(|_| refused())?;
        // Read here, so that the window waits less. What is not open is only listed.
        let change = is_open.then(|| written(change));
        Ok(Box::new(move |written| {
            if written {
                let _ = done.send(change.unwrap_or(Written::All));
            }
            drop(done);
            wake();
        }) as Release)
    })
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    #[default]
    SignIn,
    Create,
    /// With the recovery code, because the password is forgotten.
    Recover,
}

/// What somebody typed to get into an account.
#[derive(Default, Clone)]
pub struct Entry {
    pub way: Way,
    pub server: String,
    pub user: String,
    /// The new one, except to sign in.
    pub password: String,
    pub invite: String,
    pub code: String,
}

/// Signs in or up. Returns the recovery code of a new account.
pub fn enter(entry: &Entry, library: &Path) -> Result<(Account, Option<String>), Error> {
    let server = address(&entry.server);
    let server = server.ok_or_else(|| failed("This is not the address of a server"))?;
    let mut api = Api::new(Net::new(&server, &Arc::default()), None);
    let [oldest, newest] = api.server()?.protocol;
    if !(oldest..=newest).contains(&PROTOCOL) {
        return Err(failed(
            "This FreeInk and the server do not fit together. Update both.",
        ));
    }
    let device = match std::env::consts::OS {
        "macos" => "Mac",
        "windows" => "Windows",
        _ => "Linux",
    };
    let (user, password) = (entry.user.trim(), &*entry.password);
    let mut code = None;
    let access = match entry.way {
        Way::SignIn => api.sign_in(user, password, device)?,
        Way::Create => {
            let invite = Some(entry.invite.trim().to_string()).filter(|i| !i.is_empty());
            let (access, new) = api.register(user, password, invite, device)?;
            code = Some(new);
            access
        }
        Way::Recover => {
            let access = api.recover(user, &entry.code, device)?;
            let secret = Secret::RecoveryCode(&entry.code);
            api.set_password(user, secret, password, &access.key, false)?;
            access
        }
    };
    let account = Account {
        server,
        user: user.into(),
        key: access.key.to_text(),
        token: Some(access.token),
    };
    // What the library remembers belongs to one account.
    if Account::load(library).is_none_or(|old| old.key != account.key) {
        forget_position(library)?;
    }
    account.save(library).map_err(failed)?;
    Ok((account, code))
}

fn forget_position(library: &Path) -> Result<(), Error> {
    let conn = NotebookStore::connect(library).map_err(failed)?;
    if freeink_library::is_on(&conn).map_err(failed)? {
        freeink_library::turn_off(&conn).map_err(failed)?;
    }
    Ok(())
}

/// The space and the devices of an account.
pub fn ask(account: &Account) -> Result<wire::Account, Error> {
    account.api(&Arc::default()).account()
}

pub fn sign_out(account: &Account, session: i64) -> Result<wire::Account, Error> {
    let mut api = account.api(&Arc::default());
    api.end_session(session)?;
    api.account()
}

/// The notes stay on this computer and in the cloud.
pub fn turn_off(account: &Account, library: &Path) -> Result<(), Error> {
    forget_position(library)?;
    std::fs::remove_file(account_file(library)).map_err(failed)?;
    // Without a connection the session ends by itself some day. Nobody has its token any more.
    if let Ok(answer) = ask(account) {
        if let Some(here) = answer.sessions.iter().find(|s| s.current) {
            let _ = account.api(&Arc::default()).end_session(here.id);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_works_without_encryption() {
        for (typed, expected) in [
            (" notes.example.org/ ", Some("https://notes.example.org")),
            ("https://example.org/ink", Some("https://example.org/ink")),
            ("http://localhost:8080", Some("http://localhost:8080")),
            ("http://127.0.0.1:8080", Some("http://127.0.0.1:8080")),
            ("http://notes.example.org", None),
            ("http://localhost.example.org", None),
            ("http://localhost@example.org", None),
            ("ftp://example.org", None),
            ("", None),
        ] {
            assert_eq!(address(typed).as_deref(), expected, "{typed}");
        }
    }

    /// A difference would count as something that only a newer FreeInk knows.
    #[test]
    fn pages_and_items_are_read_as_they_were_saved() {
        let mask = serde_json::json!({"width": 12.3, "points": [{"x": 0.1, "y": 7.7, "p": 0.3}]});
        let items = serde_json::json!([
            {"kind": "stroke", "id": "a", "tool": "pencil", "color": "#262e3a", "width": 2.7,
                "points": [{"x": 1.1, "y": 2.2, "p": 0.7}, {"x": 3.3, "y": 1e-7, "p": 1}],
                "erasures": [mask]},
            {"kind": "shape", "id": "b", "shape": "arrow", "x": 1, "y": 2, "x2": 3.3, "y2": 4,
                "color": "#262e3a", "width": 3},
            {"kind": "text", "id": "c", "text": "Chào", "x": 0.1, "y": 9, "font": "Arial"},
            {"kind": "image", "id": "d", "src": "data:,", "x": 1, "y": 2, "w": 3, "h": 4.4,
                "locked": true}
        ]);
        for item in items.as_array().unwrap() {
            let saved = Types.item(item).expect("an item that FreeInk reads");
            assert_eq!(Types.item(&saved).as_ref(), Some(&saved));
            let mut newer = saved.clone();
            newer["glow"] = true.into();
            assert_eq!(Types.item(&newer), Some(saved), "the new field is noticed");
        }
        let page = serde_json::json!({"id": "p", "template": "ruled", "items": []});
        let saved = Types.page(&page).expect("a page that FreeInk reads");
        assert_eq!(Types.page(&saved), Some(saved));
        assert_eq!(Types.item(&serde_json::json!({"kind": "hologram"})), None);
    }
}
