//! Pages of imported PDFs, drawn on a background thread so scrolling stays smooth.

use crate::pdf_rows::{PdfRows, SCALE};
use crate::pdf_text::read_lines;
use freeink_core::words::WordLine;
use freeink_core::{PdfPage, PAGE_W};
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::{LoadPdfError, Pdf};
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use tiny_skia::{IntSize, Pixmap};

/// A page of a PDF, as shown: cropped and turned.
#[derive(Debug, Clone, Copy)]
pub struct PdfPageInfo {
    pub width: f64,
    pub height: f64,
    /// From the shown page (points, Y down) to the coordinates of the PDF, as a PDF matrix.
    pub to_pdf: [f64; 6],
    /// Bytes of drawing commands.
    pub content: usize,
}

/// Run code that reads a PDF. A damaged file may trip an assertion or nest very deeply, and the
/// main thread on Windows has a small stack; neither may end the app.
pub fn guarded<T: Send>(read: impl FnOnce() -> T + Send) -> Result<T, String> {
    std::thread::scope(|s| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        let thread = thread.spawn_scoped(s, read).map_err(|e| e.to_string())?;
        thread.join().map_err(|_| UNREADABLE.into())
    })
}

const STACK: usize = 32 * 1024 * 1024;
const UNREADABLE: &str = "This PDF is damaged or not supported";
/// The error for a PDF that does not open without a password.
pub const PROTECTED: &str = "This PDF is protected with a password";

fn open(data: &Arc<Vec<u8>>) -> Result<Pdf, String> {
    match catch_unwind(AssertUnwindSafe(|| Pdf::new(data.clone()))) {
        Ok(Ok(pdf)) => Ok(pdf),
        Ok(Err(LoadPdfError::Decryption(_))) => Err(PROTECTED.into()),
        _ => Err(UNREADABLE.into()),
    }
}

pub fn pdf_page_infos(data: &Arc<Vec<u8>>) -> Result<Vec<PdfPageInfo>, String> {
    let info = |p: &hayro::hayro_syntax::page::Page| {
        let (width, height) = p.render_dimensions();
        let [a, b, c, d, e, f] = p.initial_transform(true).as_coeffs();
        let det = a * d - b * c;
        PdfPageInfo {
            width: width.into(),
            height: height.into(),
            content: p.page_stream().map_or(0, <[u8]>::len),
            to_pdf: [
                d / det,
                -b / det,
                -c / det,
                a / det,
                (c * f - d * e) / det,
                (b * e - a * f) / det,
            ],
        }
    };
    guarded(|| Ok(open(data)?.pages().iter().map(info).collect()))?
}

fn draw(pdf: &Pdf, page: u32, w: u32, h: u32) -> Option<Pixmap> {
    let draw = || {
        let page = pdf.pages().get(page as usize)?;
        let (pw, ph) = page.render_dimensions();
        // The size is rounded down.
        let scale = |pixels: u32, points: f32| (pixels as f32 + 0.01) / points;
        let settings = PixmapSettings {
            x_scale: scale(w, pw),
            y_scale: scale(h, ph),
            bg_color: WHITE,
        };
        let picture = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &settings,
        );
        let size = IntSize::from_wh(picture.width().into(), picture.height().into())?;
        let data = picture.data();
        let mut bytes = Vec::with_capacity(data.len() * 4);
        for p in data {
            bytes.extend_from_slice(&[p.r, p.g, p.b, p.a]);
        }
        Pixmap::from_vec(bytes, size)
    };
    catch_unwind(AssertUnwindSafe(draw)).ok().flatten()
}

#[derive(Clone)]
struct Job {
    data: Arc<Vec<u8>>,
    page: u32,
    w: u32,
    h: u32,
}

impl Job {
    fn same_as(&self, other: &Job) -> bool {
        self.page == other.page && Arc::ptr_eq(&self.data, &other.data)
    }

    fn same_page(&self, pdf: &PdfPage) -> bool {
        let data = pdf.data.as_ref();
        self.page == pdf.page && data.is_some_and(|d| Arc::ptr_eq(d, &self.data))
    }
}

/// `None` when the page cannot be drawn.
type Picture = (Job, Option<Pixmap>);
type Opened = (Arc<Vec<u8>>, Result<Pdf, String>);
type Wake = Arc<dyn Fn() + Send + Sync>;

/// Newest job first: after a fast scroll, the pages now on screen come before the ones passed.
fn work(jobs: Receiver<Job>, done: Sender<Picture>, wake: Wake) {
    let mut opened: Option<Opened> = None;
    let mut waiting: Vec<Job> = Vec::new();
    loop {
        // Every page asked for must come: `PdfPictures` does not ask twice.
        for job in jobs.try_iter() {
            waiting.retain(|j| !j.same_as(&job));
            waiting.push(job);
        }
        let Some(job) = waiting.pop().or_else(|| jobs.recv().ok()) else {
            return;
        };
        let pdf = match opened.take() {
            Some((data, pdf)) if Arc::ptr_eq(&data, &job.data) => pdf,
            _ => open(&job.data),
        };
        let page = pdf.as_ref().ok();
        let picture = page.and_then(|p| draw(p, job.page, job.w, job.h));
        opened = Some((job.data.clone(), pdf));
        if done.send((job, picture)).is_err() {
            return;
        }
        wake();
    }
}

/// Enough for a full screen of small pages, or two pages at the highest zoom.
const MAX_PICTURES: usize = 16;
const MAX_BYTES: usize = 160 * 1024 * 1024;

#[derive(Default)]
pub struct PdfPictures {
    /// Called when a picture is ready. Without it, pages are drawn at once.
    pub wake: Option<Wake>,
    worker: Option<(Sender<Job>, Receiver<Picture>)>,
    asked: Vec<Job>,
    /// Newest last. A page that cannot be drawn is kept as `None`, not tried again.
    ready: Vec<Picture>,
    /// Where the page that was last clicked can be cut.
    rows: Option<(Job, PdfRows)>,
    /// The text of the page that was last marked.
    text: Option<(Job, Vec<WordLine>)>,
}

impl PdfPictures {
    pub fn clear(&mut self) {
        self.asked.clear();
        self.ready.clear();
        self.rows = None;
        self.text = None;
    }

    fn add(&mut self, new: Picture) {
        self.ready.retain(|(j, _)| !j.same_as(&new.0));
        self.ready.push(new);
        let bytes = |(j, _): &Picture| j.w as usize * j.h as usize * 4;
        let mut total: usize = self.ready.iter().map(bytes).sum();
        while self.ready.len() > MAX_PICTURES || (total > MAX_BYTES && self.ready.len() > 2) {
            total -= bytes(&self.ready.remove(0));
        }
    }

    /// Where a page can be cut to make room. `None` if it cannot be drawn.
    pub fn rows(&mut self, pdf: &PdfPage) -> Option<&PdfRows> {
        let data = pdf.data.as_ref()?;
        if !self.rows.as_ref().is_some_and(|(j, _)| j.same_page(pdf)) {
            let [w, h] = [PAGE_W, pdf.height].map(|v| (v * SCALE).round() as u32);
            let picture = guarded(|| draw(&open(data).ok()?, pdf.page, w, h));
            let job = Job {
                data: data.clone(),
                page: pdf.page,
                w,
                h,
            };
            self.rows = Some((job, PdfRows::new(picture.ok()??)));
        }
        self.rows.as_ref().map(|(_, rows)| rows)
    }

    /// The text of a page, where the original has it.
    pub fn text(&mut self, pdf: &PdfPage) -> &[WordLine] {
        let Some(data) = &pdf.data else {
            return &[];
        };
        if !self.text.as_ref().is_some_and(|(j, _)| j.same_page(pdf)) {
            let text = guarded(|| read_lines(&open(data).ok()?, pdf.page));
            let job = Job {
                data: data.clone(),
                page: pdf.page,
                w: 0,
                h: 0,
            };
            self.text = Some((job, text.ok().flatten().unwrap_or_default()));
        }
        self.text.as_ref().map_or(&[], |(_, text)| text)
    }

    /// Take finished pictures. Returns whether there were any.
    pub fn receive(&mut self) -> bool {
        let Some((_, done)) = &self.worker else {
            return false;
        };
        let new: Vec<_> = done.try_iter().collect();
        let mut any = false;
        for (job, picture) in new {
            // Pictures no longer wanted, such as from before a zoom, must not replace newer ones.
            let wanted = |j: &Job| j.same_as(&job) && (j.w, j.h) == (job.w, job.h);
            if let Some(i) = self.asked.iter().position(wanted) {
                self.asked.remove(i);
                self.add((job, picture));
                any = true;
            }
        }
        any
    }

    /// The page at `w` x `h` pixels, or meanwhile its latest picture at another size.
    /// The flag says whether that is the final one.
    pub fn get(&mut self, pdf: &PdfPage, w: u32, h: u32, wait: bool) -> (Option<&Pixmap>, bool) {
        let Some(data) = &pdf.data else {
            return (None, true);
        };
        let found = self.ready.iter().position(|(j, _)| j.same_page(pdf));
        if let Some(i) = found {
            let entry = self.ready.remove(i);
            self.ready.push(entry);
        }
        let exact = |j: &Job| (j.w, j.h) == (w, h);
        let fits = found.is_some() && self.ready.last().is_some_and(|(j, _)| exact(j));
        let job = Job {
            data: data.clone(),
            page: pdf.page,
            w,
            h,
        };
        let mut done = fits;
        if !fits {
            match self.wake.clone().filter(|_| !wait) {
                None => {
                    let picture = guarded(|| draw(&open(data).ok()?, pdf.page, w, h));
                    self.asked.retain(|j| !j.same_as(&job));
                    self.add((job, picture.ok().flatten()));
                    return (self.ready.last().and_then(|(_, p)| p.as_ref()), true);
                }
                Some(wake) => {
                    if !self.asked.iter().any(|j| j.same_page(pdf) && exact(j)) {
                        self.asked.retain(|j| !j.same_as(&job));
                        let (jobs, _) = self.worker.get_or_insert_with(|| {
                            let (jobs, todo) = channel();
                            let (send, done) = channel();
                            // If it cannot start, pages stay white; nothing else breaks.
                            let _ = std::thread::Builder::new()
                                .stack_size(STACK)
                                .spawn(move || work(todo, send, wake));
                            (jobs, done)
                        });
                        let _ = jobs.send(job.clone());
                        self.asked.push(job);
                    }
                    done = false;
                }
            }
        }
        let latest = self.ready.last().filter(|_| found.is_some());
        (latest.and_then(|(_, p)| p.as_ref()), done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_page_comes_but_not_those_from_before_a_zoom() {
        let data = Arc::new(b"not a pdf".to_vec());
        let page = |page| PdfPage {
            file: "f".into(),
            page,
            height: 1000.0,
            parts: Vec::new(),
            data: Some(data.clone()),
        };
        let mut pdfs = PdfPictures {
            // Slow, so that jobs pile up as in a fast scroll.
            wake: Some(Arc::new(|| std::thread::sleep(Duration::from_millis(5)))),
            ..Default::default()
        };
        assert!(!pdfs.get(&page(0), 100, 100, false).1);
        assert!(!pdfs.get(&page(0), 200, 200, false).1);
        // Both jobs come back; only the newer one counts.
        let wait = |pdfs: &mut PdfPictures| {
            for _ in 0..500 {
                pdfs.receive();
                if pdfs.asked.is_empty() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            panic!("{} pages never come", pdfs.asked.len());
        };
        wait(&mut pdfs);
        std::thread::sleep(Duration::from_millis(50));
        pdfs.receive();
        assert_eq!((pdfs.ready.len(), pdfs.ready[0].0.w), (1, 200));
        assert!(pdfs.get(&page(0), 200, 200, false).1);

        for i in 0..3 * MAX_PICTURES as u32 {
            pdfs.get(&page(i), 100, 100, false);
        }
        wait(&mut pdfs);

        // Memory stays bounded, whatever the zoom.
        for i in 0..10 {
            pdfs.get(&page(i), 3264, 4224, true);
        }
        assert!(pdfs.ready.len() <= 3);
        assert!(guarded::<()>(|| panic!("bad file")).is_err());
    }
}
