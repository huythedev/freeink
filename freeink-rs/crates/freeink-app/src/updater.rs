//! In-app GitHub Releases auto-updater for the native Rust FreeInk desktop app.
//! Supports background check/download via pure-Rust `ureq` (`rustls`), version
//! comparison against GitHub Releases (including standalone Rust prereleases),
//! and safe self-replacement + restart on Windows and macOS.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "huythedev/freeink";
/// Set only by the update test, which serves its own release.
const GITHUB_API: &str = match option_env!("FREEINK_TEST_UPDATE_API") {
    Some(url) => url,
    None => "https://api.github.com",
};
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetPlatform {
    Windows,
    MacOs,
    Linux,
}

pub fn current_platform() -> TargetPlatform {
    if cfg!(target_os = "windows") {
        TargetPlatform::Windows
    } else if cfg!(target_os = "macos") {
        TargetPlatform::MacOs
    } else {
        TargetPlatform::Linux
    }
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
    pub html_url: String,
    #[serde(default)]
    pub draft: bool,
    #[serde(default)]
    #[allow(dead_code)]
    pub prerelease: bool,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Exe,
    Zip,
    Pkg,
    Dmg,
    Other,
}

impl AssetKind {
    pub fn from_filename(name: &str) -> Self {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".exe") {
            AssetKind::Exe
        } else if lower.ends_with(".zip") {
            AssetKind::Zip
        } else if lower.ends_with(".pkg") {
            AssetKind::Pkg
        } else if lower.ends_with(".dmg") {
            AssetKind::Dmg
        } else {
            AssetKind::Other
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateOffer {
    pub version: String,
    pub asset_name: String,
    pub download_url: String,
    pub release_url: String,
    pub kind: AssetKind,
    pub size: u64,
    pub digest: Option<String>,
}

fn match_asset_for_platform(assets: &[GhAsset], platform: TargetPlatform) -> Option<&GhAsset> {
    match platform {
        TargetPlatform::Windows => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.contains("rust-windows") && n.ends_with(".exe")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.contains("rust-windows") && n.ends_with(".zip")
                })
            }),
        TargetPlatform::MacOs => assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.contains("rust-macos") && n.ends_with(".zip")
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.contains("rust-macos") && n.ends_with(".pkg")
                })
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.contains("rust-macos") && n.ends_with(".dmg")
                })
            }),
        TargetPlatform::Linux => assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("rust-linux")
                && (n.ends_with(".appimage") || n.ends_with(".tar.gz") || n.ends_with(".zip"))
        }),
    }
}

pub fn pick_best_release(
    releases: &[GhRelease],
    current_version: &str,
    platform: TargetPlatform,
) -> Option<UpdateOffer> {
    let current = parse_semver(current_version)?;
    let mut best: Option<(SemVer, UpdateOffer)> = None;
    for rel in releases {
        if rel.draft {
            continue;
        }
        let Some(ver) = parse_semver(&rel.tag_name) else {
            continue;
        };
        if ver <= current {
            continue;
        }
        let Some(asset) = match_asset_for_platform(&rel.assets, platform) else {
            continue;
        };
        let offer = UpdateOffer {
            version: format!("{}.{}.{}", ver.major, ver.minor, ver.patch),
            asset_name: asset.name.clone(),
            download_url: asset.browser_download_url.clone(),
            release_url: rel.html_url.clone(),
            kind: AssetKind::from_filename(&asset.name),
            size: asset.size,
            digest: asset.digest.clone(),
        };
        if best.as_ref().is_none_or(|(bver, _)| ver > *bver) {
            best = Some((ver, offer));
        }
    }
    best.map(|(_, offer)| offer)
}

#[allow(dead_code)]
pub fn extract_file_from_zip(
    zip_path: &Path,
    predicate: impl Fn(&str) -> bool,
    dest: &Path,
) -> Result<bool, String> {
    let file = File::open(zip_path).map_err(|e| format!("Failed to open archive: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|e| format!("Failed to read zip entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        if predicate(entry.name()) {
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create destination folder: {e}"))?;
            }
            let mut out =
                File::create(dest).map_err(|e| format!("Failed to create extracted file: {e}"))?;
            std::io::copy(&mut entry, &mut out)
                .map_err(|e| format!("Failed to extract file: {e}"))?;
            return Ok(true);
        }
    }
    Ok(false)
}

#[derive(Debug, Clone)]
pub enum UpdateStage {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateOffer),
    Downloading {
        offer: UpdateOffer,
        percent: u8,
    },
    ReadyToInstall {
        offer: UpdateOffer,
        archive_path: PathBuf,
    },
    Installing,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum UpdaterNotification {
    Available { offer: UpdateOffer, quiet: bool },
    UpToDate { quiet: bool },
    Ready(UpdateOffer),
    Error { message: String, quiet: bool },
}

#[derive(Debug, Clone)]
pub enum ApplyOutcome {
    Restarting,
    OpenedExternally(PathBuf),
}

enum WorkerEvent {
    CheckResult {
        quiet: bool,
        result: Result<Option<UpdateOffer>, String>,
    },
    DownloadProgress(u8),
    DownloadDone(Result<PathBuf, String>),
}

pub struct UpdaterController {
    pub stage: UpdateStage,
    /// `None` in development builds, which must not replace themselves.
    next_check: Option<Instant>,
    /// The user did not ask, so problems are not worth a message.
    quiet: bool,
    rx: Option<Receiver<WorkerEvent>>,
}

impl Default for UpdaterController {
    fn default() -> Self {
        Self::new()
    }
}

impl UpdaterController {
    pub fn new() -> Self {
        Self {
            stage: UpdateStage::Idle,
            next_check: (!cfg!(debug_assertions)).then(|| Instant::now() + AUTO_CHECK_DELAY),
            quiet: false,
            rx: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.stage,
            UpdateStage::Checking | UpdateStage::Downloading { .. }
        )
    }

    pub fn next_check_in(&self) -> Option<Duration> {
        let next = self.next_check?;
        Some(next.saturating_duration_since(Instant::now()))
    }

    pub fn start_check(&mut self, quiet: bool) {
        if self.is_busy() || matches!(self.stage, UpdateStage::Installing) {
            return;
        }
        self.quiet = quiet;
        self.stage = UpdateStage::Checking;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let url = format!("{GITHUB_API}/repos/{GITHUB_REPO}/releases?per_page=15");
            let user_agent = format!("FreeInk/{CURRENT_VERSION}");
            let result = (|| -> Result<Option<UpdateOffer>, String> {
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
                    current_platform(),
                ))
            })();
            let _ = tx.send(WorkerEvent::CheckResult { quiet, result });
        });
    }

    pub fn start_download(&mut self) {
        let UpdateStage::Available(offer) = self.stage.clone() else {
            return;
        };
        self.stage = UpdateStage::Downloading {
            offer: offer.clone(),
            percent: 0,
        };
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let result = (|| -> Result<PathBuf, String> {
                let dir = std::env::temp_dir().join(format!("freeink-update-{}", offer.version));
                fs::create_dir_all(&dir)
                    .map_err(|e| format!("Failed to create temp folder: {e}"))?;
                let dest = dir.join(&offer.asset_name);
                let user_agent = format!("FreeInk/{CURRENT_VERSION}");
                // No limit on the whole download: that would never finish on a slow line.
                let agent = ureq::AgentBuilder::new()
                    .timeout_connect(Duration::from_secs(20))
                    .timeout_read(Duration::from_secs(60))
                    .build();
                let resp = agent
                    .get(&offer.download_url)
                    .set("User-Agent", &user_agent)
                    .call()
                    .map_err(|e| format!("Download failed: {e}"))?;
                let total = resp
                    .header("Content-Length")
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|&n| n > 0)
                    .unwrap_or(offer.size);
                let mut reader = resp.into_reader();
                let mut out =
                    File::create(&dest).map_err(|e| format!("Failed to create temp file: {e}"))?;
                let mut buf = [0u8; 65536];
                let mut hash = Sha256::new();
                let mut downloaded: u64 = 0;
                let mut last_pct: u8 = 0;
                loop {
                    let n = reader
                        .read(&mut buf)
                        .map_err(|e| format!("Read error during download: {e}"))?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n])
                        .map_err(|e| format!("Write error during download: {e}"))?;
                    hash.update(&buf[..n]);
                    downloaded += n as u64;
                    if let Some(raw_pct) = downloaded.saturating_mul(100).checked_div(total) {
                        let pct = raw_pct.min(100) as u8;
                        if pct != last_pct {
                            last_pct = pct;
                            let _ = tx.send(WorkerEvent::DownloadProgress(pct));
                        }
                    }
                }
                out.flush()
                    .map_err(|e| format!("Failed to flush downloaded file: {e}"))?;
                if downloaded == 0 {
                    return Err("Downloaded file is empty".into());
                }
                if offer.size > 0 && downloaded != offer.size {
                    return Err("The download is incomplete".into());
                }
                let hash: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
                if offer
                    .digest
                    .as_ref()
                    .is_some_and(|d| *d != format!("sha256:{hash}"))
                {
                    return Err("The download does not match the release".into());
                }
                match offer.kind {
                    AssetKind::Zip => {
                        let check = File::open(&dest)
                            .map_err(|e| format!("Failed to reopen archive: {e}"))?;
                        zip::ZipArchive::new(check)
                            .map_err(|e| format!("Downloaded archive is corrupted: {e}"))?;
                    }
                    AssetKind::Exe => {
                        let mut check = File::open(&dest)
                            .map_err(|e| format!("Failed to reopen executable: {e}"))?;
                        let mut magic = [0u8; 2];
                        check
                            .read_exact(&mut magic)
                            .map_err(|e| format!("Downloaded executable is too small: {e}"))?;
                        if &magic != b"MZ" {
                            return Err("Downloaded file is not a valid Windows executable".into());
                        }
                    }
                    AssetKind::Pkg | AssetKind::Dmg | AssetKind::Other => {}
                }
                Ok(dest)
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
                        Ok(Some(offer)) => {
                            notices.push(UpdaterNotification::Available {
                                offer: offer.clone(),
                                quiet,
                            });
                            self.stage = UpdateStage::Available(offer);
                            if current_platform() != TargetPlatform::Linux {
                                self.start_download();
                            }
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
                        (Ok(archive_path), Some(offer)) => {
                            notices.push(UpdaterNotification::Ready(offer.clone()));
                            self.stage = UpdateStage::ReadyToInstall {
                                offer,
                                archive_path,
                            };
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
        if let UpdateStage::ReadyToInstall {
            offer,
            archive_path,
        } = &self.stage
        {
            if can_swap() {
                let _ = apply_platform_update(offer, archive_path, false);
            }
        }
    }

    pub fn apply_and_restart(&mut self) -> Result<ApplyOutcome, String> {
        let UpdateStage::ReadyToInstall {
            offer,
            archive_path,
        } = self.stage.clone()
        else {
            return Err("No downloaded update ready to install".into());
        };
        let outcome = apply_platform_update(&offer, &archive_path, true)?;
        if matches!(outcome, ApplyOutcome::Restarting) {
            self.stage = UpdateStage::Installing;
        }
        Ok(outcome)
    }
}

#[allow(dead_code)]
fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".freeink-write-test-{}", std::process::id()));
    match File::create(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

/// Whether this app can be replaced without the user's help.
fn can_swap() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    #[cfg(target_os = "macos")]
    if let Some(app) = find_enclosing_app_bundle(&exe) {
        return bundle_is_writable(&app);
    }
    current_platform() != TargetPlatform::Linux && exe.parent().is_some_and(dir_is_writable)
}

/// Waits for the app to end, then swaps the files. Paths come as variables: a script cannot
/// hold letters such as "ễ", which are common in Windows user names.
#[cfg(target_os = "windows")]
const SWAP_SCRIPT: &str = "@echo off\r\n\
for /L %%I in (1,1,60) do (\r\n\
  tasklist /FI \"PID eq %FREEINK_PID%\" /NH 2>NUL | find \"%FREEINK_PID%\" >NUL || goto swap\r\n\
  ping -n 2 127.0.0.1 >NUL\r\n\
)\r\n\
:swap\r\n\
del /f /q \"%FREEINK_BAK%\" >NUL 2>&1\r\n\
move /y \"%FREEINK_CUR%\" \"%FREEINK_BAK%\" >NUL 2>&1 || goto start\r\n\
move /y \"%FREEINK_NEW%\" \"%FREEINK_CUR%\" >NUL 2>&1 || move /y \"%FREEINK_BAK%\" \"%FREEINK_CUR%\" >NUL 2>&1\r\n\
:start\r\n\
if \"%FREEINK_RUN%\"==\"1\" start \"\" \"%FREEINK_CUR%\"\r\n\
ping -n 2 127.0.0.1 >NUL\r\n\
del /f /q \"%FREEINK_BAK%\" >NUL 2>&1\r\n\
rmdir /s /q \"%FREEINK_TMP%\" >NUL 2>&1\r\n";

#[cfg(target_os = "windows")]
fn swap_when_closed(
    current: &Path,
    new: &Path,
    temp_dir: &Path,
    pid: u32,
    relaunch: bool,
) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;

    let script = temp_dir.join("apply-update.cmd");
    fs::write(&script, SWAP_SCRIPT)?;
    std::process::Command::new("cmd")
        .raw_arg(format!("/D /C \"\"{}\"\"", script.display()))
        .env("FREEINK_PID", pid.to_string())
        .env("FREEINK_CUR", current)
        .env("FREEINK_BAK", current.with_extension("exe.bak"))
        .env("FREEINK_NEW", new)
        .env("FREEINK_TMP", temp_dir)
        .env("FREEINK_RUN", if relaunch { "1" } else { "0" })
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
}

#[cfg(target_os = "windows")]
fn apply_platform_update(
    offer: &UpdateOffer,
    archive_path: &Path,
    relaunch: bool,
) -> Result<ApplyOutcome, String> {
    let temp_dir = archive_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let new_exe = if offer.kind == AssetKind::Exe {
        archive_path.to_path_buf()
    } else {
        let extracted = temp_dir.join("FreeInk-new.exe");
        let found = extract_file_from_zip(
            archive_path,
            |name| {
                let lower = name.to_ascii_lowercase();
                lower == "freeink.exe"
                    || lower.ends_with("/freeink.exe")
                    || lower.ends_with("freeink-app.exe")
            },
            &extracted,
        )?;
        if !found {
            return Err("Update archive does not contain FreeInk.exe".into());
        }
        extracted
    };
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Could not locate current executable: {e}"))?;
    let Some(parent) = current_exe.parent() else {
        let _ = opener::reveal(&new_exe);
        return Ok(ApplyOutcome::OpenedExternally(new_exe));
    };
    if !dir_is_writable(parent) {
        let _ = opener::reveal(&new_exe);
        return Ok(ApplyOutcome::OpenedExternally(new_exe));
    }

    swap_when_closed(
        &current_exe,
        &new_exe,
        &temp_dir,
        std::process::id(),
        relaunch,
    )
    .map_err(|e| format!("Failed to launch update helper: {e}"))?;
    Ok(ApplyOutcome::Restarting)
}

#[cfg(target_os = "macos")]
fn find_enclosing_app_bundle(exe: &Path) -> Option<PathBuf> {
    let contents = exe.parent()?.parent()?;
    if contents.file_name()?.to_str()? != "Contents" {
        return None;
    }
    let app_dir = contents.parent()?;
    if app_dir.extension()?.to_str()? == "app" {
        Some(app_dir.to_path_buf())
    } else {
        None
    }
}

#[cfg(target_os = "macos")]
fn bundle_is_writable(app: &Path) -> bool {
    // Apps installed by the .pkg belong to root, even inside a writable folder.
    dir_is_writable(app) && app.parent().is_some_and(dir_is_writable)
}

#[cfg(target_os = "macos")]
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

#[cfg(target_os = "macos")]
fn apply_platform_update(
    offer: &UpdateOffer,
    archive_path: &Path,
    relaunch: bool,
) -> Result<ApplyOutcome, String> {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    if matches!(offer.kind, AssetKind::Pkg | AssetKind::Dmg) {
        opener::open(archive_path).map_err(|e| format!("Failed to open installer: {e}"))?;
        return Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()));
    }
    if offer.kind != AssetKind::Zip {
        let _ = opener::reveal(archive_path);
        return Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()));
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Could not locate current executable: {e}"))?;
    let temp_dir = archive_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let pid = std::process::id();
    let script_path = temp_dir.join("apply-update.sh");

    if let Some(app_bundle) = find_enclosing_app_bundle(&current_exe) {
        let Some(parent) = app_bundle.parent() else {
            let _ = opener::reveal(archive_path);
            return Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()));
        };
        let extracted = temp_dir.join("extracted");
        let _ = fs::remove_dir_all(&extracted);
        fs::create_dir_all(&extracted).map_err(|e| format!("Failed to create extract dir: {e}"))?;
        let status = Command::new("ditto")
            .args([
                "-x",
                "-k",
                &archive_path.to_string_lossy(),
                &extracted.to_string_lossy(),
            ])
            .status()
            .map_err(|e| format!("Failed to run ditto: {e}"))?;
        if !status.success() {
            return Err("Failed to extract macOS app bundle".into());
        }
        let new_app = extracted.join("FreeInk.app");
        if !new_app.is_dir() {
            return Err("Update archive does not contain FreeInk.app".into());
        }
        let bak_app = parent.join(".FreeInk.app.bak");
        let script = if bundle_is_writable(&app_bundle) {
            format!(
                "#!/bin/sh\n\
PID={pid}\n\
APP={app}\n\
BAK={bak}\n\
NEW={new}\n\
TMP={tmp}\n\
i=0\n\
while kill -0 \"$PID\" 2>/dev/null && [ \"$i\" -lt 30 ]; do\n\
  sleep 0.5\n\
  i=$((i + 1))\n\
done\n\
rm -rf \"$BAK\"\n\
mv \"$APP\" \"$BAK\" || exit 1\n\
if mv \"$NEW\" \"$APP\"; then\n\
  rm -rf \"$BAK\"\n\
  [ {run} = 1 ] && open \"$APP\" &\n\
else\n\
  mv \"$BAK\" \"$APP\"\n\
fi\n\
rm -rf \"$TMP\"\n",
                pid = pid,
                run = u8::from(relaunch),
                app = sh_quote(&app_bundle.to_string_lossy()),
                bak = sh_quote(&bak_app.to_string_lossy()),
                new = sh_quote(&new_app.to_string_lossy()),
                tmp = sh_quote(&temp_dir.to_string_lossy()),
            )
        } else {
            // `/Applications/FreeInk.app` installed via .pkg is typically owned by root.
            // Request macOS administrator privileges once to atomically replace the bundle.
            let inner = format!(
                "rm -rf {} && mv {} {} && (mv {} {} || mv {} {}) && rm -rf {}",
                sh_quote(&bak_app.to_string_lossy()),
                sh_quote(&app_bundle.to_string_lossy()),
                sh_quote(&bak_app.to_string_lossy()),
                sh_quote(&new_app.to_string_lossy()),
                sh_quote(&app_bundle.to_string_lossy()),
                sh_quote(&bak_app.to_string_lossy()),
                sh_quote(&app_bundle.to_string_lossy()),
                sh_quote(&bak_app.to_string_lossy()),
            );
            let osa_inner = inner.replace('\\', "\\\\").replace('"', "\\\"");
            format!(
                "#!/bin/sh\n\
PID={pid}\n\
APP={app}\n\
TMP={tmp}\n\
i=0\n\
while kill -0 \"$PID\" 2>/dev/null && [ \"$i\" -lt 30 ]; do\n\
  sleep 0.5\n\
  i=$((i + 1))\n\
done\n\
if /usr/bin/osascript -e 'do shell script \"{osa_inner}\" with administrator privileges'; then\n\
  open \"$APP\" &\n\
fi\n\
rm -rf \"$TMP\"\n",
                pid = pid,
                app = sh_quote(&app_bundle.to_string_lossy()),
                tmp = sh_quote(&temp_dir.to_string_lossy()),
                osa_inner = osa_inner,
            )
        };
        fs::write(&script_path, script)
            .map_err(|e| format!("Failed to write update script: {e}"))?;
        Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("Failed to launch update script: {e}"))?;
        Ok(ApplyOutcome::Restarting)
    } else {
        let Some(parent) = current_exe.parent() else {
            let _ = opener::reveal(archive_path);
            return Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()));
        };
        if !dir_is_writable(parent) {
            let _ = opener::reveal(archive_path);
            return Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()));
        }
        let new_bin = temp_dir.join("FreeInk-new");
        let found = extract_file_from_zip(
            archive_path,
            |name| {
                name.ends_with("/Contents/MacOS/FreeInk")
                    || name == "FreeInk"
                    || name.ends_with("/FreeInk")
            },
            &new_bin,
        )?;
        if !found {
            return Err("Update archive does not contain FreeInk binary".into());
        }
        let mut perms = fs::metadata(&new_bin)
            .map_err(|e| format!("Failed to read permissions: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&new_bin, perms)
            .map_err(|e| format!("Failed to set executable permission: {e}"))?;
        let bak_bin = current_exe.with_extension("bak");
        let script = format!(
            "#!/bin/sh\n\
PID={pid}\n\
CUR={cur}\n\
BAK={bak}\n\
NEW={new}\n\
TMP={tmp}\n\
i=0\n\
while kill -0 \"$PID\" 2>/dev/null && [ \"$i\" -lt 30 ]; do\n\
  sleep 0.5\n\
  i=$((i + 1))\n\
done\n\
rm -f \"$BAK\"\n\
mv \"$CUR\" \"$BAK\" || exit 1\n\
if mv \"$NEW\" \"$CUR\"; then\n\
  rm -f \"$BAK\"\n\
  [ {run} = 1 ] && \"$CUR\" >/dev/null 2>&1 &\n\
else\n\
  mv \"$BAK\" \"$CUR\"\n\
fi\n\
rm -rf \"$TMP\"\n",
            pid = pid,
            run = u8::from(relaunch),
            cur = sh_quote(&current_exe.to_string_lossy()),
            bak = sh_quote(&bak_bin.to_string_lossy()),
            new = sh_quote(&new_bin.to_string_lossy()),
            tmp = sh_quote(&temp_dir.to_string_lossy()),
        );
        fs::write(&script_path, script)
            .map_err(|e| format!("Failed to write update script: {e}"))?;
        Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("Failed to launch update script: {e}"))?;
        Ok(ApplyOutcome::Restarting)
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn apply_platform_update(
    offer: &UpdateOffer,
    archive_path: &Path,
    _relaunch: bool,
) -> Result<ApplyOutcome, String> {
    if archive_path.exists() {
        let _ = opener::reveal(archive_path);
        Ok(ApplyOutcome::OpenedExternally(archive_path.to_path_buf()))
    } else {
        let _ = opener::open(&offer.release_url);
        Ok(ApplyOutcome::OpenedExternally(PathBuf::from(
            &offer.release_url,
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::FileOptions;
    use zip::ZipWriter;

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
    fn picks_highest_rust_release_and_prefers_macos_zip() {
        let releases = vec![
            GhRelease {
                tag_name: "v1.3.0".into(),
                html_url: "https://example/draft".into(),
                draft: true,
                prerelease: false,
                assets: vec![GhAsset {
                    name: "FreeInk-1.3.0-rust-macos-arm64.zip".into(),
                    browser_download_url: "https://example/draft.zip".into(),
                    size: 100,
                    digest: None,
                }],
            },
            GhRelease {
                tag_name: "v1.2.0".into(),
                html_url: "https://example/electron".into(),
                draft: false,
                prerelease: false,
                assets: vec![GhAsset {
                    name: "FreeInk-1.2.0-x64.exe".into(),
                    browser_download_url: "https://example/e.exe".into(),
                    size: 100,
                    digest: None,
                }],
            },
            GhRelease {
                tag_name: "v1.0.2".into(),
                html_url: "https://example/rust".into(),
                draft: false,
                prerelease: true,
                assets: vec![
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-macos-arm64.pkg".into(),
                        browser_download_url: "https://example/mac.pkg".into(),
                        size: 200,
                        digest: None,
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-macos-arm64.zip".into(),
                        browser_download_url: "https://example/mac.zip".into(),
                        size: 180,
                        digest: None,
                    },
                    // The installer must never replace the app.
                    GhAsset {
                        name: "FreeInk-1.0.2-setup.exe".into(),
                        browser_download_url: "https://example/setup.exe".into(),
                        size: 90,
                        digest: None,
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-windows-x64.zip".into(),
                        browser_download_url: "https://example/win.zip".into(),
                        size: 190,
                        digest: None,
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-windows-x64.exe".into(),
                        browser_download_url: "https://example/win.exe".into(),
                        size: 210,
                        digest: None,
                    },
                ],
            },
        ];

        let mac = pick_best_release(&releases, "1.0.0", TargetPlatform::MacOs).unwrap();
        assert_eq!(mac.version, "1.0.2");
        assert_eq!(mac.kind, AssetKind::Zip);
        assert_eq!(mac.asset_name, "FreeInk-1.0.2-rust-macos-arm64.zip");

        let win = pick_best_release(&releases, "1.0.0", TargetPlatform::Windows).unwrap();
        assert_eq!(win.kind, AssetKind::Exe);
        assert_eq!(win.asset_name, "FreeInk-1.0.2-rust-windows-x64.exe");

        let pkg_only = vec![GhRelease {
            tag_name: "v1.1.0".into(),
            html_url: "https://example/pkg".into(),
            draft: false,
            prerelease: false,
            assets: vec![
                GhAsset {
                    name: "FreeInk-1.1.0-rust-macos-arm64.pkg".into(),
                    browser_download_url: "https://example/mac.pkg".into(),
                    size: 200,
                    digest: None,
                },
                GhAsset {
                    name: "FreeInk-1.1.0-rust-windows-x64.zip".into(),
                    browser_download_url: "https://example/win.zip".into(),
                    size: 190,
                    digest: None,
                },
            ],
        }];
        assert_eq!(
            pick_best_release(&pkg_only, "1.0.0", TargetPlatform::MacOs)
                .unwrap()
                .kind,
            AssetKind::Pkg
        );
        assert_eq!(
            pick_best_release(&pkg_only, "1.0.0", TargetPlatform::Windows)
                .unwrap()
                .kind,
            AssetKind::Zip
        );

        assert!(pick_best_release(&releases, "1.0.2", TargetPlatform::Windows).is_none());
    }

    #[test]
    fn extracts_matching_file_from_zip() {
        let dir = std::env::temp_dir().join(format!("freeink-upd-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("sample.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            zip.start_file("FreeInk.app/Contents/MacOS/FreeInk", FileOptions::default())
                .unwrap();
            zip.write_all(b"binary-bytes").unwrap();
            zip.finish().unwrap();
        }
        let dest = dir.join("FreeInk-new");
        let found =
            extract_file_from_zip(&zip_path, |n| n.ends_with("/Contents/MacOS/FreeInk"), &dest)
                .unwrap();
        assert!(found);
        assert_eq!(fs::read(&dest).unwrap(), b"binary-bytes");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn windows_swaps_the_program_after_it_ends() {
        let dir = std::env::temp_dir().join(format!("cập nhật & thử {}", uuid::Uuid::new_v4()));
        let temp = dir.join("tải về (1)");
        fs::create_dir_all(&temp).unwrap();
        let (cur, new) = (dir.join("FreeInk.exe"), temp.join("mới.exe"));
        fs::write(&cur, "old").unwrap();
        fs::write(&new, "new").unwrap();
        let mut app = std::process::Command::new("ping")
            .args(["-n", "3", "127.0.0.1"])
            .spawn()
            .unwrap();
        let mut swap = swap_when_closed(&cur, &new, &temp, app.id(), false).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(fs::read(&cur).unwrap(), b"old", "swapped while running");
        app.wait().unwrap();
        swap.wait().unwrap();
        assert_eq!(fs::read(&cur).unwrap(), b"new");
        assert!(!temp.exists() && !cur.with_extension("exe.bak").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
