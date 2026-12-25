//! Lets a double-click on a `.freeink` file open this program on Windows, also when it was only
//! downloaded and never installed. An installed one also tells Windows its version.

use std::path::Path;
use windows::core::{Result, HSTRING};
use windows::Win32::System::Registry::{
    RegGetValueW, RegSetKeyValueW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

/// Under our own key, which the uninstaller deletes.
const ICONS_OF: &str = r"Software\Classes\FreeInk.Native";
const KIND: &str = "FreeInk.Native";
const PDF_PROGRAMS: &str = r".pdf\OpenWithProgids";
/// Written by `installer/windows.iss`.
const INSTALLED: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\org.freeink.native_is1";

pub fn read(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 2048];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: `bytes` is the size of `text`, and both outlive the call.
    unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    }
    .ok()
    .ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&text[..end]))
}

fn class(key: &str) -> Option<String> {
    read(HKEY_CLASSES_ROOT, key, "")
}

fn write(key: &str, name: &str, value: &str) -> Result<()> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: the size is that of `value`, which outlives the call.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size_of_val(&value[..]) as u32,
        )
    }
    .ok()
}

fn write_class(key: &str, value: &str) -> Result<()> {
    write(&format!(r"Software\Classes\{key}"), "", value)
}

pub fn is_for_everybody(program: &Path) -> bool {
    read(HKEY_LOCAL_MACHINE, INSTALLED, "InstallLocation")
        .is_some_and(|place| program.parent() == Some(Path::new(&place)))
}

/// The settings of Windows list the installed app. Without this they would keep the version of
/// the installer after the app updated itself.
pub fn show_version(program: &Path) -> Result<()> {
    let listed = |name| read(HKEY_CURRENT_USER, INSTALLED, name);
    let version = env!("CARGO_PKG_VERSION");
    match listed("InstallLocation") {
        Some(place)
            if program.parent() == Some(Path::new(&place))
                && listed("DisplayVersion").as_deref() != Some(version) =>
        {
            write(INSTALLED, "DisplayVersion", version)
        }
        _ => Ok(()),
    }
}

/// Take over `.freeink` files, unless another program that still exists opens them: the old
/// installed app passes them on to this one. PDFs only get this app in their "Open with" menu.
pub fn register(program: &Path) -> Result<()> {
    let command_key = format!(r"{KIND}\shell\open\command");
    let command = format!("\"{}\" \"%1\"", program.display());
    let kind = class(".freeink").unwrap_or_default();
    let listed = read(HKEY_CLASSES_ROOT, PDF_PROGRAMS, KIND).is_some();
    if kind == KIND && class(&command_key).as_deref() == Some(&command) && listed {
        return Ok(());
    }
    if !kind.is_empty() && kind != KIND {
        let other = class(&format!(r"{kind}\shell\open\command")).unwrap_or_default();
        if other
            .split('"')
            .nth(1)
            .is_some_and(|p| Path::new(p).is_file())
        {
            return Ok(());
        }
    }
    write_class(KIND, "FreeInk note")?;
    write_class(
        &format!(r"{KIND}\DefaultIcon"),
        &format!("\"{}\",0", program.display()),
    )?;
    write_class(&command_key, &command)?;
    write_class(".freeink", KIND)?;
    write(&format!(r"Software\Classes\{PDF_PROGRAMS}"), KIND, "")?;
    tell_explorer();
    Ok(())
}

/// An update replaces the program where it is. Windows would go on showing the old icon on
/// shortcuts until it is told, so the first start of every version tells it. A notice about the
/// changed file alone, or a new Explorer, does not help.
pub fn refresh_icons() -> Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    if read(HKEY_CURRENT_USER, ICONS_OF, "IconsOf").as_deref() != Some(version) {
        write(ICONS_OF, "IconsOf", version)?;
        tell_explorer();
    }
    Ok(())
}

fn tell_explorer() {
    // SAFETY: this event takes no data.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}
