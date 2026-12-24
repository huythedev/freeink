//! Printing with the dialog of the system.

use crate::state::FreeInkApp;
use freeink_core::{tr_message, Page};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::Receiver;
use std::sync::Arc;

/// How a print job ended. Only Windows prints in the background.
#[cfg_attr(not(windows), allow(dead_code))]
pub enum Printed {
    Sent,
    Canceled,
    /// The window with the preview did not open, but the older one may.
    NoWindow,
}

/// A print job in the background.
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Printing {
    pub answers: Receiver<Result<Printed, String>>,
    /// Pages are on their way to the printer, so the program must not end.
    pub busy: Arc<AtomicBool>,
}

impl FreeInkApp {
    /// Print the note as it looks on the screen.
    pub fn print(&mut self, ctx: &egui::Context) {
        if self.printing.is_some() || self.refuse_for_word() {
            return;
        }
        self.commit_text_edit();
        let title = self.current_note().title.clone();
        let pages = self.current_note().pages.clone();
        match self.start_print(ctx, &title, pages) {
            Ok(printing) => self.printing = printing,
            Err(e) => self.show_toast(self.print_error(&e), None, None),
        }
        if self.printing.as_ref().is_some_and(|p| p.busy.load(Relaxed)) {
            self.show_toast(self.t("Printing…"), None, None);
        }
    }

    /// Tell how the print job in the background ended.
    pub fn poll_printing(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        // The print window would hide the message.
        if !ctx.input(|i| i.focused) {
            return;
        }
        let result = match self.printing.as_ref().map(|p| p.answers.try_recv()) {
            None | Some(Err(TryRecvError::Empty)) => return,
            Some(Ok(result)) => result,
            Some(Err(TryRecvError::Disconnected)) => Err("The print job stopped".into()),
        };
        self.printing = None;
        let text = match result {
            Ok(Printed::Sent) => self.t("Sent to the printer"),
            Ok(Printed::Canceled) => return,
            Ok(Printed::NoWindow) => return self.print(ctx),
            Err(e) => self.print_error(&e),
        };
        self.show_toast(text, None, None);
    }

    /// Pages that are still on their way to the printer would be lost.
    pub fn finish_printing(&mut self) {
        if let Some(printing) = self.printing.take_if(|p| p.busy.load(Relaxed)) {
            let limit = std::time::Duration::from_secs(120);
            let _ = printing.answers.recv_timeout(limit);
        }
    }

    fn print_error(&self, error: &str) -> String {
        let error = tr_message(self.lang, error);
        self.tf("Could not print: {error}", "error", error)
    }

    #[cfg(windows)]
    fn start_print(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        pages: Vec<Page>,
    ) -> Result<Option<Printing>, String> {
        let current = self.current_page_idx;
        let printing = crate::print_preview::open(ctx, title, &pages, current);
        if printing.is_some() {
            return Ok(printing);
        }
        let Some((printer, range)) = windows_print::choose(pages.len(), current)? else {
            return Ok(None);
        };
        // Here, because the printer may ask where to save a file.
        if !printer.start(title, None)? {
            return Ok(None);
        }
        // Drawing many pages takes a while.
        let (done, answers) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = done.send(printer.print(&pages[range]).map(|()| Printed::Sent));
            ctx.request_repaint();
        });
        let busy = Arc::new(AtomicBool::new(true));
        Ok(Some(Printing { answers, busy }))
    }

    /// The system prints PDFs, so ink and text stay sharp at any size.
    #[cfg(not(windows))]
    fn start_print(
        &mut self,
        _ctx: &egui::Context,
        title: &str,
        pages: Vec<Page>,
    ) -> Result<Option<Printing>, String> {
        let text = self.resources.text.get_mut();
        let pdf = freeink_io::create_vector_pdf(&pages, text, Default::default());
        print_pdf(&pdf.map_err(|e| e.to_string())?, title)?;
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

#[cfg(windows)]
pub mod windows_print {
    use freeink_core::{Page, PAGE_W};
    use freeink_render::{render_page, ExportBackground, RenderResources};
    use std::ops::RangeInclusive;
    use windows::core::{Error, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{GlobalFree, ERROR_CANCELLED};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::Storage::Xps::*;
    use windows::Win32::UI::Controls::Dialogs::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

    /// A printer to draw on. Any thread may use it, one at a time.
    pub struct Printer(pub HDC);
    unsafe impl Send for Printer {}

    impl Drop for Printer {
        fn drop(&mut self) {
            let _ = unsafe { DeleteDC(self.0) };
        }
    }

    /// Ask for the printer and the pages. `None` when the user cancels.
    pub fn choose(
        pages: usize,
        current: usize,
    ) -> Result<Option<(Printer, RangeInclusive<usize>)>, String> {
        let number = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        let mut dialog = PRINTDLGW {
            lStructSize: size_of::<PRINTDLGW>() as u32,
            hwndOwner: unsafe { GetActiveWindow() },
            Flags: PD_RETURNDC | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE,
            nFromPage: number(current + 1),
            nToPage: number(current + 1),
            nMinPage: 1,
            nMaxPage: number(pages),
            nCopies: 1,
            ..Default::default()
        };
        unsafe {
            let chosen = PrintDlgW(&mut dialog).as_bool();
            for memory in [dialog.hDevMode, dialog.hDevNames] {
                let _ = GlobalFree(memory);
            }
            if !chosen {
                return match CommDlgExtendedError() {
                    COMMON_DLG_ERRORS(0) => Ok(None),
                    PDERR_NODEFAULTPRN => Err("No printer is set up".into()),
                    e => Err(format!("{e:?}")),
                };
            }
        }
        let range = if dialog.Flags.contains(PD_PAGENUMS) {
            let index = |n: u16| usize::from(n).clamp(1, pages) - 1;
            let (a, b) = (index(dialog.nFromPage), index(dialog.nToPage));
            a.min(b)..=a.max(b)
        } else {
            0..=pages - 1
        };
        Ok(Some((Printer(dialog.hDC), range)))
    }

    impl Printer {
        /// Returns false when the user cancels, such as when asked for a file name.
        pub fn start(&self, title: &str, file: Option<&str>) -> Result<bool, String> {
            let title = HSTRING::from(title);
            let file = file.map(HSTRING::from);
            let document = DOCINFOW {
                cbSize: size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(title.as_ptr()),
                lpszOutput: file.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr())),
                ..Default::default()
            };
            if unsafe { StartDocW(self.0, &document) } > 0 {
                return Ok(true);
            }
            let error = Error::from_win32();
            if error.code() == ERROR_CANCELLED.to_hresult() {
                return Ok(false);
            }
            Err(error.message())
        }

        pub fn print(&self, pages: &[Page]) -> Result<(), String> {
            let mut resources = RenderResources::new();
            for page in pages {
                if let Err(e) = self.print_page(page, &mut resources) {
                    unsafe { AbortDoc(self.0) };
                    return Err(e);
                }
            }
            ok(unsafe { EndDoc(self.0) })
        }

        fn print_page(&self, page: &Page, resources: &mut RenderResources) -> Result<(), String> {
            let size = |cap| f64::from(unsafe { GetDeviceCaps(self.0, cap) });
            let (paper_w, paper_h) = (size(HORZRES), size(VERTRES));
            let (scale, turn) = fit(page, paper_w, paper_h);
            // Up to 384 dots per inch: at 600, a page would take 130 MB.
            let (out_w, out_h, dots) = picture(page, scale as f32, turn, resources)?;
            // Windows pictures start at the bottom.
            let rows: Vec<_> = dots.chunks_exact(out_w * 4).rev().collect();
            let bgr = rows.concat();
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: out_w as i32,
                    biHeight: out_h as i32,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let (page_w, page_h) = (out_w as f64, out_h as f64);
            let fit = (paper_w / page_w).min(paper_h / page_h);
            let (print_w, print_h) = (page_w * fit, page_h * fit);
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
                    out_w as i32,
                    out_h as i32,
                    Some(bgr.as_ptr().cast()),
                    &info,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                ))?;
                ok(EndPage(self.0))
            }
        }
    }

    /// How large a page goes on a paper, and whether it is turned: a slide lies sideways on an
    /// upright paper.
    pub fn fit(page: &Page, paper_w: f64, paper_h: f64) -> (f64, bool) {
        let turn = (PAGE_W > page.height()) != (paper_w > paper_h);
        let (w, h) = if turn {
            (page.height(), PAGE_W)
        } else {
            (PAGE_W, page.height())
        };
        ((paper_w / w).min(paper_h / h), turn)
    }

    /// Width, height, and the blue, green, red and alpha of every dot, from the top.
    pub fn picture(
        page: &Page,
        scale: f32,
        turn: bool,
        resources: &mut RenderResources,
    ) -> Result<(usize, usize, Vec<u8>), String> {
        let picture = render_page(page, scale, ExportBackground::Paper, resources)?;
        let (w, h) = (picture.width() as usize, picture.height() as usize);
        let pixels = picture.pixels();
        let (out_w, out_h) = if turn { (h, w) } else { (w, h) };
        let mut dots = Vec::with_capacity(w * h * 4);
        for y in 0..out_h {
            for x in 0..out_w {
                let p = pixels[if turn { (h - 1 - x) * w + y } else { y * w + x }];
                dots.extend_from_slice(&[p.blue(), p.green(), p.red(), 255]);
            }
        }
        Ok((out_w, out_h, dots))
    }

    fn ok(result: i32) -> Result<(), String> {
        if result > 0 {
            Ok(())
        } else {
            Err(Error::from_win32().message())
        }
    }
}

#[cfg(all(test, windows))]
pub mod tests {
    use super::windows_print::Printer;
    use freeink_core::{Note, PageTemplate, PdfPage};
    use windows::core::{w, PCWSTR};
    use windows::Win32::Graphics::Gdi::CreateDCW;

    /// Held by each test that prints. Just after Windows started, one of two jobs at the same
    /// time can come out of its PDF printer empty.
    pub static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Windows prints into a PDF, which shows what a printer would get.
    #[test]
    fn pages_reach_the_printer() {
        let _turn = ONE_AT_A_TIME.lock();
        let printer = w!("Microsoft Print to PDF");
        let dc = unsafe { CreateDCW(w!("WINSPOOL"), printer, PCWSTR::null(), None) };
        if dc.is_invalid() {
            println!("this PC has no PDF printer");
            return;
        }
        let mut note = Note::welcome("n".into(), 0);
        note.pages.push(freeink_core::Page::new(PageTemplate::Dark));
        note.pages[1].items = note.pages[0].items.clone();
        // A slide is wider than high.
        note.pages[1].pdf = Some(PdfPage {
            file: String::new(),
            page: 0,
            height: 459.0,
            parts: Vec::new(),
            data: None,
        });
        let file = std::env::temp_dir().join(format!("print-{}.pdf", uuid::Uuid::new_v4()));
        let printer = Printer(dc);
        assert_eq!(printer.start("Test – in thử", file.to_str()), Ok(true));
        assert_eq!(printer.print(&note.pages), Ok(()));
        drop(printer);
        // The spooler writes the file a little later.
        let mut pdf = Err(lopdf::Error::DictKey("none".into()));
        for _ in 0..60 {
            pdf = lopdf::Document::load(&file);
            if pdf.is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        assert_eq!(pdf.unwrap().get_pages().len(), 2);
        if let Some(keep) = std::env::var_os("FREEINK_KEEP_PRINT") {
            std::fs::copy(&file, keep).unwrap();
        }
        let _ = std::fs::remove_file(file);
    }
}

#[cfg(test)]
mod job_tests {
    use crate::state::tests::app;

    #[test]
    fn a_print_job_that_crashed_does_not_block_the_next() {
        let mut app = app();
        let poll = |app: &mut crate::state::FreeInkApp, focused| {
            let input = egui::RawInput {
                focused,
                ..Default::default()
            };
            let _ = egui::Context::default().run(input, |ctx| app.poll_printing(ctx));
        };
        let (job, answers) = std::sync::mpsc::channel();
        let busy = Default::default();
        app.printing = Some(crate::print::Printing { answers, busy });
        poll(&mut app, true);
        assert!(
            app.printing.is_some() && app.toast.is_none(),
            "still running"
        );
        drop(job);
        poll(&mut app, false);
        assert!(app.toast.is_none(), "behind the print window");
        poll(&mut app, true);
        assert!(app.printing.is_none() && app.toast.is_some());
    }
}
