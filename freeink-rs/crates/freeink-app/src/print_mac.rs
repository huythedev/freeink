//! The printers of the Mac, for the print window of the app. CUPS, the print system of macOS, takes
//! a PDF, so ink and text stay sharp at any size.

use crate::print::{fit, Found, Printer, Side, Sides};
use freeink_core::PAGE_W;
use freeink_render::RenderResources;
use objc2_core_foundation::{CFData, CFMutableData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::*;
use std::ffi::{c_char, c_int, CStr, CString};
use std::ptr::null_mut;

/// CUPS measures paper in hundredths of a millimetre.
const POINT: f32 = 2540. / 72.;
const FAILED: &str = "Could not draw the page";

#[allow(non_camel_case_types)]
mod cups {
    use std::ffi::{c_char, c_int, c_uint, c_void};

    #[repr(C)]
    pub struct cups_option_t {
        pub name: *mut c_char,
        pub value: *mut c_char,
    }

    #[repr(C)]
    pub struct cups_dest_t {
        pub name: *mut c_char,
        pub instance: *mut c_char,
        pub is_default: c_int,
        pub num_options: c_int,
        pub options: *mut cups_option_t,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct cups_size_t {
        pub media: [c_char; 128],
        pub width: c_int,
        pub length: c_int,
        pub bottom: c_int,
        pub left: c_int,
        pub right: c_int,
        pub top: c_int,
    }

    // A null connection is the usual one of this thread.
    #[link(name = "cups")]
    extern "C" {
        pub fn cupsGetDests2(http: *mut c_void, dests: *mut *mut cups_dest_t) -> c_int;
        pub fn cupsFreeDests(count: c_int, dests: *mut cups_dest_t);
        pub fn cupsCopyDestInfo(http: *mut c_void, dest: *mut cups_dest_t) -> *mut c_void;
        pub fn cupsFreeDestInfo(info: *mut c_void);
        pub fn cupsCheckDestSupported(
            http: *mut c_void,
            dest: *mut cups_dest_t,
            info: *mut c_void,
            option: *const c_char,
            value: *const c_char,
        ) -> c_int;
        pub fn cupsGetDestMediaCount(
            http: *mut c_void,
            dest: *mut cups_dest_t,
            info: *mut c_void,
            flags: c_uint,
        ) -> c_int;
        pub fn cupsGetDestMediaByIndex(
            http: *mut c_void,
            dest: *mut cups_dest_t,
            info: *mut c_void,
            index: c_int,
            flags: c_uint,
            size: *mut cups_size_t,
        ) -> c_int;
        pub fn cupsGetOption(
            name: *const c_char,
            count: c_int,
            options: *mut cups_option_t,
        ) -> *const c_char;
        pub fn cupsPrintFile2(
            http: *mut c_void,
            name: *const c_char,
            file: *const c_char,
            title: *const c_char,
            count: c_int,
            options: *mut cups_option_t,
        ) -> c_int;
        pub fn cupsLastErrorString() -> *const c_char;
    }
}
use cups::*;

/// # Safety
/// The text must end with a zero, or be null.
unsafe fn text(letters: *const c_char) -> String {
    if letters.is_null() {
        return String::new();
    }
    CStr::from_ptr(letters).to_string_lossy().into_owned()
}

fn last_error() -> String {
    // SAFETY: CUPS keeps the text until the next call in this thread.
    unsafe { text(cupsLastErrorString()) }
}

/// The printers that are set up on this Mac.
struct Queues {
    first: *mut cups_dest_t,
    count: c_int,
}

impl Drop for Queues {
    fn drop(&mut self) {
        unsafe { cupsFreeDests(self.count, self.first) };
    }
}

impl Queues {
    fn new() -> Self {
        let mut first = null_mut();
        let count = unsafe { cupsGetDests2(null_mut(), &mut first) };
        Self { first, count }
    }

    /// Each printer with the name that the user knows. Two may have the same one.
    fn all(&self) -> Vec<(String, &cups_dest_t)> {
        if self.first.is_null() {
            return Vec::new();
        }
        // SAFETY: CUPS gave so many of them.
        let all = unsafe { std::slice::from_raw_parts(self.first, self.count as usize) };
        // CUPS also tells of printers in the network that were never set up; those have no address
        // on this Mac.
        let is_ours = |dest: &&cups_dest_t| {
            dest.instance.is_null() && !option(dest, c"printer-uri-supported").is_empty()
        };
        let all = all.iter().filter(is_ours);
        let known = |dest: &cups_dest_t| {
            let name = option(dest, c"printer-info");
            if name.is_empty() {
                unsafe { text(dest.name) }
            } else {
                name
            }
        };
        let named: Vec<_> = all.map(|dest| (known(dest), dest)).collect();
        let is_twice = |name: &str| named.iter().filter(|(n, _)| n == name).count() > 1;
        let full = |(name, dest): &(String, &'_ cups_dest_t)| {
            let queue = unsafe { text(dest.name) };
            if is_twice(name) && *name != queue {
                format!("{name} ({queue})")
            } else {
                name.clone()
            }
        };
        named.iter().map(|one| (full(one), one.1)).collect()
    }
}

fn option(dest: &cups_dest_t, name: &CStr) -> String {
    // SAFETY: the options are those of the printer.
    unsafe { text(cupsGetOption(name.as_ptr(), dest.num_options, dest.options)) }
}

/// What a printer can do.
struct Abilities<'a> {
    dest: &'a cups_dest_t,
    info: *mut std::ffi::c_void,
}

impl Drop for Abilities<'_> {
    fn drop(&mut self) {
        unsafe { cupsFreeDestInfo(self.info) };
    }
}

impl<'a> Abilities<'a> {
    fn of(dest: &'a cups_dest_t) -> Result<Self, String> {
        let info = unsafe { cupsCopyDestInfo(null_mut(), std::ptr::from_ref(dest).cast_mut()) };
        if info.is_null() {
            return Err(last_error());
        }
        Ok(Self { dest, info })
    }

    fn dest(&self) -> *mut cups_dest_t {
        std::ptr::from_ref(self.dest).cast_mut()
    }

    fn can(&self, option: &CStr, value: &CStr) -> bool {
        let (option, value) = (option.as_ptr(), value.as_ptr());
        let known =
            unsafe { cupsCheckDestSupported(null_mut(), self.dest(), self.info, option, value) };
        known != 0
    }

    /// The papers with their numbers.
    fn papers(&self) -> Vec<(i16, cups_size_t)> {
        let (dest, info) = (self.dest(), self.info);
        let count = unsafe { cupsGetDestMediaCount(null_mut(), dest, info, 0) };
        let read = |i: c_int| {
            // SAFETY: these are plain numbers.
            let mut size: cups_size_t = unsafe { std::mem::zeroed() };
            let found = unsafe { cupsGetDestMediaByIndex(null_mut(), dest, info, i, 0, &mut size) };
            (found != 0 && size.width > 0 && size.length > 0).then_some((i as i16, size))
        };
        (0..count).filter_map(read).collect()
    }
}

/// `iso_a4_210x297mm` is "A4 (210 × 297 mm)" for the user.
fn paper_name(size: &cups_size_t) -> String {
    let media = unsafe { text(size.media.as_ptr()) };
    let mut parts = media.split('_');
    let (class, name) = (parts.next(), parts.next().unwrap_or_default());
    let millimetres = |n: c_int| (n + 50) / 100;
    let size = format!(
        "{} × {} mm",
        millimetres(size.width),
        millimetres(size.length)
    );
    if name.is_empty() || class == Some("custom") {
        return size;
    }
    let mut name = name.replace('-', " ");
    name[..1].make_ascii_uppercase();
    if class == Some("jis") {
        name = format!("JIS {name}");
    }
    format!("{name} ({size})")
}

/// The width and height of the paper that is chosen in the settings of the Mac. A printer often
/// says "Letter" where everyone has A4.
fn usual_paper() -> [f32; 2] {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    // SAFETY: the messages and their types are those of the AppKit headers.
    let size: CGSize = unsafe {
        let info: Retained<AnyObject> = msg_send![class!(NSPrintInfo), new];
        msg_send![&info, paperSize]
    };
    [size.width, size.height].map(|side| side as f32 * POINT)
}

/// The paper and its area, turned so that it lies on its side, or back. The top of a page that lies
/// on its side is at the right edge of the paper.
fn turned([w, h]: [f32; 2], area: [f32; 4], back: bool) -> ([f32; 2], [f32; 4]) {
    let [left, top, area_w, area_h] = area;
    let area = if back {
        [h - top - area_h, left, area_h, area_w]
    } else {
        [top, w - left - area_w, area_h, area_w]
    };
    ([h, w], area)
}

/// All printers, and the one with this name or the usual one. `set` is a printer whose settings
/// were changed.
pub fn look(name: Option<String>, set: Option<Printer>, wide: bool) -> Found {
    let queues = Queues::new();
    let all = queues.all();
    let named = |name: &String| all.iter().find(|(n, _)| n == name);
    let wanted = name.or_else(|| set.as_ref().map(|p| p.name.clone()));
    let found = wanted.as_ref().and_then(named);
    let found = found.or_else(|| all.iter().find(|(_, dest)| dest.is_default != 0));
    let (name, dest) = found.or(all.first()).ok_or("No printer is set up")?;
    let abilities = Abilities::of(dest)?;
    let papers = abilities.papers();
    let set = set.filter(|set| set.name == *name);
    let paper = match &set {
        Some(set) => papers.iter().find(|(number, _)| *number == set.paper),
        None => {
            let usual = usual_paper();
            papers.iter().find(|(_, size)| {
                let size = [size.width as f32, size.length as f32];
                size.iter().zip(usual).all(|(a, b)| (a - b).abs() < 100.)
            })
        }
    };
    let (paper, size) = paper.or(papers.first()).ok_or("No printer is set up")?;
    let edge = |edge: c_int| edge as f32;
    let mut sheet = [edge(size.width), edge(size.length)];
    let mut area = [
        edge(size.left),
        edge(size.top),
        edge(size.width - size.left - size.right),
        edge(size.length - size.top - size.bottom),
    ];
    if wide {
        (sheet, area) = turned(sheet, area, false);
    }
    let can_color = abilities.can(c"print-color-mode", c"color");
    let printer = Printer {
        name: name.clone(),
        papers: papers
            .iter()
            .map(|(n, size)| (*n, paper_name(size)))
            .collect(),
        max_copies: if abilities.can(c"copies", c"99") {
            99
        } else {
            1
        },
        can_color,
        can_duplex: abilities.can(c"sides", c"two-sided-long-edge"),
        paper: *paper,
        copies: set.as_ref().map_or(1, |set| set.copies),
        color: set.as_ref().map_or(can_color, |set| set.color),
        sides: set.map_or(Sides::One, |set| set.sides),
        wide,
        sheet,
        area,
        driver: Vec::new(),
    };
    Ok((all.into_iter().map(|(name, _)| name).collect(), printer))
}

/// What is told to CUPS.
pub struct Job {
    queue: CString,
    title: CString,
    options: Vec<(&'static CStr, CString)>,
    /// The upright paper and the part of it that the printer reaches.
    sheet: [f32; 2],
    area: [f32; 4],
}

pub fn start(printer: &Printer, title: &str) -> Result<Option<Job>, String> {
    let queues = Queues::new();
    let all = queues.all();
    let found = all.iter().find(|(name, _)| *name == printer.name);
    let (_, dest) = found.ok_or("No printer is set up")?;
    if option(dest, c"auth-info-required").contains("password") {
        return Err("This printer asks for a password. Use the print window of the system".into());
    }
    let papers = Abilities::of(dest)?.papers();
    let paper = papers.iter().find(|(number, _)| *number == printer.paper);
    let (_, paper) = paper.ok_or("No printer is set up")?;
    let word = |text: &str| CString::new(text.replace('\0', "")).unwrap_or_default();
    let mut options = vec![
        (c"media", word(&unsafe { text(paper.media.as_ptr()) })),
        (c"copies", word(&printer.copies.to_string())),
        (
            c"multiple-document-handling",
            word("separate-documents-collated-copies"),
        ),
        // The pages are placed on the paper already.
        (c"print-scaling", word("none")),
    ];
    if printer.can_color {
        let color = if printer.color { "color" } else { "monochrome" };
        options.push((c"print-color-mode", word(color)));
    }
    if printer.can_duplex {
        let sides = match printer.sides {
            Sides::One => "one-sided",
            Sides::Long => "two-sided-long-edge",
            Sides::Short => "two-sided-short-edge",
        };
        options.push((c"sides", word(sides)));
    }
    let (sheet, area) = if printer.wide {
        turned(printer.sheet, printer.area, true)
    } else {
        (printer.sheet, printer.area)
    };
    // The protocol has no room for more than 255 bytes.
    let title: String = title.chars().take(60).collect();
    Ok(Some(Job {
        queue: unsafe { CStr::from_ptr(dest.name) }.into(),
        title: word(&title),
        options,
        sheet,
        area,
    }))
}

impl Job {
    /// The printer makes gray of the colors itself.
    pub fn print(&self, sides: &[Side], _gray: bool) -> Result<(), String> {
        let pdf = sheets(sides, self.sheet, self.area)?;
        let name = format!("freeink-print-{}.pdf", uuid::Uuid::new_v4());
        let file = std::env::temp_dir().join(name);
        std::fs::write(&file, pdf).map_err(|e| e.to_string())?;
        let done = self.send(&file);
        let _ = std::fs::remove_file(file); // CUPS has its own copy
        done
    }

    fn send(&self, file: &std::path::Path) -> Result<(), String> {
        let file = CString::new(file.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
        let options = self.options.iter().map(|(name, value)| cups_option_t {
            name: name.as_ptr().cast_mut(),
            value: value.as_ptr().cast_mut(),
        });
        let mut options: Vec<_> = options.collect();
        // SAFETY: all texts live longer than the call, which only reads them.
        let number = unsafe {
            cupsPrintFile2(
                null_mut(),
                self.queue.as_ptr(),
                file.as_ptr(),
                self.title.as_ptr(),
                options.len() as c_int,
                options.as_mut_ptr(),
            )
        };
        if number == 0 {
            return Err(last_error());
        }
        Ok(())
    }
}

/// A PDF with one page for each side of the paper, which is upright.
fn sheets(sides: &[Side], sheet: [f32; 2], area: [f32; 4]) -> Result<Vec<u8>, String> {
    let pages: Vec<_> = sides.iter().filter_map(|side| side.page.clone()).collect();
    let mut resources = RenderResources::new();
    let text = resources.text.get_mut();
    let pdf = freeink_io::create_vector_pdf(&pages, text, Default::default());
    let pdf = CFData::from_bytes(&pdf.map_err(|e| e.to_string())?);
    let provider = CGDataProvider::with_cf_data(Some(&pdf));
    let source = CGPDFDocument::with_provider(provider.as_deref()).ok_or(FAILED)?;

    let point = |n: f32| f64::from(n / POINT);
    let zero = CGPoint { x: 0., y: 0. };
    let paper = CGRect {
        origin: zero,
        size: CGSize {
            width: point(sheet[0]),
            height: point(sheet[1]),
        },
    };
    let out = CFMutableData::new(None, 0).ok_or(FAILED)?;
    let consumer = CGDataConsumer::with_cf_data(Some(&out));
    // SAFETY: the box is there during the call.
    let context: Option<CFRetained<CGContext>> =
        unsafe { CGPDFContextCreate(consumer.as_deref(), &paper, None) };
    let context = Some(&*context.ok_or(FAILED)?);
    let mut number = 0;
    for side in sides {
        // SAFETY: as above.
        unsafe { CGPDFContextBeginPage(context, None) };
        if let Some(page) = &side.page {
            number += 1;
            let original = CGPDFDocument::page(Some(&source), number);
            let original = original.ok_or(FAILED)?;
            // An original of a PDF note may be turned, and its box may begin anywhere.
            let shown = CGPDFPage::box_rect(Some(&original), CGPDFBox::CropBox);
            let size = match CGPDFPage::rotation_angle(Some(&original)) % 180 {
                0 => shown.size,
                _ => CGSize {
                    width: shown.size.height,
                    height: shown.size.width,
                },
            };
            let upright = CGPDFPage::drawing_transform(
                Some(&original),
                CGPDFBox::CropBox,
                CGRect { origin: zero, size },
                0,
                true,
            );
            let [left, top, w, h] = area;
            let (scale, turn) = fit(page, w, h);
            let scale = point(PAGE_W as f32 * scale) / size.width;
            // Counted from the bottom, and against the clock.
            let center = (point(left + w / 2.), point(sheet[1] - top - h / 2.));
            let quarters = if turn { -1. } else { 0. } + if side.upside_down { 2. } else { 0. };
            CGContext::translate_ctm(context, center.0, center.1);
            CGContext::rotate_ctm(context, quarters * std::f64::consts::FRAC_PI_2);
            CGContext::scale_ctm(context, scale, scale);
            CGContext::translate_ctm(context, -size.width / 2., -size.height / 2.);
            CGContext::concat_ctm(context, upright);
            CGContext::clip_to_rect(context, shown);
            CGContext::draw_pdf_page(context, Some(&original));
        }
        CGPDFContextEndPage(context);
    }
    CGPDFContextClose(context);
    Ok(out.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::{picture, tests::slide};
    use freeink_core::{Note, Page, PageTemplate, PdfPage};
    use freeink_render::{render_page, ExportBackground};
    use std::sync::Arc;

    /// How dark each of 20 x 28 parts of a picture is.
    fn darkness(at: impl Fn(usize, usize) -> [u8; 3], [w, h]: [usize; 2]) -> Vec<f64> {
        let part = |i: usize| {
            let (x, y) = (i % 20 * w / 20, i / 20 * h / 28);
            let dots = (0..w / 20 * (h / 28)).map(|d| at(x + d % (w / 20), y + d / (w / 20)));
            let dark: f64 = dots.map(|dot| 255. - f64::from(dot[1])).sum();
            dark / (255 * (w / 20) * (h / 28)) as f64
        };
        (0..20 * 28).map(part).collect()
    }

    #[test]
    fn the_sheets_for_cups_look_like_those_of_the_other_printers() {
        let note = Note::welcome("n".into(), 0);
        let mut resources = RenderResources::new();
        // The original is upside down, and its box does not begin in the corner.
        let text = resources.text.get_mut();
        let original = freeink_io::create_vector_pdf(&note.pages, text, Default::default());
        let mut original = lopdf::Document::load_mem(&original.unwrap()).unwrap();
        let first = original.page_iter().next().unwrap();
        let first = original.get_dictionary_mut(first).unwrap();
        let corners = [0, 450, 612, 792].map(lopdf::Object::from);
        first.set("MediaBox", corners.to_vec());
        first.set("Rotate", 180);
        let mut file = Vec::new();
        original.save_to(&mut file).unwrap();
        let mut wide = slide();
        let pdf = wide.pdf.as_mut().unwrap();
        (pdf.height, pdf.data) = (456., Some(Arc::new(file)));
        wide.items = note.pages[0].items[..3].to_vec();
        let mut dark = Page::new(PageTemplate::Dark);
        dark.items.clone_from(&note.pages[0].items);
        let side = |page: &Page, upside_down| Side {
            page: Some(page.clone()),
            upside_down,
        };
        let empty = Side {
            page: None,
            upside_down: false,
        };
        let sides = [
            side(&note.pages[0], false),
            empty,
            side(&dark, true),
            side(&wide, false),
        ];
        // Uneven edges, to see that none is mixed up.
        let (sheet, area) = ([21000., 29700.], [500., 1500., 19500., 27000.]);
        let pdf = Arc::new(sheets(&sides, sheet, area).unwrap());
        if let Some(folder) = std::env::var_os("FREEINK_KEEP_PRINT") {
            std::fs::write(std::path::Path::new(&folder).join("sheets.pdf"), &*pdf).unwrap();
        }
        for (i, side) in sides.iter().enumerate() {
            let mut printed = Page::new(PageTemplate::Blank);
            printed.pdf = Some(PdfPage {
                file: String::new(),
                page: i as u32,
                height: PAGE_W * 29.7 / 21.,
                parts: Vec::new(),
                data: Some(pdf.clone()),
            });
            let paper = ExportBackground::Paper;
            let printed = render_page(&printed, 1., paper, &mut resources).unwrap();
            let size = [printed.width() as usize, printed.height() as usize];
            let dot = |x: usize, y: usize| {
                let dot = printed.pixel(x as u32, y as u32).unwrap();
                [dot.red(), dot.green(), dot.blue()]
            };
            let printed = darkness(dot, size);
            let Some(page) = &side.page else {
                assert!(printed.iter().all(|part| *part == 0.));
                continue;
            };

            // The same page as a picture, in the middle of the area.
            let dots = PAGE_W as f32 / sheet[0];
            let [left, top, w, h] = area.map(|side| side * dots);
            let (scale, turn) = fit(page, w, h);
            let ([pw, ph], mut picture) =
                picture(page, scale, turn, false, &mut resources).unwrap();
            if side.upside_down {
                picture.as_chunks_mut::<4>().0.reverse();
            }
            let left = (left + (w - pw as f32) / 2.).round() as usize;
            let top = (top + (h - ph as f32) / 2.).round() as usize;
            let dot = |x: usize, y: usize| {
                let (x, y) = (x.wrapping_sub(left), y.wrapping_sub(top));
                if x >= pw || y >= ph {
                    return [255; 3];
                }
                let at = (y * pw + x) * 4;
                [picture[at], picture[at + 1], picture[at + 2]]
            };
            let wanted = darkness(dot, size);
            let other = printed.iter().zip(&wanted).map(|(a, b)| (a - b).abs());
            let most = other.fold(0., f64::max);
            assert!(most < 0.06, "side {i}: {most}");
        }
    }

    #[test]
    fn papers_have_names_and_turn_both_ways() {
        let (sheet, area) = ([21000., 29700.], [500., 1500., 19500., 27000.]);
        let (wide, wide_area) = turned(sheet, area, false);
        assert_eq!(
            (wide, wide_area),
            ([29700., 21000.], [1500., 1000., 27000., 19500.])
        );
        assert_eq!(turned(wide, wide_area, true), (sheet, area));

        let name = |media: &str, width, length| {
            // SAFETY: these are plain numbers.
            let mut size: cups_size_t = unsafe { std::mem::zeroed() };
            for (to, from) in size.media.iter_mut().zip(media.bytes()) {
                *to = from as c_char;
            }
            (size.width, size.length) = (width, length);
            paper_name(&size)
        };
        assert_eq!(name("iso_a4_210x297mm", 20990, 29704), "A4 (210 × 297 mm)");
        assert_eq!(
            name("jis_b5_182x257mm", 18200, 25700),
            "JIS B5 (182 × 257 mm)"
        );
        assert_eq!(
            name("custom_8.5x13in_8.5x13in", 21590, 33020),
            "216 × 330 mm"
        );
    }

    /// Asks the printers of this Mac, without printing.
    #[test]
    fn printers_tell_what_they_can_do() {
        let Ok((names, printer)) = look(None, None, false) else {
            return println!("this Mac has no printer");
        };
        println!("{names:#?} {printer:#?}");
        assert!(names.contains(&printer.name) && !printer.papers.is_empty());
        assert!(printer.sheet[1] > printer.sheet[0] && printer.area[2] < printer.sheet[0]);
        let changed = Printer {
            copies: 3,
            sides: Sides::Long,
            ..printer
        };
        let (_, again) = look(None, Some(changed.clone()), true).unwrap();
        assert_eq!((again.copies, again.sides), (3, Sides::Long));
        assert!(again.paper == changed.paper && again.sheet[0] > again.sheet[1]);
        assert!(!names
            .iter()
            .any(|name| names.iter().filter(|n| *n == name).count() > 1));
    }
}
