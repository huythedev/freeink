//! The export window: PDF, images and `.freeink` files.

use freeink_core::{parse_page_range, tr_message, Page};
use freeink_io::{create_vector_pdf, write_atomic, PdfExportOptions};
use freeink_render::{render_page_export, ExportBackground, ExportImageFormat};
use std::path::PathBuf;

use super::{doc_stem, FreeInkApp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTab {
    Pdf,
    Image,
    FreeInk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfScope {
    All,
    Current,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageScope {
    Current,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FreeInkScope {
    Current,
    AllNotes,
}

pub struct ExportModalState {
    pub open: bool,
    pub tab: ExportTab,
    pub filename: String,
    pub pdf_scope: PdfScope,
    pub pdf_range: String,
    pub pdf_range_error: String,
    pub pdf_include_bg: bool,
    pub img_scope: ImageScope,
    pub img_format: ExportImageFormat,
    pub img_scale: f32,
    pub img_bg: ExportBackground,
    pub freeink_scope: FreeInkScope,
}

impl FreeInkApp {
    pub fn open_export_modal(&mut self) {
        self.commit_text_edit();
        let total = self.current_note().pages.len();
        self.export_modal.filename = doc_stem(&self.current_note().title);
        self.export_modal.pdf_range = if total > 1 {
            format!("1-{total}")
        } else {
            "1".into()
        };
        self.export_modal.pdf_range_error.clear();
        if total == 1 {
            self.export_modal.img_scope = ImageScope::Current;
        }
        self.export_modal.open = true;
    }

    pub fn run_export_modal(&mut self) {
        let note = self.current_note().clone();
        let total = note.pages.len();
        let stem = doc_stem(&self.export_modal.filename);

        match self.export_modal.tab {
            ExportTab::Pdf => {
                let indices = match self.export_modal.pdf_scope {
                    PdfScope::All => (0..total).collect(),
                    PdfScope::Current => vec![self.current_page_idx.min(total - 1)],
                    PdfScope::Custom => match parse_page_range(&self.export_modal.pdf_range, total)
                    {
                        Ok(v) => v,
                        Err(e) => {
                            self.export_modal.pdf_range_error =
                                tr_message(self.lang, &e.to_string());
                            return;
                        }
                    },
                };
                let pages: Vec<Page> = indices.into_iter().map(|i| note.pages[i].clone()).collect();
                let include_bg = self.export_modal.pdf_include_bg;
                let Some(path) = rfd::FileDialog::new()
                    .set_file_name(format!("{stem}.pdf"))
                    .add_filter(self.t("PDF Document"), &["pdf"])
                    .save_file()
                else {
                    return;
                };
                match create_vector_pdf(
                    &pages,
                    self.resources.text.get_mut(),
                    PdfExportOptions {
                        include_background: include_bg,
                    },
                )
                .and_then(|bytes| write_atomic(&path, &bytes))
                {
                    Ok(()) => {
                        let name = path
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("export.pdf");
                        self.export_modal.open = false;
                        self.show_toast(
                            self.tf("Exported \"{file}\"", "file", name),
                            Some(path.clone()),
                            Some(path),
                        );
                    }
                    Err(e) => self.show_toast(e.to_string(), None, None),
                }
            }
            ExportTab::Image => {
                let fmt = self.export_modal.img_format;
                let ext = if fmt == ExportImageFormat::Jpeg {
                    "jpg"
                } else {
                    "png"
                };
                let scale = self.export_modal.img_scale;
                let bg = self.export_modal.img_bg;
                let indices: Vec<usize> =
                    if total > 1 && self.export_modal.img_scope == ImageScope::All {
                        (0..total).collect()
                    } else {
                        vec![self.current_page_idx.min(total - 1)]
                    };
                if indices.len() == 1 {
                    let i = indices[0];
                    let default_name = if total > 1 {
                        format!("{stem} - {} {}.{ext}", self.t("page"), i + 1)
                    } else {
                        format!("{stem}.{ext}")
                    };
                    let Some(path) = rfd::FileDialog::new()
                        .set_file_name(&default_name)
                        .add_filter(
                            self.t(if fmt == ExportImageFormat::Jpeg {
                                "JPEG Image"
                            } else {
                                "PNG Image"
                            }),
                            &[ext],
                        )
                        .save_file()
                    else {
                        return;
                    };
                    match render_page_export(&note.pages[i], scale, bg, fmt, &mut self.resources)
                        .and_then(|b| write_atomic(&path, &b).map_err(|e| e.to_string()))
                    {
                        Ok(()) => {
                            let name = path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .unwrap_or("page.png");
                            self.export_modal.open = false;
                            self.show_toast(
                                self.tf("Exported \"{file}\"", "file", name),
                                Some(path.clone()),
                                Some(path),
                            );
                        }
                        Err(e) => self.show_toast(e, None, None),
                    }
                } else {
                    let Some(dir) = rfd::FileDialog::new().pick_folder() else {
                        return;
                    };
                    let mut first: Option<PathBuf> = None;
                    for i in &indices {
                        let target =
                            dir.join(format!("{stem} - {} {}.{ext}", self.t("page"), i + 1));
                        match render_page_export(
                            &note.pages[*i],
                            scale,
                            bg,
                            fmt,
                            &mut self.resources,
                        )
                        .and_then(|b| write_atomic(&target, &b).map_err(|e| e.to_string()))
                        {
                            Ok(()) => {
                                if first.is_none() {
                                    first = Some(target);
                                }
                            }
                            Err(e) => {
                                self.show_toast(e, None, None);
                                return;
                            }
                        }
                    }
                    self.export_modal.open = false;
                    self.show_toast(
                        self.tf("Exported {count} images", "count", indices.len()),
                        first,
                        None,
                    );
                }
            }
            ExportTab::FreeInk => {
                self.export_modal.open = false;
                if self.export_modal.freeink_scope == FreeInkScope::AllNotes {
                    self.backup_all_notes();
                } else {
                    self.save_as_freeink(true);
                }
            }
        }
    }

    pub fn copy_current_page_image(&mut self) {
        let page = self.current_page().clone();
        let scale = self.export_modal.img_scale;
        let bg = self.export_modal.img_bg;
        match render_page_export(
            &page,
            scale,
            bg,
            ExportImageFormat::Png,
            &mut self.resources,
        ) {
            Ok(bytes) => {
                if let Ok(img) = image::load_from_memory(&bytes) {
                    let rgba = img.to_rgba8();
                    let data = arboard::ImageData {
                        width: rgba.width() as usize,
                        height: rgba.height() as usize,
                        bytes: std::borrow::Cow::Owned(rgba.into_raw()),
                    };
                    if let Ok(mut cb) = arboard::Clipboard::new() {
                        if cb.set_image(data).is_ok() {
                            self.show_toast(self.t("Page copied to clipboard"), None, None);
                            return;
                        }
                    }
                }
                self.show_toast("Clipboard copy failed", None, None);
            }
            Err(e) => self.show_toast(e, None, None),
        }
    }
}
