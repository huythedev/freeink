//! FreeInk — Native Rust Desktop Handwriting Application.

// No console window beside the app.
#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod canvas;
#[cfg(all(windows, not(debug_assertions)))]
mod file_type;
mod instance;
mod print;
#[cfg(target_os = "macos")]
mod print_mac;
#[cfg(windows)]
mod print_windows;
mod state;
mod ui;
mod updater;
#[cfg(windows)]
mod window_windows;

use state::{ActiveTool, FreeInkApp};
use std::io::Write;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

impl eframe::App for FreeInkApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let run = catch_unwind(AssertUnwindSafe(|| self.frame(ctx)));
        if let Err(crash) = run {
            write_crash_log();
            let _ = catch_unwind(AssertUnwindSafe(|| self.save_pending()));
            resume_unwind(crash);
        }
    }

    fn on_exit(&mut self) {
        self.save_settings();
        self.commit_text_edit();
        self.persist_current_note();
        self.finish_printing();
        if self.save_error.is_none() {
            self.updater.apply_on_exit();
        }
        self.forget_opening();
    }
}

/// Whether the keyboard writes into a text field. A focused button does not count.
fn typing(ctx: &egui::Context) -> bool {
    let focused = ctx.memory(|m| m.focused());
    let field = |id| egui::text_edit::TextEditState::load(ctx, id).is_some();
    focused.is_some_and(|id| id == canvas::word_text_id() || field(id))
}

impl FreeInkApp {
    fn frame(&mut self, ctx: &egui::Context) {
        self.note_shown(ctx);
        let now = Instant::now();
        self.frame_ms = now.duration_since(self.last_frame_at).as_secs_f64() * 1000.0;
        self.last_frame_at = now;
        let win_dt = now.duration_since(self.input_window_start).as_secs_f64();
        if win_dt >= 0.5 {
            self.input_hz = self.input_count_window as f64 / win_dt;
            self.input_count_window = 0;
            self.input_window_start = now;
        }

        let dialog_open = self.is_dialog_open();
        let wants_kb = typing(ctx);
        if !dialog_open
            && self.drawing.is_none()
            && ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Copy
                            | egui::Event::Cut
                    )
                })
            })
        {
            // A copy: opening a file dialog here must not hold on to egui's input.
            self.shortcuts(&ctx.input(|i| i.clone()), wants_kb);
        }

        if self.paste_requested(ctx) && !dialog_open && !wants_kb {
            self.paste();
        }
        let print = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::P));
        if print && !dialog_open && self.drawing.is_none() {
            self.print(ctx);
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        for path in dropped.into_iter().filter_map(|f| f.path) {
            self.import_path(&path);
        }

        let requests = self.open_requests.as_ref();
        let requests: Vec<_> = requests.map_or(Vec::new(), |r| r.try_iter().collect());
        for files in requests {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            for file in files {
                self.import_path(&file);
            }
        }
        // By now the first frame was shown, so this version works.
        if !self.views.is_empty() {
            if let Some(data_dir) = self.starting.take() {
                updater::works(&data_dir);
            }
            // The old app waits for this.
            if let Some((path, report)) = self.old_notes_report.take() {
                let _ = freeink_io::write_atomic(&path, report.as_bytes());
            }
        }

        self.receive_word_print(ctx);
        self.poll_printing();
        self.poll_updater(ctx);
        self.poll_report();
        if self.should_close_for_update {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.may_close(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        self.draw_workspace(ctx);
        self.autosave(ctx);
        self.back_up_daily(ctx);
        if !ctx.input(|i| i.pointer.any_down()) {
            self.save_settings();
        }
    }

    fn shortcuts(&mut self, i: &egui::InputState, typing: bool) {
        let last_page = self.current_note().pages.len() - 1;
        if i.key_pressed(egui::Key::F1) {
            self.show_help = true;
            return;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::S) {
            if i.modifiers.shift {
                self.save_as_freeink(true);
            } else {
                self.smart_save();
            }
            return;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::O) {
            self.open_file_dialog();
            return;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::E) {
            self.open_export_modal();
            return;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::N) {
            self.new_note_modal.title.clear();
            self.new_note_modal.open = true;
            return;
        }
        if i.modifiers.command {
            for (key, zoom) in [
                (egui::Key::Plus, self.zoom + 0.15),
                (egui::Key::Equals, self.zoom + 0.15),
                (egui::Key::Minus, self.zoom - 0.15),
                (egui::Key::Num0, 1.),
            ] {
                if i.key_pressed(key) {
                    self.set_zoom(zoom);
                }
            }
        }
        if typing {
            return;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::Z) {
            if i.modifiers.shift {
                self.redo()
            } else {
                self.undo()
            }
        } else if i.modifiers.command && i.key_pressed(egui::Key::Y) {
            self.redo();
        } else if i.modifiers.command && i.key_pressed(egui::Key::A) {
            self.select_all();
        } else if i.modifiers.command && i.key_pressed(egui::Key::D) {
            self.duplicate_selection();
        } else if i.events.contains(&egui::Event::Copy) {
            self.copy_selection();
        } else if i.events.contains(&egui::Event::Cut) {
            self.cut_selection();
        } else if i.modifiers.command || i.modifiers.alt {
            // Other combinations are not tools.
        } else if i.key_pressed(egui::Key::PageDown) {
            self.turn_to_page((self.current_page_idx + 1).min(last_page));
        } else if i.key_pressed(egui::Key::PageUp) {
            self.turn_to_page(self.current_page_idx.saturating_sub(1));
        } else if i.key_pressed(egui::Key::Home) {
            self.turn_to_page(0);
        } else if i.key_pressed(egui::Key::End) {
            self.turn_to_page(last_page);
        } else if i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace) {
            self.delete_selection();
        } else if i.key_pressed(egui::Key::P) || i.key_pressed(egui::Key::B) {
            // The buttons of a drawing tablet send the keys of Photoshop: B, and the brackets.
            self.tool = ActiveTool::Pen;
        } else if i.key_pressed(egui::Key::OpenBracket) {
            self.resize_tool(-1.0);
        } else if i.key_pressed(egui::Key::CloseBracket) {
            self.resize_tool(1.0);
        } else if i.key_pressed(egui::Key::K) {
            self.tool = ActiveTool::Pencil;
        } else if i.key_pressed(egui::Key::H) {
            self.tool = ActiveTool::Highlighter;
        } else if i.key_pressed(egui::Key::E) {
            if i.modifiers.shift {
                self.last_eraser = ActiveTool::PixelEraser;
                self.tool = ActiveTool::PixelEraser;
            } else {
                self.tool = self.last_eraser;
            }
        } else if i.key_pressed(egui::Key::L) {
            self.tool = ActiveTool::Lasso;
        } else if i.key_pressed(egui::Key::S) {
            self.tool = ActiveTool::Shape;
        } else if i.key_pressed(egui::Key::T) {
            self.tool = ActiveTool::Text;
        } else if i.key_pressed(egui::Key::V) {
            self.tool = ActiveTool::Hand;
        } else if i.key_pressed(egui::Key::R) {
            self.ruler = !self.ruler;
        } else if i.key_pressed(egui::Key::Escape) {
            if self.text_edit.is_some() {
                self.finish_text();
            } else {
                self.selection.clear();
            }
            self.color_picker.open = false;
        }
    }

    /// Ctrl+V. egui reports it only when the clipboard holds text, and hides the key press;
    /// for a picture, all that arrives is the release of a V that was never pressed.
    pub(crate) fn paste_requested(&mut self, ctx: &egui::Context) -> bool {
        ctx.input(|i| {
            if i.modifiers.command {
                self.command_at = Some(i.time);
            }
            let mut paste = false;
            for e in &i.events {
                if let egui::Event::Key {
                    key: egui::Key::V,
                    pressed,
                    ..
                } = e
                {
                    // Ctrl may be let go just before V.
                    paste |= !pressed
                        && !self.v_pressed
                        && self.command_at.is_some_and(|t| i.time - t < 0.5);
                    self.v_pressed = *pressed;
                }
            }
            paste
        })
    }

    fn apply_theme(&self, ctx: &egui::Context) {
        use egui::{SystemTheme, ThemePreference};
        let (theme, title_bar) = match self.dark {
            None => (ThemePreference::System, SystemTheme::SystemDefault),
            Some(true) => (ThemePreference::Dark, SystemTheme::Dark),
            Some(false) => (ThemePreference::Light, SystemTheme::Light),
        };
        if ctx.options(|o| o.theme_preference) != theme {
            ctx.set_theme(theme);
            ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(title_bar));
        }
    }

    fn draw_workspace(&mut self, ctx: &egui::Context) {
        if self.views.is_empty() {
            self.sidebar_open = ctx.screen_rect().width() >= 1100.;
        }
        self.apply_theme(ctx);
        // The sidebar comes first: its edge is one line from the top of the window to the bottom.
        ui::sidebar::draw_sidebar(self, ctx);
        ui::topbar::draw_topbar(self, ctx);
        let chosen = (self.color.clone(), self.width, self.font.clone());
        ui::ribbon::draw_ribbon(self, ctx);
        self.restyle.color |= self.color != chosen.0;
        self.restyle.size |= self.width != chosen.1;
        self.restyle.font |= self.font != chosen.2;
        if !ctx.input(|i| i.pointer.any_down()) {
            self.restyle_selection(); // one step in the history for a whole pull at a slider
        }
        let ink = self.ink;
        self.use_tool_ink();
        if ink != self.ink {
            ctx.request_repaint(); // the ribbon still shows the old color
        }
        if self.views.is_empty() {
            self.set_zoom(
                ((ctx.available_rect().width() - 44.)
                    / self.page_size(self.current_page_idx).0 as f32)
                    .min(1.),
            );
        }
        if self.shown.0 != self.current_note().id {
            self.note_shown(ctx); // opened in the sidebar just now
        }
        canvas::draw_canvas_and_status(self, ctx);
        ui::modals::draw_modals(self, ctx);
        ui::tour::draw_tour(self, ctx);
        // Show where the Tab key is.
        let focused = ctx.memory(|m| m.focused()).filter(|_| !typing(ctx));
        if let Some(widget) = focused.and_then(|id| ctx.read_response(id)) {
            ctx.layer_painter(widget.layer_id).rect_stroke(
                widget.interact_rect,
                8.,
                egui::Stroke::new(2_f32, ctx.style().visuals.hyperlink_color),
                egui::StrokeKind::Inside,
            );
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drop_hint"));
            let painter = ctx.layer_painter(layer);
            let screen = ctx.screen_rect();
            painter.rect_filled(screen, 0., egui::Color32::from_black_alpha(140));
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                self.t("Drop files to open or insert them"),
                ui::bold(24.),
                egui::Color32::WHITE,
            );
        }
    }
}

/// Where `crash.log` is, and what the last crash was. Some are caught, such as those of a damaged
/// PDF, so only the one that ends the app goes to the file.
static CRASH: Mutex<(PathBuf, String)> = Mutex::new((PathBuf::new(), String::new()));

fn remember_crashes(data_dir: &Path) {
    if let Ok(mut last) = CRASH.lock() {
        last.0 = data_dir.join("crash.log");
    }
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |crash| {
        let time = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
        let trace = std::backtrace::Backtrace::force_capture();
        let entry = format!(
            "FreeInk {} on {}, {} s after 1970\n{crash}\n{trace}\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            time.as_secs(),
        );
        if let Ok(mut last) = CRASH.lock() {
            last.1 = entry;
        }
        usual(crash);
    }));
}

/// Nobody sees the console.
fn write_crash_log() {
    let Ok(mut last) = CRASH.lock() else {
        return;
    };
    let entry = std::mem::take(&mut last.1);
    if entry.is_empty() || last.0.as_os_str().is_empty() {
        return;
    }
    let small = std::fs::metadata(&last.0).is_ok_and(|m| m.len() < 100_000);
    let file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(small)
        .truncate(!small)
        .open(&last.0);
    let _ = file.and_then(|mut file| file.write_all(entry.as_bytes()));
}

fn main() -> eframe::Result<()> {
    if std::env::args().nth(1).as_deref() == Some(updater::CHECK) {
        return Ok(());
    }
    let startup_files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        // A note keeps the path of its file, wherever the app starts the next time.
        .filter_map(|arg| std::path::absolute(arg).ok())
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            ext.eq_ignore_ascii_case("freeink")
                || ext.eq_ignore_ascii_case("pdf")
                || ext.eq_ignore_ascii_case("docx")
                || p.join(state::OLD_LIBRARY).is_file()
        })
        .collect();

    let data_dir = freeink_io::NotebookStore::default_dir().ok();
    let claimed = data_dir.as_deref();
    let instance = match claimed.map(|dir| instance::claim(dir, &startup_files)) {
        Some(None) => return Ok(()),
        claimed => claimed.flatten(),
    };
    if let Some(dir) = &data_dir {
        remember_crashes(dir);
    }
    let start = data_dir.as_deref().map(updater::begin);
    let go_back = || data_dir.as_deref().is_some_and(updater::go_back);
    if start == Some(updater::Start::Broken) && go_back() {
        return Ok(());
    }
    let starting = data_dir.clone();
    let first_notes = match freeink_io::from_store().then(state::copy_first_notes) {
        Some(None) => return Ok(()),
        copied => copied.flatten().unwrap_or(0),
    };
    // The package from the Microsoft Store tells Windows all of this.
    #[cfg(all(windows, not(debug_assertions)))]
    std::thread::spawn(|| {
        if freeink_io::from_store() {
            return;
        }
        if let Ok(program) = std::env::current_exe() {
            let _ = file_type::show_version(&program);
            let _ = file_type::register(&program);
            let _ = file_type::refresh_icons();
        }
    });
    // The Dock shows the icon of the app bundle, which has the empty edge of Mac icons.
    #[cfg(target_os = "macos")]
    let icon = egui::IconData::default();
    #[cfg(not(target_os = "macos"))]
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../../assets/app.png"))
        .expect("bundled FreeInk logo");

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("FreeInk ", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1420.0, 920.0])
            // All of it fits above the taskbar of a small screen at 200%.
            .with_min_inner_size([760.0, 440.0])
            .with_icon(icon),
        renderer: eframe::Renderer::Wgpu,
        // Every frame that waits for the screen makes the ink trail the pen. The default is 2.
        wgpu_options: eframe::egui_wgpu::WgpuConfiguration {
            desired_maximum_frame_latency: Some(1),
            ..Default::default()
        },
        ..Default::default()
    };

    let run = || {
        eframe::run_native(
            "FreeInk",
            options,
            Box::new(move |cc| {
                let mut app = FreeInkApp::new(cc, startup_files);
                let ctx = cc.egui_ctx.clone();
                app.open_requests = instance
                    .as_ref()
                    .map(|i| i.listen(move || ctx.request_repaint()));
                app.instance = instance;
                app.starting = starting;
                if let Some(updater::Start::CameBack(version)) = start {
                    app.tell_came_back(&version);
                }
                if first_notes > 0 {
                    app.tell_first_notes(first_notes);
                }
                Ok(Box::new(app))
            }),
        )
    };
    let result = catch_unwind(AssertUnwindSafe(run)).unwrap_or_else(|crash| {
        write_crash_log();
        resume_unwind(crash)
    });
    if result.is_err() && go_back() {
        return Ok(());
    }
    // Without a console nobody would see why. The old app shows its own message.
    if let (Err(e), None) = (&result, std::env::var_os("FREEINK_FROM_OLD_APP")) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("FreeInk")
            .set_description(format!("FreeInk could not start: {e}"))
            .show();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use egui::{Event, Key, Modifiers};
    use freeink_core::{tr, Language, Page, PageTemplate};

    #[test]
    fn a_crash_loses_no_earlier_change() {
        let mut app = app();
        app.create_note("open".into(), PageTemplate::Blank);
        let id = app.notes[1].id.clone().unwrap();
        app.notes[1].title = "changed".into();
        app.touch_note(&id);
        app.current_note_mut().pages.clear(); // a mistake that no frame survives
        let ctx = egui::Context::default();
        let frame = |ctx: &egui::Context| {
            eframe::App::update(&mut app, ctx, &mut eframe::Frame::_new_kittest());
        };
        let crash = catch_unwind(AssertUnwindSafe(|| {
            let _ = ctx.run(Default::default(), frame);
        }));
        assert!(crash.is_err());
        let saved = app.store.as_ref().unwrap().list().unwrap().notes;
        assert!(saved.iter().any(|(note, _)| note.title == "changed"));
    }

    #[test]
    fn the_app_works_from_the_keyboard() {
        let mut app =
            FreeInkApp::with_store(freeink_io::NotebookStore::open_in_memory(), Vec::new());
        app.current_note_mut()
            .pages
            .push(Page::new(PageTemplate::Blank));
        let ctx = egui::Context::default();
        ui::configure(&ctx, &app.resources);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1420., 920.));
        let frame = |app: &mut FreeInkApp, events: Vec<Event>, modifiers| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                modifiers,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                app.shortcuts(&ctx.input(|i| i.clone()), typing(ctx));
                app.draw_workspace(ctx);
            });
        };
        let press = |app: &mut FreeInkApp, key, modifiers| {
            for pressed in [true, false] {
                let event = Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                };
                frame(app, vec![event], modifiers);
            }
        };
        let none = Modifiers::NONE;
        frame(&mut app, vec![], none);

        press(&mut app, Key::PageDown, none);
        assert_eq!(app.current_page_idx, 1);
        press(&mut app, Key::PageDown, none);
        assert_eq!(app.current_page_idx, 1);
        press(&mut app, Key::Home, none);
        assert_eq!(app.current_page_idx, 0);
        let zoom = app.zoom;
        press(&mut app, Key::Minus, Modifiers::COMMAND);
        assert!(app.zoom < zoom && ctx.zoom_factor() == 1.);

        // Tab reaches the sidebar button, Enter presses it, and tool keys still work there.
        let open = app.sidebar_open;
        press(&mut app, Key::Tab, none);
        assert!(ctx.memory(|m| m.focused()).is_some());
        press(&mut app, Key::K, none);
        assert_eq!(app.tool, ActiveTool::Pencil);
        press(&mut app, Key::P, Modifiers::COMMAND);
        assert_eq!(app.tool, ActiveTool::Pencil);
        press(&mut app, Key::R, none);
        assert!(app.ruler);
        press(&mut app, Key::R, none);
        assert!(!app.ruler);

        // The keys that the buttons of a tablet send.
        press(&mut app, Key::B, none);
        assert_eq!((app.tool, app.width), (ActiveTool::Pen, 3.0));
        press(&mut app, Key::CloseBracket, none);
        assert_eq!(app.width, 4.0);
        for _ in 0..20 {
            press(&mut app, Key::OpenBracket, none);
        }
        assert_eq!(app.width, 1.0);
        app.tool = ActiveTool::PixelEraser;
        press(&mut app, Key::CloseBracket, none);
        assert_eq!((app.width, app.eraser_width), (1.0, 24.0));
        app.tool = ActiveTool::Pencil;
        press(&mut app, Key::Enter, none);
        assert_ne!(app.sidebar_open, open);

        // Letters typed into the title are not tools.
        while !typing(&ctx) {
            press(&mut app, Key::Tab, none);
        }
        press(&mut app, Key::P, none);
        assert_eq!(app.tool, ActiveTool::Pencil);

        // A mouse click leaves no focus mark behind.
        press(&mut app, Key::Escape, none);
        let pos = egui::pos2(1160., 62.);
        for pressed in [true, false] {
            let click = Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: none,
            };
            frame(&mut app, vec![Event::PointerMoved(pos), click], none);
        }
        assert!(ctx.memory(|m| m.focused()).is_none());
    }

    #[test]
    fn ctrl_v_is_recognized_without_text_on_the_clipboard() {
        use egui::{Event, Key, Modifiers, RawInput};
        let mut app = app();
        let ctx = egui::Context::default();
        let mut time = 0.0;
        let mut v = |app: &mut FreeInkApp, pressed: Option<bool>, modifiers: Modifiers| {
            time += 0.1;
            let key = pressed.map(|pressed| Event::Key {
                key: Key::V,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
            let input = RawInput {
                time: Some(time),
                modifiers,
                events: key.into_iter().collect(),
                ..Default::default()
            };
            let mut paste = false;
            let _ = ctx.run(input, |ctx| paste |= app.paste_requested(ctx));
            paste
        };
        let none = Modifiers::NONE;
        // Plain V picks the pan tool.
        assert!(!v(&mut app, Some(true), none) && !v(&mut app, Some(false), none));
        // Ctrl+V: the press is hidden, and Ctrl may be let go first.
        assert!(!v(&mut app, None, Modifiers::COMMAND));
        assert!(v(&mut app, Some(false), Modifiers::COMMAND));
        assert!(!v(&mut app, None, Modifiers::COMMAND));
        assert!(v(&mut app, Some(false), none));
    }

    #[test]
    fn every_text_has_a_vietnamese_translation() {
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut folders = [
            "freeink-app/src",
            "freeink-core/src",
            "freeink-io/src",
            "freeink-word/src",
        ]
        .map(|folder| crates.join(folder))
        .to_vec();
        let mut sources = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if !path.ends_with("tests.rs") {
                    sources.push(std::fs::read_to_string(path).unwrap());
                }
            }
        }
        let starts = [
            ".t(\"",
            ".tf(\"",
            "tr(lang,\"",
            "tr_fmt(app.lang,\"",
            "show_toast(\"",
            "Invalid(\"",
            "Unsupported(\"",
            "Damaged(\"",
            "Invalid(format!(\"",
            "Image(\"",
            "Pdf(\"",
            "Pdf(format!(\"",
        ];
        let mut missing = Vec::new();
        let mut seen = 0;
        for source in sources {
            let code = source.split("#[cfg(test)]").next().unwrap();
            // Without line breaks, a call looks the same however it was formatted.
            let code: String = code.lines().map(str::trim).collect();
            let code = code.replace(", \"", ",\"");
            for start in starts {
                for part in code.split(start).skip(1) {
                    let part = part.replace("\\\"", "\u{1}");
                    let text = part.split('"').next().unwrap().replace('\u{1}', "\"");
                    seen += 1;
                    if freeink_core::tr_message(Language::Vi, &text) == text {
                        missing.push(text);
                    }
                }
            }
        }
        assert!(seen > 150, "only {seen} texts found");
        assert!(missing.is_empty(), "{missing:#?}");
        for (_, paper) in ui::PAPERS {
            assert_ne!(tr(Language::Vi, paper), paper);
        }
    }
}
