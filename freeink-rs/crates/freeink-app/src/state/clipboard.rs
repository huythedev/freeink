//! Copy, cut and paste: ink and everything else on a page, and pictures of other programs.

use freeink_core::{parse_rgba8, Item, PageTemplate};
use freeink_io::import_image_rgba;
use freeink_render::{pixels, render_items, render_page};
use std::sync::Arc;

use super::{ActiveTool, FreeInkApp};

/// Dots per unit of the page in the picture that other programs get.
const SHARPNESS: f32 = 2.0;

/// What was copied last on a page, to paste it as it was. Other programs paste a picture of it.
pub struct Copied {
    items: Vec<Arc<Item>>,
    /// `clipboard_mark` right after.
    mark: i64,
}

/// A number that changes when any program puts something on the clipboard.
fn clipboard_mark() -> i64 {
    #[cfg(windows)]
    // SAFETY: it takes nothing and returns a number.
    return unsafe { windows::Win32::System::DataExchange::GetClipboardSequenceNumber() }.into();
    #[cfg(target_os = "macos")]
    // SAFETY: the messages and their types are those of the AppKit headers.
    return unsafe {
        use objc2::{class, msg_send, rc::Retained, runtime::AnyObject};
        let board: Retained<AnyObject> = msg_send![class!(NSPasteboard), generalPasteboard];
        let count: isize = msg_send![&*board, changeCount];
        count as i64
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    return 0;
}

/// Put a picture on the clipboard: its size, and red, green, blue and alpha of every dot.
fn copy_picture((width, height, dots): (u32, u32, Vec<u8>)) -> bool {
    let picture = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: dots.into(),
    };
    // A test must not replace what the user copied.
    !cfg!(test) && arboard::Clipboard::new().is_ok_and(|mut c| c.set_image(picture).is_ok())
}

impl FreeInkApp {
    pub fn copy_selection(&mut self) {
        let items = self.selected_items();
        if items.is_empty() {
            return;
        }
        if let Some(picture) = self.picture_of(&items) {
            copy_picture(picture);
        }
        let mark = clipboard_mark();
        self.copied = Some(Copied { items, mark });
        let message = self.tf("Copied · {mod}+V to paste", "mod", crate::ui::topbar::MOD);
        self.show_toast(message, None, None);
    }

    pub fn cut_selection(&mut self) {
        self.copy_selection();
        self.delete_selection();
    }

    pub fn paste(&mut self) {
        match &self.copied {
            Some(copied) if copied.mark == clipboard_mark() => {
                self.paste_items(&copied.items.clone());
            }
            _ => self.paste_other(),
        }
    }

    /// Items as other programs see them: on the color of the paper, without its lines.
    fn picture_of(&mut self, items: &[Arc<Item>]) -> Option<(u32, u32, Vec<u8>)> {
        let bounds = self.bounds_of(items)?;
        let template = self.current_page().template;
        let size = self.page_size(self.current_page_idx);
        let paper = match template {
            PageTemplate::Dark => "#243340",
            _ => "#ffffff",
        };
        let paper = parse_rgba8(paper);
        let page = render_items(items, template, size, SHARPNESS, &mut self.resources)?;
        let dot = |v: f64, limit: u32| (v * f64::from(SHARPNESS)).clamp(0.0, limit.into()) as u32;
        let (x, y) = (dot(bounds.x, page.width()), dot(bounds.y, page.height()));
        let right = dot(bounds.x + bounds.w, page.width());
        let bottom = dot(bounds.y + bounds.h, page.height());
        let mut dots = Vec::new();
        for y in y..bottom {
            for x in x..right {
                let ink = page.pixel(x, y)?;
                let under = u32::from(255 - ink.alpha());
                let mix = |ink: u8, paper: u8| ink + (u32::from(paper) * under / 255) as u8;
                dots.extend([
                    mix(ink.red(), paper[0]),
                    mix(ink.green(), paper[1]),
                    mix(ink.blue(), paper[2]),
                    255,
                ]);
            }
        }
        (!dots.is_empty()).then_some((right - x, bottom - y, dots))
    }

    /// Put copied items on the page: where they were on theirs, if that place is in view.
    pub(crate) fn paste_items(&mut self, items: &[Arc<Item>]) {
        self.commit_text_edit();
        let Some(mut b) = self.bounds_of(items) else {
            return;
        };
        let from = (b.x, b.y);
        let view = self.visible_part();
        let middle = b.y + b.h / 2.0;
        if !(view.y..=view.y + view.h).contains(&middle) {
            let height = self.page_size(self.current_page_idx).1;
            let lowest = (height - b.h).max(0.0);
            b.y = (view.y + (view.h - b.h) / 2.0).clamp(0.0, lowest);
        }
        // Not exactly on top of the same things.
        let first = self.bounds(&items[0]);
        for _ in 0..20 {
            let (x, y) = (first.x + b.x - from.0, first.y + b.y - from.1);
            let mut there = self.current_page().items.iter().map(|it| self.bounds(it));
            if !there.any(|there| (there.x - x).hypot(there.y - y) < 1.0) {
                break;
            }
            let (dx, dy) = self.next_to(b);
            (b.x, b.y) = (b.x + dx, b.y + dy);
        }
        self.add_copies(items, b.x - from.0, b.y - from.1);
        self.tool = ActiveTool::Lasso;
    }

    /// Insert what another program put on the clipboard: picture files, a picture or words.
    fn paste_other(&mut self) {
        let Ok(mut clipboard) = arboard::Clipboard::new() else {
            return;
        };
        if let Ok(files) = clipboard.get().file_list() {
            for path in files {
                self.import_path(&path);
            }
            return;
        }
        match clipboard.get_image() {
            Ok(img) => match import_image_rgba(img.width, img.height, img.bytes.into_owned()) {
                Ok(img) => self.insert_image(img),
                Err(e) => self.show_toast(e.to_string(), None, None),
            },
            Err(_) => match clipboard.get_text() {
                Ok(text) if !text.trim().is_empty() => self.paste_text(&text),
                _ => self.show_toast(self.t("There is nothing to paste"), None, None),
            },
        }
    }

    /// Words of another program become a text in the middle of the view.
    fn paste_text(&mut self, text: &str) {
        if self.word.is_some() {
            return self.show_toast(self.t("A Word file takes only ink here"), None, None);
        }
        let (color, size) = match self.ink {
            3 => (self.color.clone(), self.width),
            _ => self.inks[3].clone(),
        };
        let view = self.visible_part();
        let w = 560.0;
        self.paste_items(&[Arc::new(Item::Text {
            id: None,
            text: text.replace("\r\n", "\n").trim_end().into(),
            x: (view.w - w) / 2.0,
            y: view.y + view.h / 4.0,
            w,
            size,
            weight: 400,
            font: self.font.clone(),
            color,
            erasures: Vec::new(),
        })]);
    }

    pub fn copy_current_page_image(&mut self) {
        let (scale, background) = (self.export_modal.img_scale, self.export_modal.img_bg);
        let page = self.current_page().clone();
        let message = match render_page(&page, scale, background, &mut self.resources) {
            Ok(page) if copy_picture((page.width(), page.height(), pixels(&page))) => {
                "Page copied to clipboard".into()
            }
            Ok(_) => "Clipboard copy failed".into(),
            Err(e) => e,
        };
        self.show_toast(message, None, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{app, has_text};
    use freeink_core::{Note, Page, ShapeKind};

    #[test]
    fn copies_land_in_view_on_any_page_and_look_right_elsewhere() {
        let mut app = app();
        app.add_note(Note::new("n".into(), "copy", PageTemplate::Dark, 1));
        app.current_note_mut()
            .pages
            .push(Page::new(PageTemplate::Blank));
        (app.zoom, app.view_size) = (1.0, egui::vec2(1000.0, 500.0));
        app.go_to_page(0);
        app.current_page_mut().items.push(Arc::new(Item::Shape {
            id: Some("box".into()),
            shape: ShapeKind::Rect,
            x: 100.0,
            y: 100.0,
            x2: 200.0,
            y2: 150.0,
            width: 4.0,
            color: "#ffffff".into(),
            erasures: Vec::new(),
        }));
        app.selection = ["box".into()].into();
        let items = app.selected_items();
        let from = app.bounds_of(&items).unwrap();
        let place = |app: &FreeInkApp| app.selection_bounds().unwrap();

        // White ink stays visible in a picture of it, which ends with the ink.
        let (w, h, dots) = app.picture_of(&items).unwrap();
        assert_eq!((w, h), (2 * from.w as u32, 2 * from.h as u32));
        let dot = |x: u32, y: u32| &dots[((y * w + x) * 4) as usize..][..4];
        assert_eq!(dot(1, 1), [0x24, 0x33, 0x40, 255], "the paper");
        assert_eq!(dot(w / 2, 16), [255; 4], "the ink");

        // Beside itself on its own page, at the same place on another one.
        app.paste_items(&items);
        assert_eq!(
            (place(&app).x, place(&app).y),
            (from.x + 18.0, from.y + 18.0)
        );
        app.paste_items(&items);
        assert_eq!(place(&app).x, from.x + 36.0);
        app.go_to_page(1);
        app.paste_items(&items);
        assert_eq!(app.current_page().items.len(), 1);
        assert_eq!(place(&app), from);
        app.undo();
        assert!(app.current_page().items.is_empty());

        // That place is out of view: into the middle of what is seen.
        app.pan.y -= 500.0;
        app.paste_items(&items);
        let (view, new) = (app.visible_part(), place(&app));
        assert!(new.y > view.y && new.y + new.h < view.y + view.h, "{new:?}");

        // Words of another program come into view, too.
        app.paste_text("one\r\ntwo\r\n");
        let new = place(&app);
        assert!(new.y > view.y && new.y + new.h < view.y + view.h, "{new:?}");
        assert!(has_text(app.current_note(), "one\ntwo"));
    }
}
