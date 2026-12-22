//! One window at a time: two would overwrite each other's notes.

use crate::state::new_id;
use std::fs::{self, File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

pub struct Instance {
    requests: PathBuf,
    /// Held until the app ends.
    _lock: Option<File>,
}

/// `None` if a window is already open. It is asked to open `files` and come to the front.
pub fn claim(data_dir: &Path, files: &[PathBuf]) -> Option<Instance> {
    let requests = data_dir.join("open-requests");
    let _ = fs::create_dir_all(&requests);
    let lock = File::create(data_dir.join("freeink.lock")).ok();
    if let Some(Err(TryLockError::WouldBlock)) = lock.as_ref().map(File::try_lock) {
        ask(&requests, files);
        return None;
    }
    // Requests nobody answered belong to a window that is gone.
    for old in pending(&requests) {
        let _ = fs::remove_file(old);
    }
    #[cfg(target_os = "macos")]
    finder::listen(&requests);
    Some(Instance {
        requests,
        _lock: lock,
    })
}

fn ask(requests: &Path, files: &[PathBuf]) {
    let json = serde_json::to_vec(files).unwrap_or_else(|_| b"[]".to_vec());
    let _ = freeink_io::write_atomic(&requests.join(format!("{}.json", new_id())), &json);
}

fn pending(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let files = entries.map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect()
}

/// A Mac starts no second app for a double-clicked file, and gives none to the first one as an
/// argument. It calls a method of the app's delegate.
#[cfg(target_os = "macos")]
mod finder {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Imp, NSObject, Sel};
    use objc2::{class, ffi, msg_send, sel, ClassType};
    use objc2_foundation::{NSArray, NSString};
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    static REQUESTS: OnceLock<PathBuf> = OnceLock::new();

    /// Call this before the app runs: the file that starts it comes before anything else.
    pub fn listen(requests: &Path) {
        let _ = REQUESTS.set(requests.into());
        let class: *const _ = NSObject::class();
        // winit has no such method, and makes its delegate only when the app already runs. So it
        // inherits this one.
        unsafe {
            let open: unsafe extern "C-unwind" fn(_, _, _, _) = open_files;
            let open: Imp = std::mem::transmute(open);
            let method = sel!(application:openFiles:);
            ffi::class_addMethod(class.cast_mut(), method, open, c"v@:@@".as_ptr());
            // `main` opens the files from the command line. AppKit would open them again.
            let name = NSString::from_str("NSTreatUnknownArgumentsAsOpen");
            let no = NSString::from_str("NO");
            let settings: Retained<AnyObject> =
                msg_send![class!(NSDictionary), dictionaryWithObject: &*no, forKey: &*name];
            let defaults: Retained<AnyObject> =
                msg_send![class!(NSUserDefaults), standardUserDefaults];
            let () = msg_send![&defaults, registerDefaults: &*settings];
        }
    }

    unsafe extern "C-unwind" fn open_files(
        _: &AnyObject,
        _: Sel,
        _: *const AnyObject,
        files: &NSArray<NSString>,
    ) {
        let files: Vec<_> = files.iter().map(|f| f.to_string().into()).collect();
        if let Some(requests) = REQUESTS.get() {
            super::ask(requests, &files);
        }
    }
}

impl Instance {
    /// Files that later starts of the app were asked to open.
    pub fn listen(&self, wake: impl Fn() + Send + 'static) -> Receiver<Vec<PathBuf>> {
        let (send, receive) = mpsc::channel();
        let dir = self.requests.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(300));
            for path in pending(&dir) {
                let json = fs::read(&path).unwrap_or_default();
                if fs::remove_file(&path).is_err() {
                    continue; // or it would be opened again and again
                }
                let files = serde_json::from_slice(&json).unwrap_or_default();
                if send.send(files).is_err() {
                    return;
                }
                wake();
            }
        });
        receive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_start_hands_its_files_to_the_first() {
        let dir = std::env::temp_dir().join(format!("freeink-instance-{}", new_id()));
        fs::create_dir_all(&dir).unwrap();
        let first = claim(&dir, &[]).expect("nothing is open yet");
        let received = first.listen(|| {});
        let file = dir.join("Tiếng Việt.freeink");
        assert!(claim(&dir, std::slice::from_ref(&file)).is_none());
        let files = received.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(files, [file]);
        #[cfg(target_os = "macos")]
        {
            use objc2::{msg_send, runtime::NSObject};
            use objc2_foundation::{NSArray, NSString};
            let delegate = NSObject::new();
            let name = NSString::from_str(files[0].to_str().unwrap());
            let names = NSArray::from_retained_slice(&[name]);
            let () = unsafe { msg_send![&delegate, application: &*delegate, openFiles: &*names] };
            assert_eq!(
                received.recv_timeout(Duration::from_secs(5)).unwrap(),
                files
            );
        }
        drop(first);
        assert!(claim(&dir, &[]).is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
