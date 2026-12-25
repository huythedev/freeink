//! Puts a new version in the place of this app, on each system in its own way.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// What an update replaces: the program, or on a Mac the whole bundle around it. `None` if this
/// app was not installed in a way that can be updated.
pub(super) fn installed() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    if cfg!(windows) {
        return Some(program);
    }
    let bundle = program.ancestors().nth(3)?;
    bundle
        .extension()
        .is_some_and(|e| e == "app")
        .then(|| bundle.into())
}

/// The file inside `installed` that runs.
pub(super) fn program(installed: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        installed.join("Contents/MacOS/FreeInk")
    } else {
        installed.into()
    }
}

/// Whether the installer put this app there for everybody. Then only an administrator may replace
/// it, and what the user can write to must never get there without a new check: the installer does
/// all of that.
pub(super) fn for_everybody() -> bool {
    #[cfg(all(windows, not(debug_assertions)))]
    return installed().is_some_and(|program| crate::file_type::is_for_everybody(&program));
    #[cfg(not(all(windows, not(debug_assertions))))]
    false
}

/// Windows asks for an administrator. Then the installer closes this app, replaces and opens it.
pub(super) fn run_setup(setup: &Path) -> std::io::Result<Child> {
    let quiet = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"];
    Command::new(setup)
        .args(["/ALLUSERS", "/UPDATE=1"])
        .args(quiet)
        .spawn()
}

fn dir_is_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".freeink-write-test-{}", std::process::id()));
    let writable = File::create(&probe).is_ok();
    let _ = fs::remove_file(&probe);
    writable
}

/// Whether the app can be replaced without a question to the user.
pub(super) fn can_swap(installed: &Path) -> bool {
    // An app from the .pkg of 1.13.0 or older belongs to root, even inside a writable folder.
    installed.parent().is_some_and(dir_is_writable)
        && (installed.is_file() || dir_is_writable(installed))
}

/// Unpack a finished download, and try whether this computer can run it at all.
pub(super) fn prepare(download: &Path) -> Result<PathBuf, String> {
    let new = unpack(download)?;
    let mut check = Command::new(program(&new))
        .arg(super::CHECK)
        .spawn()
        .map_err(|e| format!("The new version does not start: {e}"))?;
    let end = Instant::now() + Duration::from_secs(60);
    while Instant::now() < end {
        match check.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(new),
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            _ => break,
        }
    }
    let _ = check.kill();
    let _ = check.wait();
    Err("The new version does not start on this computer".into())
}

#[cfg(not(target_os = "macos"))]
fn unpack(download: &Path) -> Result<PathBuf, String> {
    Ok(download.into())
}

#[cfg(target_os = "macos")]
fn unpack(download: &Path) -> Result<PathBuf, String> {
    let folder = download.with_file_name("extracted");
    let _ = fs::remove_dir_all(&folder);
    let unpacked = Command::new("ditto")
        .args(["-x", "-k"])
        .args([download, &folder])
        .status();
    let new = folder.join("FreeInk.app");
    if unpacked.is_ok_and(|status| status.success()) && program(&new).is_file() {
        Ok(new)
    } else {
        Err("The download is damaged".into())
    }
}

/// When the app `pid` has ended, `new` takes the place of `installed`, which moves to `away`.
/// If that fails, everything stays. `temp` is deleted at the end.
pub(super) struct Swap<'a> {
    pub installed: &'a Path,
    pub new: &'a Path,
    pub away: &'a Path,
    pub temp: &'a Path,
    pub pid: u32,
    pub relaunch: bool,
}

/// Paths come as variables: a script cannot hold letters such as "ễ", which are common in
/// Windows user names. Programs come with their folder: Git has another `find`, which would not wait.
#[cfg(not(target_os = "macos"))]
const SWAP_SCRIPT: &str = "@echo off\r\n\
for /L %%I in (1,1,60) do (\r\n\
  %SystemRoot%\\System32\\tasklist /FI \"PID eq %FREEINK_PID%\" /NH 2>NUL | %SystemRoot%\\System32\\find \"%FREEINK_PID%\" >NUL || goto swap\r\n\
  %SystemRoot%\\System32\\ping -n 2 127.0.0.1 >NUL\r\n\
)\r\n\
:swap\r\n\
del /f /q \"%FREEINK_AWAY%\" >NUL 2>&1\r\n\
move /y \"%FREEINK_CUR%\" \"%FREEINK_AWAY%\" >NUL 2>&1 || goto start\r\n\
move /y \"%FREEINK_NEW%\" \"%FREEINK_CUR%\" >NUL 2>&1 || move /y \"%FREEINK_AWAY%\" \"%FREEINK_CUR%\" >NUL 2>&1\r\n\
:start\r\n\
if \"%FREEINK_RUN%\"==\"1\" start \"\" \"%FREEINK_CUR%\"\r\n\
rmdir /s /q \"%FREEINK_TMP%\" >NUL 2>&1\r\n";

#[cfg(not(target_os = "macos"))]
pub(super) fn swap(swap: &Swap) -> std::io::Result<Child> {
    let script = swap.temp.join("apply-update.cmd");
    fs::write(&script, SWAP_SCRIPT)?;
    let mut command = Command::new("cmd");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command
            .raw_arg(format!("/D /C \"\"{}\"\"", script.display()))
            .creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    command
        .env("FREEINK_PID", swap.pid.to_string())
        .env("FREEINK_CUR", swap.installed)
        .env("FREEINK_AWAY", swap.away)
        .env("FREEINK_NEW", swap.new)
        .env("FREEINK_TMP", swap.temp)
        .env("FREEINK_RUN", if swap.relaunch { "1" } else { "0" })
        .spawn()
}

#[cfg(target_os = "macos")]
pub(super) fn swap(swap: &Swap) -> std::io::Result<Child> {
    let quote = |text: &str| format!("'{}'", text.replace('\'', r"'\''"));
    let path = |path: &Path| quote(&path.to_string_lossy());
    let (app, new, away) = (path(swap.installed), path(swap.new), path(swap.away));
    let mut script = format!(
        "i=0; while kill -0 {} 2>/dev/null && [ $i -lt 60 ]; do sleep 0.5; i=$((i + 1)); done
         rm -rf {away} && mv {app} {away} && {{ mv {new} {app} || mv {away} {app}; }}",
        swap.pid
    );
    if !can_swap(swap.installed) {
        // The new version belongs to the user, so this question comes only once.
        let user = std::env::var("USER").unwrap_or_default();
        script = format!("{script}\nchown -R {} {away}", quote(&user));
        script = format!(
            "/usr/bin/osascript -e 'on run argv' -e 'do shell script (item 1 of argv) with \
             administrator privileges' -e 'end run' {}",
            quote(&script)
        );
    }
    if swap.relaunch {
        script = format!("{script}\nopen {app}");
    }
    let script = format!("{script}\nrm -rf {}", path(swap.temp));
    Command::new("/bin/sh").args(["-c", &script]).spawn()
}

#[cfg(all(test, any(windows, target_os = "macos")))]
mod tests {
    use super::*;

    #[test]
    fn the_new_version_takes_the_place_after_the_app_ends() {
        let dir = std::env::temp_dir().join(format!("cập nhật's & thử {}", uuid::Uuid::new_v4()));
        let temp = dir.join("tải về (1)");
        fs::create_dir_all(&temp).unwrap();
        let (app, new, away) = (dir.join("FreeInk"), temp.join("mới"), dir.join("trước"));
        let folders = cfg!(target_os = "macos");
        let write = |path: &Path, text| {
            if folders {
                fs::create_dir_all(path).unwrap();
            }
            fs::write(
                if folders {
                    path.join("in")
                } else {
                    path.into()
                },
                text,
            )
            .unwrap();
        };
        let read = |path: &Path| {
            fs::read_to_string(if folders {
                path.join("in")
            } else {
                path.into()
            })
        };
        write(&app, "old");
        write(&new, "new");
        write(&away, "older");
        let mut running = if cfg!(windows) {
            Command::new("ping").args(["-n", "3", "127.0.0.1"]).spawn()
        } else {
            Command::new("sleep").arg("2").spawn()
        }
        .unwrap();
        let swap_with = |new: &Path, pid| {
            let (installed, away, temp) = (&app, &away, &temp);
            let relaunch = false;
            swap(&Swap {
                installed,
                new,
                away,
                temp,
                pid,
                relaunch,
            })
            .unwrap()
        };
        let mut swapping = swap_with(&new, running.id());
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(read(&app).unwrap(), "old", "swapped while running");
        running.wait().unwrap();
        swapping.wait().unwrap();
        assert_eq!(read(&app).unwrap(), "new");
        assert_eq!(read(&away).unwrap(), "old");
        assert!(!temp.exists());

        // Without a new version everything stays.
        fs::create_dir_all(&temp).unwrap();
        swap_with(&new, running.id()).wait().unwrap();
        assert_eq!(read(&app).unwrap(), "new");
        fs::remove_dir_all(&dir).unwrap();
    }
}
