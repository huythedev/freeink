//! Finds new versions among the GitHub releases, downloads them and puts them in place.

use serde::Deserialize;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

mod download;
mod install;
mod rollback;
mod store;

pub use rollback::{begin, go_back, works, Start};
pub use store::page as store_page;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
/// With this argument the app only shows that this computer can run it.
pub const CHECK: &str = "--check";
pub const GITHUB_REPO: &str = "freeink-app/freeink";
/// Set only by the update test, which serves its own release.
const GITHUB_API: &str = match option_env!("FREEINK_TEST_UPDATE_API") {
    Some(url) => url,
    None => "https://api.github.com",
};
/// How the name of the file for this system ends in every release.
const FILE: &str = if cfg!(windows) {
    WINDOWS_FILE
} else {
    MAC_FILE
};
const WINDOWS_FILE: &str = "-rust-windows-x64.exe";
const MAC_FILE: &str = "-rust-macos-arm64.zip";
/// What replaces a Windows app that is there for everybody.
const SETUP_FILE: &str = "-setup.exe";
const AUTO_CHECK_DELAY: Duration = Duration::from_secs(15);
const AUTO_CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let mut parts = stripped.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
    /// Such as "sha256:12ab…".
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GhRelease {
    pub tag_name: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    pub size: u64,
    /// Empty if the release has none.
    pub digest: String,
}

/// The newest release with a file for this system, except `failed`, which did not work here.
pub fn pick_best_release(
    releases: &[GhRelease],
    current_version: &str,
    file: &str,
    failed: &str,
) -> Option<UpdateOffer> {
    let current = parse_semver(current_version)?;
    let failed = parse_semver(failed);
    let offers = releases.iter().filter(|r| !r.draft).filter_map(|release| {
        let version = parse_semver(&release.tag_name)?;
        let asset = release.assets.iter().find(|a| a.name.ends_with(file))?;
        (version > current && Some(version) != failed).then_some((version, asset))
    });
    let (version, asset) = offers.max_by_key(|(version, _)| *version)?;
    Some(UpdateOffer {
        version: format!("{}.{}.{}", version.major, version.minor, version.patch),
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        size: asset.size,
        digest: asset.digest.clone().unwrap_or_default(),
    })
}

#[derive(Debug, Clone)]
pub enum UpdateStage {
    Idle,
    Checking,
    UpToDate,
    Downloading {
        offer: UpdateOffer,
        percent: u8,
    },
    ReadyToInstall {
        offer: UpdateOffer,
        /// The unpacked new version.
        new: PathBuf,
    },
    Installing,
    /// The Microsoft Store has a new version, and installs it there.
    InStore,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum UpdaterNotification {
    Available { offer: UpdateOffer, quiet: bool },
    UpToDate { quiet: bool },
    Ready(UpdateOffer),
    InStore,
    Error { message: String, quiet: bool },
}

#[derive(Debug, Clone)]
pub enum ApplyOutcome {
    Restarting,
    /// The installer runs, and closes this app if an administrator agrees.
    Asking,
    OpenedExternally(PathBuf),
}

enum Found {
    Release(UpdateOffer),
    InStore,
}

enum WorkerEvent {
    CheckResult {
        quiet: bool,
        result: Result<Option<Found>, String>,
    },
    DownloadProgress(u8),
    DownloadDone(Result<PathBuf, String>),
}

pub struct UpdaterController {
    /// The folder of the notes, which also remembers versions that did not work.
    data: PathBuf,
    pub stage: UpdateStage,
    /// `None` in development builds, which must not replace themselves.
    next_check: Option<Instant>,
    /// The user did not ask, so problems are not worth a message.
    quiet: bool,
    /// The user asked, or a download has begun: the top bar shows how it goes.
    pub shown: bool,
    /// The app is there for everybody who uses this computer.
    pub for_everybody: bool,
    /// The Microsoft Store updates this app. Here it only tells that there is a new version.
    pub from_store: bool,
    /// The running installer, its file, which nobody may change until an administrator has agreed,
    /// and the stage to go back to if it changes nothing.
    setup: Option<(Child, File, UpdateStage)>,
    rx: Option<Receiver<WorkerEvent>>,
}

impl UpdaterController {
    pub fn new() -> Self {
        Self {
            data: freeink_io::NotebookStore::default_dir().unwrap_or_default(),
            stage: UpdateStage::Idle,
            next_check: (!cfg!(debug_assertions)).then(|| Instant::now() + AUTO_CHECK_DELAY),
            quiet: false,
            shown: false,
            for_everybody: install::for_everybody(),
            from_store: freeink_io::from_store(),
            setup: None,
            rx: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.stage,
            UpdateStage::Checking | UpdateStage::Downloading { .. } | UpdateStage::Installing
        )
    }

    pub fn next_check_in(&self) -> Option<Duration> {
        let next = self.next_check?;
        Some(next.saturating_duration_since(Instant::now()))
    }

    pub fn start_check(&mut self, quiet: bool) {
        if self.is_busy() {
            return;
        }
        self.quiet = quiet;
        self.shown = !quiet;
        self.stage = UpdateStage::Checking;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        if self.from_store {
            thread::spawn(move || {
                let result = store::has_update().map(|new| new.then_some(Found::InStore));
                let _ = tx.send(WorkerEvent::CheckResult { quiet, result });
            });
            return;
        }
        let file = if self.for_everybody { SETUP_FILE } else { FILE };
        let failed = quiet.then(|| rollback::failed_version(&self.data));
        thread::spawn(move || {
            let url = format!("{GITHUB_API}/repos/{GITHUB_REPO}/releases?per_page=15");
            let user_agent = format!("FreeInk/{CURRENT_VERSION}");
            let result = (|| -> Result<Option<Found>, String> {
                let resp = ureq::get(&url)
                    .set("User-Agent", &user_agent)
                    .set("Accept", "application/vnd.github+json")
                    .timeout(Duration::from_secs(15))
                    .call()
                    .map_err(|e| format!("Network error: {e}"))?;
                let releases: Vec<GhRelease> = resp
                    .into_json()
                    .map_err(|e| format!("Invalid release metadata: {e}"))?;
                Ok(pick_best_release(
                    &releases,
                    CURRENT_VERSION,
                    file,
                    &failed.unwrap_or_default(),
                )
                .map(Found::Release))
            })();
            let _ = tx.send(WorkerEvent::CheckResult { quiet, result });
        });
    }

    fn start_download(&mut self, offer: UpdateOffer) {
        self.shown = true;
        self.stage = UpdateStage::Downloading {
            offer: offer.clone(),
            percent: 0,
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let for_everybody = self.for_everybody;
        thread::spawn(move || {
            let result = (|| -> Result<PathBuf, String> {
                let percent = |percent| drop(tx.send(WorkerEvent::DownloadProgress(percent)));
                let file = download::download(&offer, percent)?;
                let _checked = download::check(&file, &offer.digest)?;
                if for_everybody {
                    return Ok(file);
                }
                install::prepare(&file)
            })();
            let _ = tx.send(WorkerEvent::DownloadDone(result));
        });
    }

    pub fn poll(&mut self) -> Vec<UpdaterNotification> {
        let mut notices = Vec::new();
        if self.next_check.is_some_and(|t| Instant::now() >= t) {
            self.next_check = Some(Instant::now() + AUTO_CHECK_EVERY);
            if matches!(
                self.stage,
                UpdateStage::Idle | UpdateStage::UpToDate | UpdateStage::Error(_)
            ) {
                self.start_check(true);
            }
        }

        if let Some((setup, _, ready)) = &mut self.setup {
            // One that works closes this app before it ends.
            if !matches!(setup.try_wait(), Ok(None)) {
                self.stage = ready.clone();
                self.setup = None;
                notices.push(UpdaterNotification::Error {
                    message: "Nothing was installed. An administrator has to agree".into(),
                    quiet: false,
                });
            }
        }

        let mut events = Vec::new();
        if let Some(rx) = &self.rx {
            while let Ok(ev) = rx.try_recv() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                WorkerEvent::CheckResult { quiet, result } => {
                    self.rx = None;
                    match result {
                        Ok(Some(Found::InStore)) => {
                            self.shown = true;
                            self.stage = UpdateStage::InStore;
                            notices.push(UpdaterNotification::InStore);
                        }
                        Ok(Some(Found::Release(offer))) => {
                            notices.push(UpdaterNotification::Available {
                                offer: offer.clone(),
                                quiet,
                            });
                            self.start_download(offer);
                        }
                        Ok(None) => {
                            self.stage = UpdateStage::UpToDate;
                            notices.push(UpdaterNotification::UpToDate { quiet });
                        }
                        Err(message) => {
                            self.stage = UpdateStage::Error(message.clone());
                            notices.push(UpdaterNotification::Error { message, quiet });
                        }
                    }
                }
                WorkerEvent::DownloadProgress(percent) => {
                    if let UpdateStage::Downloading {
                        percent: cur_pct, ..
                    } = &mut self.stage
                    {
                        *cur_pct = percent;
                    }
                }
                WorkerEvent::DownloadDone(result) => {
                    self.rx = None;
                    let offer_opt = match &self.stage {
                        UpdateStage::Downloading { offer, .. } => Some(offer.clone()),
                        _ => None,
                    };
                    match (result, offer_opt) {
                        (Ok(new), Some(offer)) => {
                            notices.push(UpdaterNotification::Ready(offer.clone()));
                            self.stage = UpdateStage::ReadyToInstall { offer, new };
                        }
                        (Err(message), _) => {
                            self.stage = UpdateStage::Error(message.clone());
                            notices.push(UpdaterNotification::Error {
                                message,
                                quiet: self.quiet,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        notices
    }

    /// Put a downloaded update in place while the app closes, if that needs no question.
    pub fn apply_on_exit(&mut self) {
        if self.for_everybody {
            return;
        }
        if let UpdateStage::ReadyToInstall { offer, new } = &self.stage {
            if let Some(installed) = install::installed().filter(|i| install::can_swap(i)) {
                let _ = self.swap(&installed, offer, new, false);
            }
        }
    }

    pub fn apply_and_restart(&mut self) -> Result<ApplyOutcome, String> {
        let UpdateStage::ReadyToInstall { offer, new } = &self.stage else {
            return Err("No downloaded update ready to install".into());
        };
        if self.for_everybody {
            let file = match download::check(new, &offer.digest) {
                Ok(file) => file,
                Err(problem) => {
                    // The next click downloads it again.
                    self.stage = UpdateStage::Error(problem.clone());
                    return Err(problem);
                }
            };
            let setup = install::run_setup(new)
                .map_err(|e| format!("Failed to launch update helper: {e}"))?;
            let ready = std::mem::replace(&mut self.stage, UpdateStage::Installing);
            self.setup = Some((setup, file, ready));
            return Ok(ApplyOutcome::Asking);
        }
        // A Mac asks for the password of an administrator when that is needed.
        let can_swap = |i: &PathBuf| cfg!(target_os = "macos") || install::can_swap(i);
        let Some(installed) = install::installed().filter(can_swap) else {
            let _ = opener::reveal(new);
            return Ok(ApplyOutcome::OpenedExternally(new.clone()));
        };
        self.swap(&installed, offer, new, true)
            .map_err(|e| format!("Failed to launch update helper: {e}"))?;
        self.stage = UpdateStage::Installing;
        Ok(ApplyOutcome::Restarting)
    }

    fn swap(
        &self,
        installed: &Path,
        offer: &UpdateOffer,
        new: &Path,
        relaunch: bool,
    ) -> std::io::Result<std::process::Child> {
        rollback::forget_failed(&self.data);
        install::swap(&install::Swap {
            installed,
            new,
            away: &rollback::previous(installed),
            temp: &download::folder(&offer.version),
            pid: std::process::id(),
            relaunch,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn parses_valid_and_invalid_semver() {
        assert_eq!(
            parse_semver("v1.2.3"),
            Some(SemVer {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(
            parse_semver("1.0.0"),
            Some(SemVer {
                major: 1,
                minor: 0,
                patch: 0
            })
        );
        assert_eq!(parse_semver("v1.2"), None);
        assert_eq!(parse_semver("v1.2.3-beta.1"), None);
        assert_eq!(parse_semver("latest"), None);
    }

    #[test]
    fn picks_the_newest_release_with_a_file_for_this_system() {
        let release = |tag: &str, draft, files: &[&str]| GhRelease {
            tag_name: tag.into(),
            draft,
            assets: files
                .iter()
                .map(|file| GhAsset {
                    name: format!("FreeInk-{}{file}", &tag[1..]),
                    browser_download_url: format!("https://example/{file}"),
                    size: 100,
                    digest: None,
                })
                .collect(),
        };
        let releases = [
            release("v1.3.0", true, &[MAC_FILE]),
            // The old app, and the installer: neither may replace this app.
            release("v1.2.0", false, &["-x64.exe", "-setup.exe"]),
            release(
                "v1.0.2",
                false,
                &[
                    "-setup.exe",
                    "-rust-macos-arm64.dmg",
                    MAC_FILE,
                    WINDOWS_FILE,
                ],
            ),
            release("v1.0.3", false, &[WINDOWS_FILE]),
        ];
        let pick = |current: &str, file, failed: &str| {
            pick_best_release(&releases, current, file, failed).map(|offer| offer.asset_name)
        };
        let mac = pick("1.0.0", MAC_FILE, "");
        assert_eq!(mac.unwrap(), "FreeInk-1.0.2-rust-macos-arm64.zip");
        let windows = pick("1.0.0", WINDOWS_FILE, "");
        assert_eq!(windows.unwrap(), "FreeInk-1.0.3-rust-windows-x64.exe");
        let setup = pick("1.0.0", SETUP_FILE, "");
        assert_eq!(setup.unwrap(), "FreeInk-1.2.0-setup.exe");
        assert!(pick("1.0.3", WINDOWS_FILE, "").is_none());
        // A version that did not start here is not tried again.
        assert!(pick("1.0.2", WINDOWS_FILE, "1.0.3").is_none());
        assert!(pick("1.0.0", WINDOWS_FILE, "1.0.3").is_some());
    }

    #[test]
    fn an_app_from_the_store_only_tells_of_a_new_version() {
        let mut updater = UpdaterController::new();
        updater.from_store = true;
        let (tx, rx) = mpsc::channel();
        updater.rx = Some(rx);
        let result = Ok(Some(Found::InStore));
        tx.send(WorkerEvent::CheckResult {
            quiet: true,
            result,
        })
        .unwrap();
        let notices = updater.poll();
        assert!(matches!(notices[..], [UpdaterNotification::InStore]));
        assert!(matches!(updater.stage, UpdateStage::InStore) && updater.shown);
        // Nothing is downloaded, and nothing is put in place.
        assert!(!updater.is_busy() && updater.rx.is_none());
        assert!(updater.apply_and_restart().is_err());
    }

    #[test]
    fn a_refused_installer_can_be_started_again() {
        let mut updater = UpdaterController::new();
        updater.for_everybody = true;
        // The tests themselves, which do not know these arguments and end at once.
        let new = std::env::current_exe().unwrap();
        let ready = |digest| UpdateStage::ReadyToInstall {
            offer: UpdateOffer {
                version: "9.9.9".into(),
                asset_name: String::new(),
                download_url: String::new(),
                size: 0,
                digest,
            },
            new: new.clone(),
        };
        // A file that changed after the download does not run.
        updater.stage = ready("sha256:00".into());
        assert!(updater.apply_and_restart().is_err());
        assert!(matches!(updater.stage, UpdateStage::Error(_)));

        let hash = Sha256::digest(std::fs::read(&new).unwrap());
        let hash: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        updater.stage = ready(format!("sha256:{hash}"));
        // Closing the app does not ask.
        updater.apply_on_exit();
        assert!(matches!(updater.stage, UpdateStage::ReadyToInstall { .. }));
        let outcome = updater.apply_and_restart().unwrap();
        assert!(matches!(outcome, ApplyOutcome::Asking) && updater.is_busy());
        let notices = (0..600)
            .map(|_| {
                thread::sleep(Duration::from_millis(50));
                updater.poll()
            })
            .find(|notices| !notices.is_empty())
            .unwrap();
        assert!(matches!(notices[0], UpdaterNotification::Error { .. }));
        assert!(matches!(updater.stage, UpdateStage::ReadyToInstall { .. }));
    }
}
