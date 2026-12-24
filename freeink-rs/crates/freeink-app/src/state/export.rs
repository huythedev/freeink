//! The export window: PDF, images and `.freeink` files.

use freeink_core::{parse_page_range, tr_message, Page};
use freeink_io::{create_vector_pdf, write_atomic, PdfExportOptions};
use freeink_render::{render_page_export, ExportBackground, ExportImageFormat, RenderResources};
use std::path::{Path, PathBuf};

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

/// A file for each page, with names that are still free: the system does not ask before
/// something in a chosen folder is replaced.
fn image_files(dir: &Path, stem: &str, page: &str, ext: &str, count: usize) -> Vec<PathBuf> {
    let mut round = 1;
    loop {
        let mark = match round {
            1 => String::new(),
            _ => format!(" ({round})"),
        };
        let name = |i| dir.join(format!("{stem}{mark} - {page} {i}.{ext}"));
        let files: Vec<_> = (1..=count).map(name).collect();
        if !files.iter().any(|file| file.exists()) {
            return files;
        }
        round += 1;
    }
}

/// Write each page to its file, many at the same time.
fn export_images(
    pages: &[Page],
    files: &[PathBuf],
    scale: f32,
    background: ExportBackground,
    format: ExportImageFormat,
) -> Result<(), String> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = pages.len().div_ceil(threads).max(1);
    let export = |pages: &[Page], files: &[PathBuf]| {
        let mut resources = RenderResources::new();
        pages.iter().zip(files).try_for_each(|(page, file)| {
            let bytes = render_page_export(page, scale, background, format, &mut resources)?;
            write_atomic(file, &bytes).map_err(|e| e.to_string())
        })
    };
    std::thread::scope(|scope| {
        let parts = pages.chunks(share).zip(files.chunks(share));
        let jobs: Vec<_> = parts
            .map(|(pages, files)| scope.spawn(move || export(pages, files)))
            .collect();
        // Wait for all of them, also after an error.
        jobs.into_iter()
            .map(|job| job.join())
            .map(|end| end.unwrap_or_else(|_| Err("Could not draw the page".into())))
            .fold(Ok(()), Result::and)
    })
}

impl FreeInkApp {
    pub fn open_export_modal(&mut self) {
        if self.refuse_for_word() {
            return;
        }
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
                if total == 1 || self.export_modal.img_scope == ImageScope::Current {
                    let i = self.current_page_idx.min(total - 1);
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
                    let files = image_files(&dir, &stem, &self.t("page"), ext, total);
                    let first = files.first().cloned();
                    match export_images(&note.pages, &files, scale, bg, fmt) {
                        Ok(()) => {
                            self.export_modal.open = false;
                            let message = self.tf("Exported {count} images", "count", total);
                            self.show_toast(message, first, None);
                        }
                        Err(e) => self.show_toast(e, None, None),
                    }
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use freeink_core::PageTemplate;

    #[test]
    fn every_page_becomes_a_picture_and_nothing_is_replaced() {
        let dir = std::env::temp_dir().join(format!("freeink-images-{}", super::super::new_id()));
        std::fs::create_dir(&dir).unwrap();
        let mut pages = vec![Page::new(PageTemplate::Blank); 40];
        pages[31].template = PageTemplate::Dark;
        let export = || {
            let files = image_files(&dir, "Bài 1", "trang", "png", pages.len());
            let (paper, png) = (ExportBackground::Paper, ExportImageFormat::Png);
            export_images(&pages, &files, 0.5, paper, png).unwrap();
            files
        };
        let files = export();
        assert_eq!(files[31], dir.join("Bài 1 - trang 32.png"));
        for (i, file) in files.iter().enumerate() {
            let corner = image::open(file).unwrap().to_rgb8().get_pixel(5, 5).0;
            assert_eq!(corner != [255; 3], i == 31, "page {i}");
        }
        assert_eq!(export()[0], dir.join("Bài 1 (2) - trang 1.png"));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 80);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
