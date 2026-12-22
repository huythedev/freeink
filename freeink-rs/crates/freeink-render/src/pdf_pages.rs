//! Pages of imported PDFs, drawn on a background thread so scrolling stays smooth.

use freeink_core::PdfPage;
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

fn open(data: &Arc<Vec<u8>>) -> Result<Pdf, String> {
    // A damaged file may trip an assertion in the parser. That must not end the app.
    match catch_unwind(AssertUnwindSafe(|| Pdf::new(data.clone()))) {
        Ok(Ok(pdf)) => Ok(pdf),
        Ok(Err(LoadPdfError::Decryption(_))) => Err("This PDF is protected with a password".into()),
        _ => Err("This PDF is damaged or not supported".into()),
    }
}

pub fn pdf_page_infos(data: &Arc<Vec<u8>>) -> Result<Vec<PdfPageInfo>, String> {
    let pdf = open(data)?;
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
    catch_unwind(AssertUnwindSafe(|| pdf.pages().iter().map(info).collect()))
        .map_err(|_| "This PDF is damaged or not supported".into())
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
        let bytes = picture.data().iter().flat_map(|p| [p.r, p.g, p.b, p.a]);
        Pixmap::from_vec(bytes.collect(), size)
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
    let mut waiting = Vec::new();
    loop {
        waiting.extend(jobs.try_iter());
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

/// Pictures of the pages on screen and near it.
const MAX_PICTURES: usize = 8;

#[derive(Default)]
pub struct PdfPictures {
    /// Called when a picture is ready. Without it, pages are drawn at once.
    pub wake: Option<Wake>,
    worker: Option<(Sender<Job>, Receiver<Picture>)>,
    asked: Vec<Job>,
    /// Newest last. A page that cannot be drawn is kept as `None`, not tried again.
    ready: Vec<Picture>,
}

impl PdfPictures {
    pub fn clear(&mut self) {
        self.ready.clear();
    }

    /// Take finished pictures. Returns whether there were any.
    pub fn receive(&mut self) -> bool {
        let Some((_, done)) = &self.worker else {
            return false;
        };
        let new: Vec<_> = done.try_iter().collect();
        for (job, _) in &new {
            let same = |j: &Job| j.page == job.page && Arc::ptr_eq(&j.data, &job.data);
            self.asked
                .retain(|j| !(same(j) && (j.w, j.h) == (job.w, job.h)));
            self.ready.retain(|(j, _)| !same(j));
        }
        let any = !new.is_empty();
        self.ready.extend(new);
        let extra = self.ready.len().saturating_sub(MAX_PICTURES);
        self.ready.drain(..extra);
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
                    let picture = open(data).ok().and_then(|p| draw(&p, pdf.page, w, h));
                    self.ready.retain(|(j, _)| !j.same_page(pdf));
                    self.ready.push((job, picture));
                    let extra = self.ready.len().saturating_sub(MAX_PICTURES);
                    self.ready.drain(..extra);
                    return (self.ready.last().and_then(|(_, p)| p.as_ref()), true);
                }
                Some(wake) => {
                    if !self.asked.iter().any(|j| j.same_page(pdf) && exact(j)) {
                        let (jobs, _) = self.worker.get_or_insert_with(|| {
                            let (jobs, todo) = channel();
                            let (send, done) = channel();
                            std::thread::spawn(move || work(todo, send, wake));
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
