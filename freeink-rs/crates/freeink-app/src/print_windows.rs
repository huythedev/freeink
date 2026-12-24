//! The printers of Windows, for the print window of the app.

use crate::print::{fit, picture, Found, Printer, Side, Sides};
use freeink_render::RenderResources;
use windows::core::{w, Error, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE};
use windows::Win32::Graphics::{Gdi::*, Printing::*};
use windows::Win32::Storage::Xps::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

/// What `DocumentPropertiesW` returns when the user closes the window with OK.
const ID_OK: i32 = 1;

/// All printers, and the one with this name or the usual one. `set` is a printer whose settings
/// were changed: its driver corrects what does not go together.
pub fn look(name: Option<String>, set: Option<Printer>, wide: bool) -> Found {
    let names = names()?;
    let known = |name: &String| names.contains(name);
    let name = name.or_else(|| set.as_ref().map(|p| p.name.clone()));
    let name = name.filter(known).or_else(|| usual().filter(known));
    let name = name.or_else(|| names.first().cloned());
    let name = name.ok_or("No printer is set up")?;
    let set = match set.filter(|set| set.name == name) {
        Some(set) => set,
        None => Printer {
            wide,
            ..read(&name, ask_driver(&name, None, false)?.unwrap_or_default())?
        },
    };
    let driver = ask_driver(&name, Some(&with_choices(&set)?), false)?;
    Ok((names, read_again(&set, driver.unwrap_or_default())?))
}

/// The window of the driver, with everything that it knows.
pub fn settings(printer: &mut Printer) -> Result<(), String> {
    if let Some(driver) = ask_driver(&printer.name, Some(&with_choices(printer)?), true)? {
        *printer = read_again(printer, driver)?;
    }
    Ok(())
}

/// The same printer after its driver has seen the settings. When it prints one side only, it knows
/// nothing of the choice to turn the sheets by hand.
fn read_again(old: &Printer, driver: Vec<u64>) -> Result<Printer, String> {
    let mut printer = read(&old.name, driver)?;
    if !printer.can_duplex {
        printer.sides = old.sides;
    }
    Ok(printer)
}

fn names() -> Result<Vec<String>, String> {
    let kinds = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut size, mut count) = (0, 0);
    unsafe {
        // The first call fails and tells the size.
        let _ = EnumPrintersW(kinds, None, 4, None, &mut size, &mut count);
        let mut space = vec![0_u64; size as usize / 8 + 1];
        let bytes = std::slice::from_raw_parts_mut(space.as_mut_ptr().cast(), space.len() * 8);
        EnumPrintersW(kinds, None, 4, Some(bytes), &mut size, &mut count)
            .map_err(|e| e.message())?;
        let found: &[PRINTER_INFO_4W] =
            std::slice::from_raw_parts(space.as_ptr().cast(), count as usize);
        let names = found.iter().filter_map(|p| p.pPrinterName.to_string().ok());
        Ok(names.collect())
    }
}

fn usual() -> Option<String> {
    let mut name = [0_u16; 512];
    let mut size = name.len() as u32;
    let found = unsafe { GetDefaultPrinterW(PWSTR(name.as_mut_ptr()), &mut size) };
    found.as_bool().then(|| text(&name))
}

fn text(letters: &[u16]) -> String {
    let end = letters.iter().position(|c| *c == 0);
    String::from_utf16_lossy(&letters[..end.unwrap_or(letters.len())])
}

/// The settings of a printer: the usual ones, or `set` as the driver corrects it. With `window`
/// the user changes them, and `None` is the answer to Cancel.
fn ask_driver(name: &str, set: Option<&[u64]>, window: bool) -> Result<Option<Vec<u64>>, String> {
    struct Open(HANDLE);
    impl Drop for Open {
        fn drop(&mut self) {
            let _ = unsafe { ClosePrinter(self.0) };
        }
    }
    let name = HSTRING::from(name);
    unsafe {
        let mut printer = Open(HANDLE::default());
        OpenPrinterW(&name, &mut printer.0, None).map_err(|e| e.message())?;
        let owner = GetActiveWindow();
        let size = DocumentPropertiesW(owner, printer.0, &name, None, None, 0);
        if size <= 0 {
            return Err(Error::from_win32().message());
        }
        // Old drivers may write less than today's DEVMODEW.
        let size = (size as usize).max(size_of::<DEVMODEW>());
        let mut driver = vec![0_u64; size / 8 + 1];
        let mut mode = DM_OUT_BUFFER.0;
        if set.is_some() {
            mode |= DM_IN_BUFFER.0;
        }
        if window {
            mode |= DM_IN_PROMPT.0;
        }
        let out = Some(driver.as_mut_ptr().cast());
        let set = set.map(|set| set.as_ptr().cast());
        match DocumentPropertiesW(owner, printer.0, &name, out, set, mode) {
            ID_OK => Ok(Some(driver)),
            e if e < 0 => Err(Error::from_win32().message()),
            _ => Ok(None),
        }
    }
}

/// The settings that a driver wrote.
fn mode_of(driver: &mut [u64]) -> Result<&mut DEVMODEW, String> {
    if size_of_val(driver) < size_of::<DEVMODEW>() {
        return Err("No printer is set up".into());
    }
    // SAFETY: it is large enough, and any numbers make a DEVMODEW.
    Ok(unsafe { &mut *driver.as_mut_ptr().cast::<DEVMODEW>() })
}

/// The settings for the driver, with the choices of the print window in them.
fn with_choices(printer: &Printer) -> Result<Vec<u64>, String> {
    let mut driver = printer.driver.clone();
    let mode = mode_of(&mut driver)?;
    let sheet = unsafe { &mut mode.Anonymous1.Anonymous1 };
    sheet.dmOrientation = if printer.wide {
        DMORIENT_LANDSCAPE as i16
    } else {
        DMORIENT_PORTRAIT as i16
    };
    mode.dmFields |= DM_ORIENTATION;
    if sheet.dmPaperSize != printer.paper {
        sheet.dmPaperSize = printer.paper;
        // A size or a name of a paper would win over its number.
        mode.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH | DM_FORMNAME);
        mode.dmFields |= DM_PAPERSIZE;
    }
    if printer.max_copies > 1 {
        sheet.dmCopies = printer.copies as i16;
        mode.dmCollate = DMCOLLATE_TRUE;
        mode.dmFields |= DM_COPIES | DM_COLLATE;
    }
    if printer.can_color {
        mode.dmColor = if printer.color {
            DMCOLOR_COLOR
        } else {
            DMCOLOR_MONOCHROME
        };
        mode.dmFields |= DM_COLOR;
    }
    if printer.can_duplex {
        mode.dmDuplex = match printer.sides {
            Sides::One => DMDUP_SIMPLEX,
            // Along the long edge of the paper, however it lies.
            Sides::Long => DMDUP_VERTICAL,
            Sides::Short => DMDUP_HORIZONTAL,
        };
        mode.dmFields |= DM_DUPLEX;
    }
    Ok(driver)
}

/// What a printer can do and is set to.
fn read(name: &str, mut driver: Vec<u64>) -> Result<Printer, String> {
    let settings = *mode_of(&mut driver)?;
    let device = HSTRING::from(name);
    let mode = driver.as_ptr().cast::<DEVMODEW>();
    let ask = |what, answer: PWSTR| unsafe {
        DeviceCapabilitiesW(&device, PCWSTR::null(), what, answer, Some(mode))
    };
    let count = ask(DC_PAPERS, PWSTR::null()).max(0) as usize;
    let (mut numbers, mut names) = (vec![0_u16; count], vec![0_u16; count * 64]);
    if ask(DC_PAPERNAMES, PWSTR::null()) == count as i32 {
        ask(DC_PAPERS, PWSTR(numbers.as_mut_ptr()));
        ask(DC_PAPERNAMES, PWSTR(names.as_mut_ptr()));
    }
    let papers = numbers.iter().zip(names.as_chunks::<64>().0);
    let papers = papers.map(|(number, name)| (*number as i16, text(name)));
    let can = |what| ask(what, PWSTR::null());

    let device = unsafe { CreateICW(w!("WINSPOOL"), &device, None, Some(mode)) };
    if device.is_invalid() {
        return Err(Error::from_win32().message());
    }
    let device = Job(device);
    let size = |what| unsafe { GetDeviceCaps(device.0, what) } as f32;
    // SAFETY: these are plain numbers.
    let (mode, sheet) = unsafe { (&settings, &settings.Anonymous1.Anonymous1) };
    let max_copies = can(DC_COPIES).clamp(1, 999) as u16;
    let can_color = can(DC_COLORDEVICE) != 0;
    let can_duplex = can(DC_DUPLEX) == 1;
    Ok(Printer {
        name: name.into(),
        papers: papers.filter(|(_, name)| !name.is_empty()).collect(),
        max_copies,
        can_color,
        can_duplex,
        paper: sheet.dmPaperSize,
        copies: (sheet.dmCopies.max(1) as u16).min(max_copies),
        color: can_color
            && !(mode.dmFields.contains(DM_COLOR) && mode.dmColor == DMCOLOR_MONOCHROME),
        sides: match mode.dmDuplex {
            DMDUP_VERTICAL if can_duplex => Sides::Long,
            DMDUP_HORIZONTAL if can_duplex => Sides::Short,
            _ => Sides::One,
        },
        wide: sheet.dmOrientation == DMORIENT_LANDSCAPE as i16,
        sheet: [size(PHYSICALWIDTH), size(PHYSICALHEIGHT)],
        area: [
            size(PHYSICALOFFSETX),
            size(PHYSICALOFFSETY),
            size(HORZRES),
            size(VERTRES),
        ],
        driver,
    })
}

/// A printer to draw on. Any thread may use it, one at a time.
pub struct Job(HDC);
unsafe impl Send for Job {}

impl Drop for Job {
    fn drop(&mut self) {
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// `None` when the user cancels, such as when asked for a file name.
pub fn start(printer: &Printer, title: &str) -> Result<Option<Job>, String> {
    start_into(printer, title, None)
}

fn start_into(printer: &Printer, title: &str, file: Option<&str>) -> Result<Option<Job>, String> {
    let driver = with_choices(printer)?;
    let name = HSTRING::from(&printer.name);
    let device = unsafe { CreateDCW(w!("WINSPOOL"), &name, None, Some(driver.as_ptr().cast())) };
    if device.is_invalid() {
        return Err(Error::from_win32().message());
    }
    let job = Job(device);
    let title = HSTRING::from(title);
    let file = file.map(HSTRING::from);
    let document = DOCINFOW {
        cbSize: size_of::<DOCINFOW>() as i32,
        lpszDocName: PCWSTR(title.as_ptr()),
        lpszOutput: file.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
        ..Default::default()
    };
    if unsafe { StartDocW(job.0, &document) } > 0 {
        return Ok(Some(job));
    }
    let error = Error::from_win32();
    if error.code() == ERROR_CANCELLED.to_hresult() {
        return Ok(None);
    }
    Err(error.message())
}

impl Job {
    pub fn print(&self, sides: &[Side], gray: bool) -> Result<(), String> {
        let mut resources = RenderResources::new();
        for side in sides {
            if let Err(e) = self.print_side(side, gray, &mut resources) {
                unsafe { AbortDoc(self.0) };
                return Err(e);
            }
        }
        ok(unsafe { EndDoc(self.0) })
    }

    fn print_side(&self, side: &Side, gray: bool, r: &mut RenderResources) -> Result<(), String> {
        let Some(page) = &side.page else {
            return unsafe { ok(StartPage(self.0)).and_then(|()| ok(EndPage(self.0))) };
        };
        let size = |cap| unsafe { GetDeviceCaps(self.0, cap) } as f32;
        let (paper_w, paper_h) = (size(HORZRES), size(VERTRES));
        let (scale, turn) = fit(page, paper_w, paper_h);
        // Up to 384 dots per inch: at 600, a page would take 130 MB.
        let ([w, h], mut dots) = picture(page, scale, turn, gray, r)?;
        if side.upside_down {
            dots.as_chunks_mut::<4>().0.reverse();
        }
        // Windows wants blue first, and pictures that start at the bottom.
        for dot in dots.as_chunks_mut::<4>().0 {
            dot.swap(0, 2);
        }
        let dots = dots.chunks_exact(w * 4).rev().collect::<Vec<_>>().concat();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: h as i32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let fit = (paper_w / w as f32).min(paper_h / h as f32);
        let (print_w, print_h) = (w as f32 * fit, h as f32 * fit);
        unsafe {
            ok(StartPage(self.0))?;
            ok(StretchDIBits(
                self.0,
                ((paper_w - print_w) / 2.0) as i32,
                ((paper_h - print_h) / 2.0) as i32,
                print_w as i32,
                print_h as i32,
                0,
                0,
                w as i32,
                h as i32,
                Some(dots.as_ptr().cast()),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            ))?;
            ok(EndPage(self.0))
        }
    }
}

fn ok(result: i32) -> Result<(), String> {
    if result > 0 {
        Ok(())
    } else {
        Err(Error::from_win32().message())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::tests::slide;
    use freeink_core::Note;

    /// Windows prints into a PDF, which shows what a printer would get.
    #[test]
    fn pages_reach_the_printer() {
        const PDF: &str = "Microsoft Print to PDF";
        if !names().unwrap().contains(&PDF.into()) {
            return println!("this PC has no PDF printer");
        }
        let (names, mut printer) = look(Some(PDF.into()), None, false).unwrap();
        println!(
            "{names:?} {:?}",
            Printer {
                driver: vec![],
                ..printer.clone()
            }
        );
        assert!(printer.can_color && printer.color && !printer.wide);
        assert!(printer.sheet[1] > printer.sheet[0] && printer.area[2] > 1000.);
        // Another paper, on its side.
        let is_a5 = |(_, name): &&(i16, String)| name.starts_with("A5");
        printer.paper = printer.papers.iter().find(is_a5).unwrap().0;
        printer.wide = true;
        let (_, printer) = look(None, Some(printer), true).unwrap();
        assert!(printer.wide && printer.sheet[0] > printer.sheet[1]);
        let ratio = printer.sheet[0] / printer.sheet[1];
        assert!((ratio - 210. / 148.).abs() < 0.02, "{:?}", printer.sheet);

        let mut note = Note::welcome("n".into(), 0);
        note.pages.push(slide());
        note.pages[1].items = note.pages[0].items.clone();
        let file = std::env::temp_dir().join(format!("print-{}.pdf", uuid::Uuid::new_v4()));
        let job = start_into(&printer, "Test – in thử", file.to_str()).unwrap();
        let mut sides: Vec<Side> = note
            .pages
            .into_iter()
            .map(|page| Side {
                page: Some(page),
                upside_down: false,
            })
            .collect();
        sides.push(Side {
            upside_down: true,
            ..sides[0].clone()
        });
        sides.push(Side {
            page: None,
            upside_down: true,
        });
        assert_eq!(job.unwrap().print(&sides, false), Ok(()));
        // The spooler writes the file a little later.
        let mut pdf = Err(lopdf::Error::DictKey("none".into()));
        for _ in 0..60 {
            pdf = lopdf::Document::load(&file);
            if pdf.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        assert_eq!(pdf.unwrap().get_pages().len(), 4);
        if let Some(keep) = std::env::var_os("FREEINK_KEEP_PRINT") {
            std::fs::copy(&file, keep).unwrap();
        }
        let _ = std::fs::remove_file(file);
    }
}
