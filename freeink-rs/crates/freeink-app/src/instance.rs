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
        let full = |f: &PathBuf| std::path::absolute(f).unwrap_or_else(|_| f.clone());
        let files: Vec<PathBuf> = files.iter().map(full).collect();
        let json = serde_json::to_vec(&files).unwrap_or_else(|_| b"[]".to_vec());
        let _ = freeink_io::write_atomic(&requests.join(format!("{}.json", new_id())), &json);
        return None;
    }
    // Requests nobody answered belong to a window that is gone.
    for old in pending(&requests) {
        let _ = fs::remove_file(old);
    }
    Some(Instance {
        requests,
        _lock: lock,
    })
}

fn pending(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    let files = entries.map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect()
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
        drop(first);
        assert!(claim(&dir, &[]).is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
