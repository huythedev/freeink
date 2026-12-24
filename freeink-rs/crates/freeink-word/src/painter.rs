//! Draws pages on a thread of its own, so that writing and typing never wait for it.

use crate::fonts::{Chains, Given};
use docx_layout::display_list::{DisplayList, DisplayPage};
use docx_raster::{render_page_cached_scaled, GlyphCache, ImageCache, ImageMap, RenderResources};
use ooxml_text::{FontId, FontStore};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// A drawn page: opaque pixels, four bytes each.
pub struct Painted {
    pub page: usize,
    /// The number of the order.
    pub number: u64,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub struct Order {
    pub page: usize,
    pub number: u64,
    pub scale: f32,
    pub content: DisplayPage,
    pub chains: Arc<Chains>,
    /// Fonts and pictures that were not sent before.
    pub fonts: Vec<Given>,
    pub pictures: Vec<(String, Vec<u8>)>,
}

pub struct Painter {
    orders: Sender<Order>,
    done: Receiver<Painted>,
}

#[derive(Default)]
struct Desk {
    fonts: FontStore,
    pictures: ImageMap,
    glyphs: GlyphCache,
    images: ImageCache,
}

impl Painter {
    /// `ready` is called on the other thread after each page.
    pub fn new(ready: impl Fn() + Send + 'static) -> Self {
        let (orders, inbox) = channel::<Order>();
        let (outbox, done) = channel();
        std::thread::spawn(move || {
            let mut desk = Desk::default();
            while let Ok(order) = inbox.recv() {
                let mut waiting = vec![order];
                waiting.extend(inbox.try_iter());
                for i in 0..waiting.len() {
                    desk.take(&mut waiting[i]);
                    // Only the newest of the same page is worth drawing.
                    let page = waiting[i].page;
                    if waiting[i + 1..].iter().any(|later| later.page == page) {
                        continue;
                    }
                    if outbox.send(desk.paint(&waiting[i])).is_err() {
                        return;
                    }
                    ready();
                }
            }
        });
        Self { orders, done }
    }

    pub fn order(&self, order: Order) {
        // It only fails when the thread is gone, and then no page comes back.
        let _ = self.orders.send(order);
    }

    pub fn finished(&self) -> impl Iterator<Item = Painted> + '_ {
        self.done.try_iter()
    }

    /// The next page, when one was ordered.
    pub fn wait(&self) -> Option<Painted> {
        self.done.recv().ok()
    }
}

impl Desk {
    fn take(&mut self, order: &mut Order) {
        for font in order.fonts.drain(..) {
            // The numbers are the same as in the other thread, as the order is.
            let _ = match font {
                Given::File(bytes) => self.fonts.register(bytes.to_vec()),
                Given::Instead(base, family) => {
                    let base = FontId::from_u32(base);
                    self.fonts.register_named_substitute(base, &family)
                }
            };
        }
        self.pictures.extend(order.pictures.drain(..));
    }

    fn paint(&mut self, order: &Order) -> Painted {
        let mut painted = Painted {
            page: order.page,
            number: order.number,
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
        let chains = order.chains.iter();
        let chains = chains.map(|(k, ids)| {
            let ids = ids.iter().map(|id| FontId::from_u32(*id));
            (k.clone(), ids.collect())
        });
        let chains = chains.collect();
        let list = DisplayList {
            contract_version: None,
            pages: vec![order.content.clone()],
        };
        // A page that the engine cannot draw must not end the app; it stays white.
        let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let resources = RenderResources::new(&self.fonts, &chains, &self.pictures);
            let (glyphs, images) = (&mut self.glyphs, &mut self.images);
            render_page_cached_scaled(&list, 0, &resources, glyphs, images, order.scale)
        }));
        let Ok(drawn) = drawn else {
            self.glyphs = GlyphCache::default();
            self.images = ImageCache::default();
            return painted;
        };
        // The engine gives its pixels only as a PNG.
        let pixmap = drawn.and_then(|p| {
            tiny_skia_word::Pixmap::decode_png(&p.bytes).map_err(|error| error.to_string())
        });
        if let Ok(pixmap) = pixmap {
            painted.width = pixmap.width();
            painted.height = pixmap.height();
            painted.pixels = pixmap.take();
        }
        painted
    }
}
