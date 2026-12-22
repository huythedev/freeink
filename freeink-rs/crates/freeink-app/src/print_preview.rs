//! The print window of Windows with a preview. Windows asks for its pages one by one; the window
//! that older programs open (`print.rs`) can only say that there is no preview.

use crate::print::{windows_print, Printed, Printing};
use freeink_core::{Page, PAGE_W};
use freeink_render::RenderResources;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{mpsc::Sender, Arc, Mutex, OnceLock};
use windows::core::{
    factory, implement, Error, IInspectable, IUnknownImpl, Interface, Result, HSTRING,
};
use windows::Foundation::{AsyncOperationCompletedHandler, IAsyncOperation, TypedEventHandler};
use windows::Graphics::Printing::*;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_UNEXPECTED};
use windows::Win32::Graphics::Direct2D::{Common::*, *};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::{Common::*, IDXGIDevice, IDXGISurface};
use windows::Win32::Graphics::Imaging::{CLSID_WICImagingFactory, IWICImagingFactory};
use windows::Win32::Graphics::Printing::{FinalPageCount, IPrintPreviewDxgiPackageTarget};
use windows::Win32::Storage::Xps::Printing::IPrintDocumentPackageTarget;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
use windows::Win32::System::WinRT::Printing::*;
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows::Win32::UI::Shell::IsUserAnAdmin;

/// What Windows asks for when the program shall choose the page of the preview.
const JOB_PAGE_APPLICATION_DEFINED: u32 = u32::MAX;

/// Set once this PC could not open the window.
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);
/// The job of the newest window. It stays, because Windows asks more than once.
static NEWEST: Mutex<Option<Arc<Job>>> = Mutex::new(None);
static MANAGER: OnceLock<PrintManager> = OnceLock::new();

struct Job {
    title: HSTRING,
    pages: Vec<Page>,
    current: usize,
    answer: Sender<std::result::Result<Printed, String>>,
    busy: Arc<AtomicBool>,
    /// The window is on the screen and asked what to print.
    opened: AtomicBool,
    /// The window asked for the pages.
    asked: AtomicBool,
    ctx: egui::Context,
}

impl Job {
    fn tell(&self, answer: std::result::Result<Printed, String>) {
        let _ = self.answer.send(answer);
        self.ctx.request_repaint();
    }

    fn no_window(&self) {
        UNAVAILABLE.store(true, Relaxed);
        self.tell(Ok(Printed::NoWindow));
    }
}

/// Open the window. `None` where only the older one works.
pub fn open(ctx: &egui::Context, title: &str, pages: &[Page], current: usize) -> Option<Printing> {
    // The window belongs to another program, which turns away one that runs as administrator.
    if UNAVAILABLE.load(Relaxed) || unsafe { IsUserAnAdmin() }.as_bool() {
        return None;
    }
    let (answer, answers) = std::sync::mpsc::channel();
    let busy = Arc::new(AtomicBool::new(false));
    let job = Arc::new(Job {
        title: title.into(),
        pages: pages.to_vec(),
        current,
        answer,
        busy: busy.clone(),
        opened: AtomicBool::new(false),
        asked: AtomicBool::new(false),
        ctx: ctx.clone(),
    });
    show(job).ok()?;
    Some(Printing { answers, busy })
}

fn show(job: Arc<Job>) -> Result<()> {
    let interop = factory::<PrintManager, IPrintManagerInterop>()?;
    let window = unsafe { GetActiveWindow() };
    if MANAGER.get().is_none() {
        let manager: PrintManager = unsafe { interop.GetForWindow(window)? };
        manager.PrintTaskRequested(&TypedEventHandler::new(
            |_: &Option<PrintManager>, args: &Option<PrintTaskRequestedEventArgs>| {
                let job = NEWEST.lock().unwrap().clone();
                if let (Some(job), Some(args)) = (job, args) {
                    job.opened.store(true, Relaxed);
                    if let Err(e) = offer(&job, args) {
                        job.tell(Err(e.message()));
                    }
                }
                Ok(())
            },
        ))?;
        let _ = MANAGER.set(manager);
    }
    *NEWEST.lock().unwrap() = Some(job.clone());
    let shown: IAsyncOperation<bool> = unsafe { interop.ShowPrintUIForWindowAsync(window)? };
    let _ = shown.SetCompleted(&AsyncOperationCompletedHandler::new(move |shown, _| {
        if !shown.is_some_and(|s| s.GetResults().unwrap_or(false)) {
            if job.opened.load(Relaxed) {
                // Windows stopped waiting for an answer, but leaves the window open. The older
                // one would come on top of it.
                job.tell(Err(
                    "The print window is not ready. Close it and print again".into(),
                ));
            } else {
                job.no_window();
            }
        }
        Ok(())
    }));
    Ok(())
}

/// Hand the job to the window that just opened.
fn offer(job: &Arc<Job>, args: &PrintTaskRequestedEventArgs) -> Result<()> {
    let source = job.clone();
    let slot = Arc::new(Mutex::new(None::<PrintTask>));
    let made = slot.clone();
    let task = args.Request()?.CreatePrintTask(
        &job.title,
        &PrintTaskSourceRequestedHandler::new(move |args| {
            source.asked.store(true, Relaxed);
            // Not earlier: Windows waits only half a second for the task, and these are many calls.
            if let Some(task) = made.lock().unwrap().take() {
                // An old Windows lacks some of these, but prints all the same.
                let _ = choices(&task.Options()?, &source.pages[0]);
            }
            let source: IPrintDocumentSource = Document::new(source.clone())?.into();
            args.map_or(Ok(()), |args| args.SetSource(&source))
        }),
    )?;
    *slot.lock().unwrap() = Some(task.clone());
    let answer = job.clone();
    task.Completed(&TypedEventHandler::new(
        move |_: &Option<PrintTask>, args: &Option<PrintTaskCompletedEventArgs>| {
            let end = args.as_ref().map(|args| args.Completion());
            answer.tell(match end {
                Some(Ok(PrintTaskCompletion::Submitted)) => Ok(Printed::Sent),
                Some(Ok(PrintTaskCompletion::Failed)) if !answer.asked.load(Relaxed) => {
                    // It closed at once.
                    answer.no_window();
                    return Ok(());
                }
                Some(Ok(PrintTaskCompletion::Failed)) => Err("The print job stopped".into()),
                _ => Ok(Printed::Canceled),
            });
            Ok(())
        },
    ))?;
    Ok(())
}

/// The window has no button for the settings of the printer, so it lists all that there are. It
/// leaves out what the printer cannot do.
fn choices(options: &PrintTaskOptions, first: &Page) -> Result<()> {
    // Other pages than the first are turned to fit.
    options.SetOrientation(if PAGE_W > first.height() {
        PrintOrientation::Landscape
    } else {
        PrintOrientation::Portrait
    })?;
    let ranges = options.PageRangeOptions()?;
    ranges.SetAllowAllPages(true)?;
    ranges.SetAllowCurrentPage(true)?;
    ranges.SetAllowCustomSetOfPages(true)?;
    use StandardPrintTaskOptions as Standard;
    let shown = options.DisplayedOptions()?;
    shown.Clear()?;
    for choice in [
        Standard::Copies()?,
        Standard::CustomPageRanges()?,
        Standard::Orientation()?,
        Standard::ColorMode()?,
        Standard::Duplex()?,
        Standard::MediaSize()?,
        Standard::MediaType()?,
        Standard::PrintQuality()?,
        Standard::Collation()?,
        Standard::InputBin()?,
        Standard::Bordering()?,
        Standard::Staple()?,
        Standard::HolePunch()?,
        Standard::Binding()?,
    ] {
        shown.Append(&choice)?;
    }
    Ok(())
}

/// Draws the pages for the preview and for the printer. Windows calls it from its own threads.
#[implement(
    IPrintDocumentSource,
    IPrintDocumentPageSource,
    IPrintPreviewPageCollection
)]
struct Document {
    job: Arc<Job>,
    device: ID3D11Device,
    preview: Mutex<Option<(IPrintPreviewDxgiPackageTarget, PrintPageDescription)>>,
    /// The page in the preview, counted from 1.
    shown: AtomicU32,
    resources: Mutex<RenderResources>,
}

impl Document {
    fn new(job: Arc<Job>) -> Result<Self> {
        let mut device = None;
        // WARP draws on PCs without a graphics card.
        for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
            let bgra = D3D11_CREATE_DEVICE_BGRA_SUPPORT;
            let version = D3D11_SDK_VERSION;
            let device = Some(&mut device as *mut _);
            let made = unsafe {
                D3D11CreateDevice(None, kind, None, bgra, None, version, device, None, None)
            };
            if made.is_ok() {
                break;
            }
        }
        Ok(Self {
            device: device.ok_or(E_FAIL)?,
            preview: Mutex::new(None),
            shown: AtomicU32::new(job.current as u32 + 1),
            resources: Mutex::new(RenderResources::new()),
            job,
        })
    }

    fn sheet(&self, page: usize, paper: &PrintPageDescription, scale: f64) -> Result<Sheet> {
        let page = self.job.pages.get(page).ok_or(E_INVALIDARG)?;
        let mut resources = self.resources.lock().unwrap();
        // A panic must not reach Windows: that would end the program.
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            Sheet::new(page, paper, scale, &mut resources)
        }));
        drawn
            .unwrap_or_else(|_| Err("The print job stopped".into()))
            .map_err(|e| Error::new(E_FAIL, e))
    }

    /// Print the pages with these indexes. `paper` tells the paper of the n-th printed one.
    fn print(
        &self,
        target: &IPrintDocumentPackageTarget,
        pages: &[usize],
        paper: impl Fn(u32) -> Result<PrintPageDescription>,
    ) -> Result<()> {
        unsafe {
            let device = D2D1CreateDevice(&self.device.cast::<IDXGIDevice>()?, None)?;
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let images: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let control = device.CreatePrintControl(&images, target, None)?;
            let add = |(n, page): (usize, &usize)| {
                let paper = paper(n as u32 + 1)?;
                // Dots per 1/96 inch.
                let sheet = self.sheet(*page, &paper, f64::from(paper.DpiX) / 96.0)?;
                let size = D2D_SIZE_U {
                    width: sheet.width as u32,
                    height: sheet.height as u32,
                };
                let properties = D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    ..Default::default()
                };
                let dots = Some(sheet.dots.as_ptr().cast());
                let bitmap = context.CreateBitmap(size, dots, size.width * 4, &properties)?;
                let place = D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: (sheet.width as f64 / sheet.scale) as f32,
                    bottom: (sheet.height as f64 / sheet.scale) as f32,
                };
                let list = context.CreateCommandList()?;
                context.SetTarget(&list);
                context.BeginDraw();
                let smooth = D2D1_INTERPOLATION_MODE_LINEAR;
                context.DrawBitmap(&bitmap, Some(&place), 1.0, smooth, None, None);
                context.EndDraw(None, None)?;
                context.SetTarget(None);
                list.Close()?;
                let size = D2D_SIZE_F {
                    width: paper.PageSize.Width,
                    height: paper.PageSize.Height,
                };
                control.AddPage(&list, size, None, None, None)
            };
            let added = pages.iter().enumerate().try_for_each(add);
            // Needed after an error, too.
            let closed = control.Close();
            added.and(closed)
        }
    }
}

impl IPrintDocumentSource_Impl for Document_Impl {}

impl IPrintDocumentPageSource_Impl for Document_Impl {
    fn GetPreviewPageCollection(
        &self,
        target: Option<&IPrintDocumentPackageTarget>,
    ) -> Result<IPrintPreviewPageCollection> {
        let id = &IPrintPreviewDxgiPackageTarget::IID;
        let target = unsafe { target.ok_or(E_INVALIDARG)?.GetPackageTarget(id)? };
        *self.preview.lock().unwrap() = Some((target, Default::default()));
        Ok(self.to_interface())
    }

    fn MakeDocument(
        &self,
        options: Option<&IInspectable>,
        target: Option<&IPrintDocumentPackageTarget>,
    ) -> Result<()> {
        self.job.busy.store(true, Relaxed);
        let print = || {
            let options: PrintTaskOptions = options.ok_or(E_INVALIDARG)?.cast()?;
            let count = self.job.pages.len();
            let ranges = options.CustomPageRanges().into_iter().flatten();
            let ranges: Vec<_> = ranges.collect();
            let mut pages = Vec::new();
            if ranges.is_empty() {
                pages.extend(0..count);
            }
            for range in ranges {
                // Somebody typed these numbers.
                let first = range.FirstPageNumber()?.max(1) as usize;
                let last = range.LastPageNumber()?.max(0) as usize;
                pages.extend(first - 1..last.min(count));
            }
            if pages.is_empty() {
                return Err(E_INVALIDARG.into());
            }
            self.print(target.ok_or(E_INVALIDARG)?, &pages, |n| {
                options.GetPageDescription(n)
            })
        };
        print().inspect_err(|e: &Error| self.job.tell(Err(e.message())))
    }
}

impl IPrintPreviewPageCollection_Impl for Document_Impl {
    /// The paper changed, or the preview begins.
    fn Paginate(&self, _page: u32, options: Option<&IInspectable>) -> Result<()> {
        let options: PrintTaskOptions = options.ok_or(E_INVALIDARG)?.cast()?;
        let paper = options.GetPageDescription(1)?;
        let target = {
            let mut preview = self.preview.lock().unwrap();
            let preview = preview.as_mut().ok_or(E_UNEXPECTED)?;
            preview.1 = paper;
            preview.0.clone()
        };
        // Not locked any more, because this may ask for a page at once.
        unsafe {
            target.InvalidatePreview()?;
            target.SetJobPageCount(FinalPageCount, self.job.pages.len() as u32)
        }
    }

    fn MakePage(&self, page: u32, width: f32, height: f32) -> Result<()> {
        if page != JOB_PAGE_APPLICATION_DEFINED {
            self.shown.store(page, Relaxed);
        }
        let page = self.shown.load(Relaxed);
        let preview = self.preview.lock().unwrap().clone();
        let (target, paper) = preview.ok_or(E_UNEXPECTED)?;
        let zoom = f64::from((width / paper.PageSize.Width).min(height / paper.PageSize.Height));
        // Twice as many dots as asked for, which is sharp on any screen.
        let sheet = self.sheet((page as usize).wrapping_sub(1), &paper, zoom * 2.0)?;
        let description = D3D11_TEXTURE2D_DESC {
            Width: sheet.width as u32,
            Height: sheet.height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let dots = D3D11_SUBRESOURCE_DATA {
            pSysMem: sheet.dots.as_ptr().cast(),
            SysMemPitch: sheet.width as u32 * 4,
            SysMemSlicePitch: 0,
        };
        let dpi = (96.0 * sheet.scale / zoom) as f32;
        let mut texture = None;
        unsafe {
            self.device
                .CreateTexture2D(&description, Some(&dots), Some(&mut texture))?;
            let surface: IDXGISurface = texture.ok_or(E_FAIL)?.cast()?;
            target.DrawPage(page, &surface, dpi, dpi)
        }
    }
}

/// A paper with a page on it.
struct Sheet {
    width: usize,
    height: usize,
    /// Dots per unit of the paper, which is 1/96 inch.
    scale: f64,
    /// Blue, green, red and alpha of every dot, from the top.
    dots: Vec<u8>,
}

impl Sheet {
    fn new(
        page: &Page,
        paper: &PrintPageDescription,
        scale: f64,
        resources: &mut RenderResources,
    ) -> std::result::Result<Self, String> {
        // The part that the printer reaches.
        let area = paper.ImageableRect;
        let (fit, turn) = windows_print::fit(page, area.Width.into(), area.Height.into());
        if !(fit > 0.0 && fit.is_finite() && scale > 0.0) {
            return Err("The print job stopped".into());
        }
        // These are the smallest and the largest picture that `render_page` draws. The large one
        // has 384 dots per inch on common paper: with 600, a page would take 130 MB.
        // Direct2D takes 16384 dots a side, and a roll of paper is long.
        let longest = f64::from(paper.PageSize.Width.max(paper.PageSize.Height));
        let scale = scale.min(16384.0 / longest).clamp(0.5 / fit, 4.0 / fit);
        let (w, h, picture) = windows_print::picture(page, (fit * scale) as f32, turn, resources)?;
        let dots = |length: f32| (f64::from(length) * scale).ceil() as usize;
        let (width, height) = (dots(paper.PageSize.Width), dots(paper.PageSize.Height));
        let start = |from: f32, length: f32, picture: usize| {
            let middle = f64::from(from + length / 2.0) * scale;
            (middle - picture as f64 / 2.0).round() as usize
        };
        let left = start(area.X, area.Width, w).min(width);
        let top = start(area.Y, area.Height, h).min(height);
        let mut sheet = vec![255; width * height * 4];
        // Rounding may put the last row or column just outside.
        let row = w.min(width - left) * 4;
        let rows = sheet.chunks_exact_mut(width * 4).skip(top);
        for (to, from) in rows.zip(picture.chunks_exact(w * 4)) {
            to[left * 4..][..row].copy_from_slice(&from[..row]);
        }
        Ok(Self {
            width,
            height,
            scale,
            dots: sheet,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeink_core::{Note, PageTemplate, PdfPage};
    use windows::core::{h, w};
    use windows::Foundation::{Rect, Size};
    use windows::Win32::Storage::Xps::Printing::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;

    /// A Letter paper with a margin of half an inch.
    fn letter() -> PrintPageDescription {
        PrintPageDescription {
            PageSize: Size {
                Width: 816.0,
                Height: 1056.0,
            },
            ImageableRect: Rect {
                X: 48.0,
                Y: 48.0,
                Width: 720.0,
                Height: 960.0,
            },
            DpiX: 600,
            DpiY: 600,
        }
    }

    /// An upright page and a wide one with the same ink, both dark to tell them from the paper.
    fn pages() -> Vec<Page> {
        let mut pages = Note::welcome("n".into(), 0).pages;
        pages[0].template = PageTemplate::Dark;
        pages.push(pages[0].clone());
        pages[1].pdf = Some(PdfPage {
            file: String::new(),
            page: 0,
            height: 459.0,
            data: None,
        });
        pages
    }

    #[test]
    fn a_page_lies_in_the_middle_of_the_paper() {
        let mut resources = RenderResources::new();
        let paper = letter();
        for scale in [0.01, 1.0, 2.0, 6.25] {
            let sheet = Sheet::new(&pages()[0], &paper, scale, &mut resources).unwrap();
            let size = |length: f64| (length * sheet.scale).ceil() as usize;
            assert_eq!((sheet.width, sheet.height), (size(816.0), size(1056.0)));
            let dot = |x: f64, y: f64| {
                let (x, y) = ((x * sheet.scale) as usize, (y * sheet.scale) as usize);
                sheet.dots[(y * sheet.width + x) * 4 + 1]
            };
            // 720 wide leaves (960 - 720 * 1056 / 816) / 2 = 14 free above and below.
            for (x, y) in [(44.0, 500.0), (772.0, 500.0), (400.0, 58.0), (400.0, 998.0)] {
                assert_eq!(dot(x, y), 255, "paper at {x}, {y}, scale {scale}");
            }
            for (x, y) in [(52.0, 500.0), (764.0, 500.0), (400.0, 66.0), (400.0, 990.0)] {
                assert!(dot(x, y) < 128, "page at {x}, {y}, scale {scale}");
            }
        }
        // Nothing sensible can be drawn on a paper without a size.
        let nothing = PrintPageDescription::default();
        assert!(Sheet::new(&pages()[0], &nothing, 1.0, &mut resources).is_err());
    }

    /// Windows prints into a PDF, which shows what a printer would get.
    #[test]
    fn pages_go_through_the_new_print_system() {
        let _turn = crate::print::tests::ONE_AT_A_TIME.lock();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let factory: IPrintDocumentPackageTargetFactory = CoCreateInstance(
                &PrintDocumentPackageTargetFactory,
                None,
                CLSCTX_INPROC_SERVER,
            )
            .unwrap();
            let file = std::env::temp_dir().join(format!("print-{}.pdf", uuid::Uuid::new_v4()));
            let name = HSTRING::from(file.as_os_str());
            let mode = (STGM_CREATE | STGM_WRITE | STGM_SHARE_DENY_WRITE).0;
            let out = SHCreateStreamOnFileEx(&name, mode, 0x80, true, None).unwrap();
            let printer = w!("Microsoft Print to PDF");
            let target =
                factory.CreateDocumentPackageTargetForPrintJob(printer, w!("Thử"), &out, None);
            let Ok(target) = target else {
                println!("this PC has no PDF printer");
                return;
            };
            let job = Job {
                title: h!("Thử").clone(),
                pages: pages(),
                current: 0,
                answer: std::sync::mpsc::channel().0,
                busy: Default::default(),
                opened: Default::default(),
                asked: Default::default(),
                ctx: Default::default(),
            };
            let document = Document::new(Arc::new(job)).unwrap();
            document.print(&target, &[1, 0], |_| Ok(letter())).unwrap();
            drop((target, out));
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
                std::fs::copy(&file, std::path::Path::new(&keep).with_extension("new.pdf"))
                    .unwrap();
            }
            let _ = std::fs::remove_file(file);
        }
    }
}
