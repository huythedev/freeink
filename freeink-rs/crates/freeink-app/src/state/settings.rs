//! What the app remembers between runs: language, theme, and the ink of each tool.

use freeink_core::{hex_to_hsv, hsv_to_hex, Language};
use freeink_ink::SmoothingLevel;
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

use super::{ActiveTool, FreeInkApp, PALETTE};

/// Choices remembered between runs.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    lang: Language,
    color: String,
    width: f64,
    pencil: (String, f64),
    highlighter: (String, f64),
    text: (String, f64),
    font: String,
    eraser_width: f64,
    pixel_eraser: bool,
    follow_text: bool,
    smoothing: SmoothingLevel,
    pressure: bool,
    /// None follows the system.
    dark: Option<bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            lang: Language::En,
            color: PALETTE[0].into(),
            width: 3.0,
            pencil: (PALETTE[0].into(), 2.0),
            highlighter: (PALETTE[2].into(), 4.0),
            text: (PALETTE[0].into(), 22.0),
            font: String::new(),
            eraser_width: 20.0,
            pixel_eraser: false,
            follow_text: true,
            smoothing: SmoothingLevel::Natural,
            pressure: true,
            dark: None,
        }
    }
}

/// How large letters can be.
pub const TEXT_SIZES: RangeInclusive<f64> = 8.0..=96.0;

/// The language to start with, before one was chosen.
pub(super) fn system_language() -> Language {
    match sys_locale::get_locale() {
        Some(name) if name.starts_with("vi") && !cfg!(test) => Language::Vi,
        _ => Language::En,
    }
}

impl FreeInkApp {
    /// Pen, pencil, highlighter and text each have their own color and width.
    pub fn use_tool_ink(&mut self) {
        self.inks[self.ink] = (self.color.clone(), self.width);
        self.ink = match self.tool {
            ActiveTool::Pen | ActiveTool::Shape => 0,
            ActiveTool::Pencil => 1,
            ActiveTool::Highlighter => 2,
            ActiveTool::Text => 3,
            _ => return,
        };
        let (color, width) = self.inks[self.ink].clone();
        if color != self.color {
            self.set_color(&color);
        }
        self.width = width;
    }

    /// The width of the tool, or the size of its letters, and what it can be.
    pub fn tool_size(&mut self) -> (&mut f64, RangeInclusive<f64>) {
        match self.tool {
            ActiveTool::PixelEraser => (&mut self.eraser_width, 2.0..=100.0),
            ActiveTool::Text => (&mut self.width, TEXT_SIZES),
            _ => (&mut self.width, 1.0..=24.0),
        }
    }

    /// One step of the `[` and `]` keys.
    pub fn resize_tool(&mut self, direction: f64) {
        let (size, limits) = self.tool_size();
        let step = (*size * 0.2).round().max(1.0);
        *size = (*size + direction * step).clamp(*limits.start(), *limits.end());
        self.restyle.size = true;
    }

    fn settings(&self) -> Settings {
        let mut inks = self.inks.clone();
        inks[self.ink] = (self.color.clone(), self.width);
        let [(color, width), pencil, highlighter, text] = inks;
        Settings {
            lang: self.lang,
            color,
            width,
            pencil,
            highlighter,
            text,
            font: self.font.clone(),
            eraser_width: self.eraser_width,
            pixel_eraser: self.last_eraser == ActiveTool::PixelEraser,
            follow_text: self.follow_text,
            smoothing: self.smoothing,
            pressure: self.pressure,
            dark: self.dark,
        }
    }

    pub(super) fn load_settings(&mut self) {
        let saved = self
            .store
            .as_ref()
            .ok()
            .and_then(|st| st.get_meta("settings").ok()?);
        // Unreadable settings are no reason to bother the user: start from the defaults.
        let s: Settings = saved
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_else(|| Settings {
                lang: system_language(),
                ..Settings::default()
            });
        self.lang = s.lang;
        self.set_color(&s.color);
        self.width = s.width.clamp(1.0, 24.0);
        let pen = (self.color.clone(), self.width);
        let ink = |(color, width): (String, f64)| (color, width.clamp(1.0, 24.0));
        let text = (s.text.0, s.text.1.clamp(1.0, 200.0));
        self.inks = [pen, ink(s.pencil), ink(s.highlighter), text];
        self.ink = 0;
        self.font = s.font;
        self.eraser_width = s.eraser_width.clamp(2.0, 100.0);
        if s.pixel_eraser {
            self.last_eraser = ActiveTool::PixelEraser;
        }
        self.follow_text = s.follow_text;
        self.smoothing = s.smoothing;
        self.pressure = s.pressure;
        self.dark = s.dark;
        self.saved_settings = self.settings();
    }

    /// Call when no button is down, so dragging a slider does not write every step.
    pub fn save_settings(&mut self) {
        let now = self.settings();
        if now == self.saved_settings {
            return;
        }
        if let (Ok(st), Ok(json)) = (&self.store, serde_json::to_string(&now)) {
            let _ = st.set_meta("settings", &json);
        }
        self.saved_settings = now;
    }

    pub fn set_color(&mut self, hex: &str) {
        if let Some(norm) = freeink_core::normalize_hex(hex) {
            self.color = norm.clone();
            if let Ok(hsv) = hex_to_hsv(&norm, self.color_picker.h as f64) {
                self.color_picker.h = hsv.h as f32;
                self.color_picker.s = hsv.s as f32;
                self.color_picker.v = hsv.v as f32;
            }
            self.color_picker.hex_input = norm;
        }
    }

    pub fn sync_picker_hex(&mut self) {
        let hex = hsv_to_hex(
            self.color_picker.h as f64,
            self.color_picker.s as f64,
            self.color_picker.v as f64,
        );
        self.color = hex.clone();
        self.color_picker.hex_input = hex;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::app;
    use freeink_io::IoError;

    #[test]
    fn each_tool_keeps_its_own_color_and_width() {
        let mut app = app();
        let mut pick = |tool, set: Option<(&str, f64)>| {
            app.tool = tool;
            app.use_tool_ink();
            let was = (app.color.clone(), app.width);
            if let Some((color, width)) = set {
                app.set_color(color);
                app.width = width;
            }
            was
        };
        let red = || ("#ff0000".to_string(), 5.0);
        pick(ActiveTool::Pen, Some(("#ff0000", 5.0)));
        let first = pick(ActiveTool::Highlighter, Some(("#00ff00", 7.0)));
        assert_eq!(first, (PALETTE[2].to_string(), 4.0));
        assert_eq!(pick(ActiveTool::Lasso, None), ("#00ff00".to_string(), 7.0));
        assert_eq!(pick(ActiveTool::Shape, None), red());
        assert_eq!(pick(ActiveTool::Text, None).1, 22.0, "letter size");
        assert_eq!(pick(ActiveTool::Pen, None), red());

        // Also after a restart, whichever tool was in use.
        pick(ActiveTool::Highlighter, None);
        app.save_settings();
        app.load_settings();
        app.tool = ActiveTool::Pen;
        app.use_tool_ink();
        assert_eq!((app.color.clone(), app.width), red());
        app.tool = ActiveTool::Highlighter;
        app.use_tool_ink();
        assert_eq!(app.width, 7.0);
    }

    #[test]
    fn settings_are_remembered() {
        let mut app = app();
        app.lang = Language::Vi;
        app.set_color("#db464c");
        app.width = 7.0;
        app.font = "Georgia".into();
        app.pressure = false;
        app.follow_text = false;
        app.dark = Some(false);
        app.last_eraser = ActiveTool::PixelEraser;
        app.save_settings();
        let app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), Vec::new());
        assert_eq!((app.lang, app.width), (Language::Vi, 7.0));
        assert_eq!(app.font, "Georgia");
        assert_eq!(app.color, "#db464c");
        assert!(!app.follow_text && !app.pressure && app.last_eraser == ActiveTool::PixelEraser);
        assert_eq!(app.dark, Some(false));

        // Unreadable settings fall back to the defaults.
        app.store
            .as_ref()
            .unwrap()
            .set_meta("settings", "{oops")
            .unwrap();
        let app = FreeInkApp::with_store(app.store.map_err(IoError::Invalid), Vec::new());
        assert_eq!((app.lang, app.width), (Language::En, 3.0));
    }
}
