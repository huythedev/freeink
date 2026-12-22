//! Lets a double-click on a `.freeink` file open this program on Windows, also when it was only
//! downloaded and never installed.

use std::path::Path;
use windows::core::{Result, HSTRING, PCWSTR};
use windows::Win32::System::Registry::{
    RegGetValueW, RegSetKeyValueW, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};

const KIND: &str = "FreeInk.Native";

fn read(key: &str) -> Option<String> {
    let mut text = [0u16; 2048];
    let mut bytes = size_of_val(&text) as u32;
    // SAFETY: `bytes` is the size of `text`, and both outlive the call.
    unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            &HSTRING::from(key),
            PCWSTR::null(),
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

fn write(key: &str, value: &str) -> Result<()> {
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    // SAFETY: the size is that of `value`, which outlives the call.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(format!(r"Software\Classes\{key}")),
            PCWSTR::null(),
            REG_SZ.0,
            Some(value.as_ptr().cast()),
            size_of_val(&value[..]) as u32,
        )
    }
    .ok()
}

/// Take over `.freeink` files, unless another program that still exists opens them: the old
/// installed app passes them on to this one.
pub fn register(program: &Path) -> Result<()> {
    let command_key = format!(r"{KIND}\shell\open\command");
    let command = format!("\"{}\" \"%1\"", program.display());
    let kind = read(".freeink").unwrap_or_default();
    if kind == KIND && read(&command_key).as_deref() == Some(&command) {
        return Ok(());
    }
    if !kind.is_empty() && kind != KIND {
        let other = read(&format!(r"{kind}\shell\open\command")).unwrap_or_default();
        if other
            .split('"')
            .nth(1)
            .is_some_and(|p| Path::new(p).is_file())
        {
            return Ok(());
        }
    }
    write(KIND, "FreeInk note")?;
    write(
        &format!(r"{KIND}\DefaultIcon"),
        &format!("\"{}\",0", program.display()),
    )?;
    write(&command_key, &command)?;
    write(".freeink", KIND)?;
    // SAFETY: this event takes no data.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}
