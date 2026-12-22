//! Puts a downloaded update in the place of the running app, on each system in its own way.

#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::AssetKind;
use super::{current_platform, ApplyOutcome, TargetPlatform, UpdateOffer};
use std::fs::{self, File};
use std::path::Path;
#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;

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
        if entry.name().is_ok_and(|name| predicate(&name)) {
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
pub(super) fn can_swap() -> bool {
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
pub(super) fn apply_platform_update(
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
pub(super) fn apply_platform_update(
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
pub(super) fn apply_platform_update(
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
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn extracts_matching_file_from_zip() {
        let dir = std::env::temp_dir().join(format!("freeink-upd-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("sample.zip");
        {
            let file = File::create(&zip_path).unwrap();
            let mut zip = ZipWriter::new(file);
            zip.start_file(
                "FreeInk.app/Contents/MacOS/FreeInk",
                SimpleFileOptions::default(),
            )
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
        use std::{thread, time::Duration};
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
