//! In-app GitHub Releases auto-updater for the native Rust FreeInk desktop app.
//! Supports background check/download via pure-Rust `ureq` (`rustls`), version
//! comparison against GitHub Releases (including standalone Rust prereleases),
//! and safe self-replacement + restart on Windows and macOS.

use serde::Deserialize;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "huythedev/freeink";
const AUTO_CHECK_DELAY: Duration = Duration::from_secs(15);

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
    Available(UpdateOffer),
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
    started_at: Instant,
    auto_checked: bool,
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
            started_at: Instant::now(),
            auto_checked: false,
            rx: None,
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self.stage,
            UpdateStage::Checking | UpdateStage::Downloading { .. }
        )
    }

    pub fn start_check(&mut self, quiet: bool) {
        if self.is_busy() || matches!(self.stage, UpdateStage::Installing) {
            return;
        }
        self.stage = UpdateStage::Checking;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        thread::spawn(move || {
            let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=15");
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
                let resp = ureq::get(&offer.download_url)
                    .set("User-Agent", &user_agent)
                    .timeout(Duration::from_secs(120))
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
        if !self.auto_checked
            && matches!(self.stage, UpdateStage::Idle)
            && self.started_at.elapsed() >= AUTO_CHECK_DELAY
        {
            self.auto_checked = true;
            self.start_check(true);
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
                            notices.push(UpdaterNotification::Available(offer.clone()));
                            self.stage = UpdateStage::Available(offer);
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
                                quiet: false,
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        notices
    }

    pub fn apply_and_restart(&mut self) -> Result<ApplyOutcome, String> {
        let UpdateStage::ReadyToInstall {
            offer,
            archive_path,
        } = self.stage.clone()
        else {
            return Err("No downloaded update ready to install".into());
        };
        let outcome = apply_platform_update(&offer, &archive_path)?;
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

#[cfg(target_os = "windows")]
fn apply_platform_update(offer: &UpdateOffer, archive_path: &Path) -> Result<ApplyOutcome, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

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

    let pid = std::process::id();
    let script_path = temp_dir.join("apply-update.cmd");
    let bak_exe = current_exe.with_extension("exe.bak");
    let script = format!(
        "@echo off\r\n\
set \"PID={pid}\"\r\n\
set \"CUR={cur}\"\r\n\
set \"BAK={bak}\"\r\n\
set \"NEW={new}\"\r\n\
set \"TMP={tmp}\"\r\n\
for /L %%I in (1,1,30) do (\r\n\
  tasklist /FI \"PID eq %PID%\" 2>NUL | findstr /R /C:\"\\<%PID%\\>\" >NUL\r\n\
  if errorlevel 1 goto swap\r\n\
  timeout /t 1 /nobreak >NUL\r\n\
)\r\n\
:swap\r\n\
if exist \"%BAK%\" del /f /q \"%BAK%\" >NUL 2>&1\r\n\
move /y \"%CUR%\" \"%BAK%\" >NUL 2>&1\r\n\
move /y \"%NEW%\" \"%CUR%\" >NUL 2>&1\r\n\
if errorlevel 1 (\r\n\
  if exist \"%BAK%\" move /y \"%BAK%\" \"%CUR%\" >NUL 2>&1\r\n\
  goto end\r\n\
)\r\n\
start \"\" \"%CUR%\"\r\n\
timeout /t 1 /nobreak >NUL\r\n\
del /f /q \"%BAK%\" >NUL 2>&1\r\n\
:end\r\n\
rmdir /s /q \"%TMP%\" >NUL 2>&1\r\n",
        pid = pid,
        cur = current_exe.display(),
        bak = bak_exe.display(),
        new = new_exe.display(),
        tmp = temp_dir.display(),
    );
    fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write update helper script: {e}"))?;
    let _ = offer;
    Command::new("cmd")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .spawn()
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
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

#[cfg(target_os = "macos")]
fn apply_platform_update(offer: &UpdateOffer, archive_path: &Path) -> Result<ApplyOutcome, String> {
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
        let script = if dir_is_writable(parent) {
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
  open \"$APP\" &\n\
else\n\
  mv \"$BAK\" \"$APP\"\n\
fi\n\
rm -rf \"$TMP\"\n",
                pid = pid,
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
  \"$CUR\" >/dev/null 2>&1 &\n\
else\n\
  mv \"$BAK\" \"$CUR\"\n\
fi\n\
rm -rf \"$TMP\"\n",
            pid = pid,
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
fn apply_platform_update(offer: &UpdateOffer, archive_path: &Path) -> Result<ApplyOutcome, String> {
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
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-macos-arm64.zip".into(),
                        browser_download_url: "https://example/mac.zip".into(),
                        size: 180,
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-windows-x64.zip".into(),
                        browser_download_url: "https://example/win.zip".into(),
                        size: 190,
                    },
                    GhAsset {
                        name: "FreeInk-1.0.2-rust-windows-x64.exe".into(),
                        browser_download_url: "https://example/win.exe".into(),
                        size: 210,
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
                },
                GhAsset {
                    name: "FreeInk-1.1.0-rust-windows-x64.zip".into(),
                    browser_download_url: "https://example/win.zip".into(),
                    size: 190,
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
}
