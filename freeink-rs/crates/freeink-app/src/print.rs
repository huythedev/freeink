//! Printing. The print window is in `ui/print.rs`; `print_windows.rs` and `print_mac.rs` talk to
//! the printers.

use crate::state::{FreeInkApp, PdfScope};
use freeink_core::{parse_page_range, tr_message, Page, PAGE_W};
use freeink_render::{render_page, ExportBackground, RenderResources};
use freeink_word::WordError;
use std::sync::mpsc::{Receiver, TryRecvError};

/// A print job in the background.
pub struct Printing(pub Receiver<Result<(), String>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    One,
    /// The sheets turn like a book.
    Long,
    /// The sheets turn like a calendar on the wall.
    Short,
}

/// A printer: what it can do, and how it is set.
#[derive(Debug, Clone)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub struct Printer {
    pub name: String,
    /// The numbers and names of its papers.
    pub papers: Vec<(i16, String)>,
    pub max_copies: u16,
    pub can_color: bool,
    pub can_duplex: bool,
    pub paper: i16,
    pub copies: u16,
    pub color: bool,
    pub sides: Sides,
    /// The paper lies on its side.
    pub wide: bool,
    /// Width and height of the paper in dots.
    pub sheet: [f32; 2],
    /// Where the printer can print on it: left, top, width, height.
    pub area: [f32; 4],
    /// All settings, in the form of its driver. Empty on the Mac.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub driver: Vec<u64>,
}

/// One side of a sheet.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub struct Side {
    /// None stays empty.
    pub page: Option<Page>,
    pub upside_down: bool,
}

/// The back sides, for a printer that prints one side only. They wait until the user has put the
/// sheets back into it.
pub struct Backs {
    printer: Printer,
    title: String,
    sides: Vec<Side>,
    /// The numbers of the pages on the first and on the last sheet.
    pub ends: [usize; 2],
}

/// The front sides, and the back sides in the same order. The edge that came out of the printer
/// first goes in first again, and that is a short one: so the sheets are turned over their long
/// edge.
/// shortcut: a printer that takes small paper with the long edge first mixes up the two choices,
/// ask how the paper lies if anyone has one.
fn both_sides(pages: Vec<Page>, sides: Sides) -> (Vec<Side>, Vec<Side>) {
    let mut fronts = Vec::new();
    let mut backs = Vec::new();
    let mut pages = pages.into_iter();
    while let Some(front) = pages.next() {
        fronts.push(Side {
            page: Some(front),
            upside_down: false,
        });
        backs.push(Side {
            page: pages.next(),
            upside_down: sides == Sides::Short,
        });
    }
    (fronts, backs)
}

/// The names of all printers, and the one that was asked for.
pub type Found = Result<(Vec<String>, Printer), String>;

/// A Word file as pages, from another thread.
pub type WordPages = Receiver<Result<Vec<Page>, WordError>>;

/// The print window.
pub struct PrintDialog {
    /// What can be printed. Empty while `word` is still at work.
    pub pages: Vec<Page>,
    pub word: Option<WordPages>,
    pub names: Vec<String>,
    pub printer: Option<Printer>,
    pub error: Option<String>,
    /// Printers can be slow to answer, so another thread asks them.
    pub answer: Option<Receiver<Found>>,
    pub scope: PdfScope,
    pub range: String,
    /// Which of the printed pages the preview shows.
    pub shown: usize,
    /// The preview, and what it was drawn for.
    pub preview: Option<(PreviewKey, egui::TextureHandle)>,
}

/// Page, width and height in dots, turned, gray.
pub type PreviewKey = (usize, [usize; 2], bool, bool);

impl FreeInkApp {
    /// Print the note as it looks on the screen.
    pub fn print(&mut self, ctx: &egui::Context) {
        if self.printing.is_some() {
            return;
        }
        self.commit_text_edit();
        let word = match self.word_pages(ctx) {
            Ok(word) => word,
            Err(e) => {
                self.show_toast(self.print_error(&e.to_string()), None, None);
                return;
            }
        };
        self.open_print_dialog(word);
        self.ask_printer(ctx, self.last_printer.clone());
    }

    pub fn open_print_dialog(&mut self, word: Option<WordPages>) {
        self.print_dialog = Some(PrintDialog {
            pages: match word {
                Some(_) => Vec::new(),
                None => self.current_note().pages.clone(),
            },
            word,
            names: Vec::new(),
            printer: None,
            error: None,
            answer: None,
            scope: PdfScope::All,
            range: format!("1-{}", self.current_note().pages.len()),
            shown: self.current_page_idx,
            preview: None,
        });
    }

    /// The indexes of the pages that the print window will print.
    pub fn pages_to_print(&self) -> Result<Vec<usize>, String> {
        let Some(dialog) = &self.print_dialog else {
            return Ok(Vec::new());
        };
        let total = dialog.pages.len();
        match dialog.scope {
            _ if total == 0 => Ok(Vec::new()),
            PdfScope::All => Ok((0..total).collect()),
            PdfScope::Current => Ok(vec![self.current_page_idx.min(total - 1)]),
            PdfScope::Custom => parse_page_range(&dialog.range, total).map_err(|e| e.to_string()),
        }
    }

    /// Look for this printer, or for the usual one. The one in the window keeps its settings.
    pub fn ask_printer(&mut self, ctx: &egui::Context, name: Option<String>) {
        let pages = self.pages_to_print().unwrap_or_default();
        let Some(dialog) = &mut self.print_dialog else {
            return;
        };
        let first = pages.first().map(|page| &dialog.pages[*page]);
        // The other pages are turned to fit.
        let wide = first.is_some_and(|page| PAGE_W > page.height());
        let set = dialog.printer.clone().map(|p| Printer { wide, ..p });
        let (tell, answer) = std::sync::mpsc::channel();
        dialog.answer = Some(answer);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tell.send(system::look(name, set, wide));
            ctx.request_repaint();
        });
    }

    /// The settings that only the driver of the printer knows, in its own window.
    #[cfg(windows)]
    pub fn open_system_window(&mut self) {
        let printer = self.print_dialog.as_mut().and_then(|d| d.printer.as_mut());
        if let Err(e) = printer.map_or(Ok(()), system::settings) {
            self.show_toast(self.print_error(&e), None, None);
        }
    }

    /// Print these pages with the window of the system, which knows everything that a printer can
    /// do, finds new printers and saves PDFs.
    #[cfg(not(windows))]
    pub fn open_system_window(&mut self) {
        let pages = self.chosen_pages();
        self.print_dialog = None;
        let title = self.library_note().title.clone();
        let text = self.resources.text.get_mut();
        let pdf = freeink_io::create_vector_pdf(&pages, text, Default::default());
        let done = pdf.map_err(|e| e.to_string());
        if let Err(e) = done.and_then(|pdf| print_pdf(&pdf, &title)) {
            self.show_toast(self.print_error(&e), None, None);
        }
    }

    fn chosen_pages(&self) -> Vec<Page> {
        let chosen = self.pages_to_print().unwrap_or_default();
        let dialog = self.print_dialog.iter();
        let pages = dialog.flat_map(|d| chosen.iter().map(|page| d.pages[*page].clone()));
        pages.collect()
    }

    /// Print what the print window says.
    pub fn run_print_dialog(&mut self, ctx: &egui::Context) {
        let Ok(pages) = self.pages_to_print() else {
            return;
        };
        let copies = self.chosen_pages();
        if copies.is_empty() {
            return;
        }
        let title = self.library_note().title.clone();
        let Some(printer) = self.print_dialog.as_mut().and_then(|d| d.printer.take()) else {
            return;
        };
        self.print_dialog = None;
        self.last_printer = Some(printer.name.clone());
        if printer.sides == Sides::One || printer.can_duplex || pages.len() < 2 {
            let side = |page| Side {
                page: Some(page),
                upside_down: false,
            };
            self.send(
                ctx,
                &printer,
                &title,
                copies.into_iter().map(side).collect(),
            );
            return;
        }
        let last = (pages.len() - 1) / 2 * 2; // the last front side
        let ends = [pages[0] + 1, pages[last] + 1];
        let (fronts, sides) = both_sides(copies, printer.sides);
        if self.send(ctx, &printer, &title, fronts) {
            self.print_backs = Some(Backs {
                printer,
                title,
                sides,
                ends,
            });
        }
    }

    /// The sheets are in the printer again.
    pub fn run_print_backs(&mut self, ctx: &egui::Context) {
        if let Some(mut backs) = self.print_backs.take() {
            if self.last_sheet_on_top {
                backs.sides.reverse();
            }
            self.send(ctx, &backs.printer, &backs.title, backs.sides);
        }
    }

    /// Whether the back sides wait for the user. The front sides are with the printer.
    pub fn asks_for_backs(&self) -> bool {
        self.print_backs.is_some() && self.printing.is_none()
    }

    /// Print in the background. Returns whether that began.
    fn send(
        &mut self,
        ctx: &egui::Context,
        printer: &Printer,
        title: &str,
        sides: Vec<Side>,
    ) -> bool {
        // Here, because the printer may ask where to save a file.
        let job = match system::start(printer, title) {
            Ok(Some(job)) => job,
            Ok(None) => return false,
            Err(e) => {
                self.show_toast(self.print_error(&e), None, None);
                return false;
            }
        };
        let (done, answers) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        let gray = !printer.color;
        // Drawing many pages takes a while.
        std::thread::spawn(move || {
            let _ = done.send(job.print(&sides, gray));
            ctx.request_repaint();
        });
        self.printing = Some(Printing(answers));
        self.show_toast(self.t("Printing…"), None, None);
        true
    }

    /// Take the pages of the Word file when they are ready.
    pub fn receive_word_print(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.print_dialog else {
            return;
        };
        let pages = match dialog.word.as_ref().map(Receiver::try_recv) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(pages)) => pages.map_err(|e| e.to_string()),
            Some(Err(TryRecvError::Disconnected)) => Err("The print job stopped".into()),
        };
        dialog.word = None;
        match pages {
            Ok(pages) => {
                dialog.pages = pages;
                // The paper may lie on its side now. The first answer may not be there yet.
                let is_first = dialog.printer.is_none();
                let name = self.last_printer.clone().filter(|_| is_first);
                self.ask_printer(ctx, name);
            }
            Err(e) => {
                self.print_dialog = None;
                self.show_toast(self.print_error(&e), None, None);
            }
        }
    }

    /// Hear from the printers, and tell how the print job in the background ended.
    pub fn poll_printing(&mut self) {
        let answer = self.print_dialog.as_mut().and_then(|d| d.answer.as_ref());
        let found = answer.and_then(|answer| match answer.try_recv() {
            Ok(found) => Some(found),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("The print job stopped".into())),
        });
        if let (Some(found), Some(dialog)) = (found, &mut self.print_dialog) {
            dialog.answer = None;
            dialog.error = found.as_ref().err().cloned();
            if let Ok((names, printer)) = found {
                dialog.names = names;
                dialog.printer = Some(printer);
            }
        }
        let result = match self.printing.as_ref().map(|job| job.0.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => Err("The print job stopped".into()),
        };
        self.printing = None;
        let text = match result {
            Ok(()) => self.t("Sent to the printer"),
            Err(e) => {
                self.print_backs = None;
                self.print_error(&e)
            }
        };
        self.show_toast(text, None, None);
    }

    /// Pages that are still on their way to the printer would be lost.
    pub fn finish_printing(&mut self) {
        if let Some(job) = self.printing.take() {
            let _ = job.0.recv_timeout(std::time::Duration::from_secs(120));
        }
    }

    fn print_error(&self, error: &str) -> String {
        let error = tr_message(self.lang, error);
        self.tf("Could not print: {error}", "error", error)
    }
}

/// How large a page goes on a paper, and whether it is turned: a slide lies sideways on an upright
/// paper.
pub fn fit(page: &Page, paper_w: f32, paper_h: f32) -> (f32, bool) {
    let turn = (PAGE_W > page.height()) != (paper_w > paper_h);
    let (w, h) = if turn {
        (page.height() as f32, PAGE_W as f32)
    } else {
        (PAGE_W as f32, page.height() as f32)
    };
    ((paper_w / w).min(paper_h / h), turn)
}

/// Width, height, and the red, green, blue and alpha of every dot, for the preview and the printer.
pub fn picture(
    page: &Page,
    scale: f32,
    turn: bool,
    gray: bool,
    resources: &mut RenderResources,
) -> Result<([usize; 2], Vec<u8>), String> {
    let picture = render_page(page, scale, ExportBackground::Paper, resources)?;
    let (w, h) = (picture.width() as usize, picture.height() as usize);
    let pixels = picture.pixels();
    let (out_w, out_h) = if turn { (h, w) } else { (w, h) };
    let mut dots = Vec::with_capacity(w * h * 4);
    for y in 0..out_h {
        for x in 0..out_w {
            let p = pixels[if turn { (h - 1 - x) * w + y } else { y * w + x }];
            let mut color = [p.red(), p.green(), p.blue()];
            if gray {
                let [r, g, b] = color.map(u32::from);
                color = [((r * 299 + g * 587 + b * 114) / 1000) as u8; 3];
            }
            dots.extend_from_slice(&[color[0], color[1], color[2], 255]);
        }
    }
    Ok(([out_w, out_h], dots))
}

#[cfg(target_os = "macos")]
use crate::print_mac as system;
#[cfg(windows)]
use crate::print_windows as system;

/// Elsewhere the PDF viewer prints.
#[cfg(not(any(windows, target_os = "macos")))]
mod system {
    use super::{Found, Printer, Side};

    pub struct Job;

    impl Job {
        pub fn print(&self, _: &[Side], _: bool) -> Result<(), String> {
            Ok(())
        }
    }

    pub fn look(_: Option<String>, _: Option<Printer>, _: bool) -> Found {
        Err("No printer is set up".into())
    }

    pub fn start(_: &Printer, _: &str) -> Result<Option<Job>, String> {
        Ok(None)
    }
}

#[cfg(target_os = "macos")]
fn print_pdf(pdf: &[u8], title: &str) -> Result<(), String> {
    use objc2::rc::{Allocated, Retained};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::{NSData, NSString};

    #[link(name = "PDFKit", kind = "framework")]
    extern "C" {}
    const SCALE_TO_FIT: isize = 1;

    // SAFETY: the messages and their types are those of the PDFKit and AppKit headers. This is
    // the main thread: only egui's update calls it.
    let operation: Option<Retained<AnyObject>> = unsafe {
        let new: Allocated<AnyObject> = msg_send![class!(PDFDocument), alloc];
        let document: Option<Retained<AnyObject>> =
            msg_send![new, initWithData: &*NSData::with_bytes(pdf)];
        let info: Retained<AnyObject> = msg_send![class!(NSPrintInfo), sharedPrintInfo];
        document.and_then(|document| {
            msg_send![
                &document,
                printOperationForPrintInfo: &*info,
                scalingMode: SCALE_TO_FIT,
                autoRotate: true
            ]
        })
    };
    let operation = operation.ok_or("PDFKit")?;
    unsafe {
        let _: () = msg_send![&operation, setJobTitle: &*NSString::from_str(title)];
        // `false` is also the answer when the user cancels.
        let _: bool = msg_send![&operation, runOperation];
    }
    Ok(())
}

/// Linux has no print dialog of its own: the PDF viewer prints.
#[cfg(not(any(windows, target_os = "macos")))]
fn print_pdf(pdf: &[u8], title: &str) -> Result<(), String> {
    let name = format!("{}.pdf", crate::state::doc_stem(title));
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, pdf).map_err(|e| e.to_string())?;
    opener::open(&path).map_err(|e| e.to_string())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::state::tests::app;
    use freeink_core::{PageTemplate, PdfPage};

    /// No real printer may have this name, or the tests would print.
    pub const TEST_PRINTER: &str = "FreeInk test printer";

    /// A4 with the edges that a printer cannot reach.
    pub fn printer() -> Printer {
        Printer {
            name: TEST_PRINTER.into(),
            papers: vec![(9, "A4".into()), (11, "A5".into())],
            max_copies: 99,
            can_color: true,
            can_duplex: true,
            paper: 9,
            copies: 1,
            color: true,
            sides: Sides::One,
            wide: false,
            sheet: [4960., 7016.],
            area: [100., 100., 4760., 6816.],
            driver: Vec::new(),
        }
    }

    /// A page as wide as a slide.
    pub fn slide() -> Page {
        let mut page = Page::new(PageTemplate::Blank);
        page.pdf = Some(PdfPage {
            file: String::new(),
            page: 0,
            height: 459.0,
            parts: Vec::new(),
            data: None,
        });
        page
    }

    #[test]
    fn a_print_job_that_crashed_does_not_block_the_next() {
        let mut app = app();
        let (job, answers) = std::sync::mpsc::channel();
        app.printing = Some(Printing(answers));
        app.poll_printing();
        assert!(app.printing.is_some() && app.toast.is_none(), "running");
        drop(job);
        app.poll_printing();
        assert!(app.printing.is_none() && app.toast.is_some());
    }

    #[test]
    fn the_print_window_takes_what_the_printer_answers() {
        let mut app = app();
        app.open_print_dialog(None);
        let answer = |app: &mut FreeInkApp, found: Found| {
            let (tell, answer) = std::sync::mpsc::channel();
            tell.send(found).unwrap();
            app.print_dialog.as_mut().unwrap().answer = Some(answer);
            app.poll_printing();
        };
        answer(&mut app, Err("No printer is set up".into()));
        assert!(app.print_dialog.as_ref().unwrap().error.is_some());
        answer(&mut app, Ok((vec![TEST_PRINTER.into()], printer())));
        let dialog = app.print_dialog.as_mut().unwrap();
        assert!(dialog.error.is_none() && dialog.printer.is_some() && dialog.answer.is_none());

        assert_eq!(
            app.pages_to_print().unwrap().len(),
            app.current_note().pages.len()
        );
        let dialog = app.print_dialog.as_mut().unwrap();
        (dialog.scope, dialog.range) = (PdfScope::Custom, "7-9".into());
        assert!(app.pages_to_print().is_err());
    }

    #[test]
    fn a_printer_for_one_side_gets_the_fronts_and_then_the_backs() {
        let pages: Vec<Page> = (0..5).map(|_| slide()).collect();
        for (sides, turned) in [(Sides::Long, false), (Sides::Short, true)] {
            let mut pages = pages.clone();
            for (i, page) in pages.iter_mut().enumerate() {
                page.pdf.as_mut().unwrap().page = i as u32;
            }
            let (fronts, backs) = both_sides(pages, sides);
            let number = |side: &Side| side.page.as_ref().map(|p| p.pdf.as_ref().unwrap().page);
            let numbers = |sides: &[Side]| sides.iter().map(number).collect::<Vec<_>>();
            assert_eq!(numbers(&fronts), [Some(0), Some(2), Some(4)]);
            // The last sheet goes through as well, or the others would get the wrong page.
            assert_eq!(numbers(&backs), [Some(1), Some(3), None]);
            assert!(fronts.iter().all(|side| !side.upside_down));
            assert!(backs.iter().all(|side| side.upside_down == turned));
        }

        // The backs wait for the printer to get the fronts, and are gone when that fails.
        let mut app = app();
        for (result, asks) in [(Ok(()), true), (Err("no".into()), false)] {
            let (done, answers) = std::sync::mpsc::channel();
            app.printing = Some(Printing(answers));
            app.print_backs = Some(Backs {
                printer: printer(),
                title: String::new(),
                sides: Vec::new(),
                ends: [1, 5],
            });
            assert!(!app.asks_for_backs());
            done.send(result).unwrap();
            app.poll_printing();
            assert_eq!(app.asks_for_backs(), asks);
        }
    }

    #[test]
    fn a_slide_is_turned_on_an_upright_paper_and_gray_has_no_color() {
        let mut resources = RenderResources::new();
        let note = freeink_core::Note::welcome("n".into(), 0);
        assert!(!fit(&note.pages[0], 4760., 6816.).1);
        let (scale, turn) = fit(&slide(), 4760., 6816.);
        assert!(turn && (scale - 6816. / PAGE_W as f32).abs() < 0.01);
        let (size, dots) = picture(&slide(), 1., true, false, &mut resources).unwrap();
        assert!(size[1] > size[0] && dots.len() == size[0] * size[1] * 4);

        let colors = |gray, resources: &mut RenderResources| {
            let (_, dots) = picture(&note.pages[0], 1., false, gray, resources).unwrap();
            let colored = |dot: &&[u8; 4]| dot[0] != dot[1] || dot[1] != dot[2];
            dots.as_chunks::<4>().0.iter().filter(colored).count()
        };
        assert!(colors(false, &mut resources) > 100);
        assert_eq!(colors(true, &mut resources), 0);
    }
}
