//! The version before an update stays until the new one has shown its window. If that never
//! happens, it comes back.

use super::install::{installed, program, swap, Swap};
use super::{parse_semver, CURRENT_VERSION};
use std::fs;
use std::path::{Path, PathBuf};

/// Holds the version that started after an update and has not shown its window yet.
const TRIED: &str = "update-tried";
/// Holds the version that did not work here. It is offered again only when the user asks.
const FAILED: &str = "update-failed";

/// Where the version before this one waits.
pub(super) fn previous(installed: &Path) -> PathBuf {
    let name = installed.file_name().unwrap_or_default().to_string_lossy();
    let hidden = if cfg!(windows) { "" } else { "." };
    installed.with_file_name(format!("{hidden}{name}.bak"))
}

fn kept() -> Option<PathBuf> {
    let previous = previous(&installed()?);
    program(&previous).is_file().then_some(previous)
}

fn read(data: &Path, name: &str) -> String {
    fs::read_to_string(data.join(name)).unwrap_or_default()
}

fn is_newer(version: &str) -> bool {
    parse_semver(version) > parse_semver(CURRENT_VERSION)
}

pub(super) fn failed_version(data: &Path) -> String {
    read(data, FAILED)
}

pub(super) fn forget_failed(data: &Path) {
    let _ = fs::remove_file(data.join(FAILED));
}

#[derive(Debug, PartialEq)]
pub enum Start {
    Normal,
    /// The last start of this new version showed no window.
    Broken,
    /// This version is back, because the newer one did not work.
    CameBack(String),
}

/// Call this before anything that may fail.
pub fn begin(data: &Path) -> Start {
    begin_with(data, kept().is_some())
}

fn begin_with(data: &Path, kept: bool) -> Start {
    let tried = read(data, TRIED);
    if kept {
        if tried == CURRENT_VERSION && failed_version(data) != CURRENT_VERSION {
            return Start::Broken;
        }
        let _ = fs::write(data.join(TRIED), CURRENT_VERSION);
        return Start::Normal;
    }
    let _ = fs::remove_file(data.join(TRIED));
    if is_newer(&tried) {
        Start::CameBack(tried)
    } else {
        Start::Normal
    }
}

/// The window is there, so this version stays.
pub fn works(data: &Path) {
    let _ = fs::remove_file(data.join(TRIED));
    if !is_newer(&failed_version(data)) {
        forget_failed(data);
    }
    if let Some(previous) = kept() {
        let _ = fs::remove_dir_all(&previous).or_else(|_| fs::remove_file(&previous));
    }
}

/// Bring the previous version back and open it once this app has ended. Returns false if there is
/// none, or if that was tried before and this version still opens.
pub fn go_back(data: &Path) -> bool {
    let (Some(installed), Some(previous)) = (installed(), kept()) else {
        return false;
    };
    let temp = std::env::temp_dir().join("freeink-update-back");
    if failed_version(data) == CURRENT_VERSION
        || fs::create_dir_all(&temp).is_err()
        || fs::write(data.join(FAILED), CURRENT_VERSION).is_err()
    {
        return false;
    }
    swap(&Swap {
        installed: &installed,
        new: &previous,
        away: &temp.join("failed"),
        temp: &temp,
        pid: std::process::id(),
        relaunch: true,
    })
    .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_that_shows_no_window_goes_back_once() {
        let data = std::env::temp_dir().join(format!("freeink-back-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&data).unwrap();
        assert_eq!(begin_with(&data, false), Start::Normal);

        // The first start after an update works.
        assert_eq!(begin_with(&data, true), Start::Normal);
        works(&data);
        assert_eq!(fs::read_dir(&data).unwrap().count(), 0);

        // The next update does not.
        assert_eq!(begin_with(&data, true), Start::Normal);
        assert_eq!(begin_with(&data, true), Start::Broken);
        // It could not go back: trying that at every start would never end.
        fs::write(data.join(FAILED), CURRENT_VERSION).unwrap();
        assert_eq!(begin_with(&data, true), Start::Normal);

        // The version before it says so once, and remembers what not to install by itself.
        for name in [TRIED, FAILED] {
            fs::write(data.join(name), "99.0.0").unwrap();
        }
        assert_eq!(begin_with(&data, false), Start::CameBack("99.0.0".into()));
        works(&data);
        assert_eq!(begin_with(&data, false), Start::Normal);
        assert_eq!(failed_version(&data), "99.0.0");
        fs::remove_dir_all(&data).unwrap();
    }
}
