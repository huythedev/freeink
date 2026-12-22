use crate::IoError;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use freeink_core::{
    fitted_image, parse_backup, validate_page, LibraryBackupEnvelope, Note, SingleNoteEnvelope,
    ValidatedBackup,
};
use image::imageops::FilterType;
use image::{ColorType, ImageFormat, ImageReader};
use serde::Serialize;
use std::fs;
use std::io::{Cursor, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

const MAX_IMAGE_BYTES: u64 = 75 * 1024 * 1024;
const MAX_NOTE_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 100_000_000;

#[derive(Debug, Clone)]
pub struct ImportedImage {
    pub data_url: String,
    pub w: u32,
    pub h: u32,
}

/// 1:1 port of `sanitizeFileName` in `desktop-files.js`.
pub fn sanitize_file_name(name: &str, fallback: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let cleaned: String = base
        .chars()
        .map(|c| {
            if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
                || (c as u32) < 0x20
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches('.').trim();
    let limited: String = trimmed.chars().take(120).collect();
    if limited.is_empty() {
        fallback.to_string()
    } else {
        limited
    }
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), IoError> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_name = format!(
        "{}.freeink-{stamp}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file")
    );
    let tmp = path.with_file_name(tmp_name);
    // Reach the disk before the rename, or a power cut could leave an empty file.
    let written = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()
    });
    if let Err(err) = written {
        let _ = fs::remove_file(&tmp);
        return Err(err.into());
    }
    if let Err(_rename_err) = fs::rename(&tmp, path) {
        // Another program holds the file open. Writing in place empties it first, so check that
        // it can be written, and keep the complete copy if that fails halfway.
        if let Err(err) = fs::OpenOptions::new().write(true).open(path) {
            let _ = fs::remove_file(&tmp);
            return Err(err.into());
        }
        fs::write(path, bytes)?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

/// Write a `.freeink` file, but only one that opens again.
fn write_notes(path: &Path, notes: &[Note], envelope: &impl Serialize) -> Result<(), IoError> {
    for page in notes.iter().flat_map(|n| &n.pages) {
        validate_page(&serde_json::to_value(page)?)?;
    }
    let bytes = serde_json::to_vec(envelope)?;
    if bytes.len() as u64 > MAX_NOTE_BYTES {
        return Err(IoError::Invalid(
            "FreeInk files must be smaller than 1 GB".into(),
        ));
    }
    write_atomic(path, &bytes)
}

pub fn save_note_file(path: &Path, note: &Note) -> Result<(), IoError> {
    let envelope = SingleNoteEnvelope {
        app: "FreeInk".into(),
        version: 2,
        exported: iso_timestamp(),
        note: note.clone(),
    };
    write_notes(path, std::slice::from_ref(note), &envelope)
}

pub fn save_library_backup(path: &Path, notes: &[Note]) -> Result<(), IoError> {
    let envelope = LibraryBackupEnvelope {
        app: "FreeInk".into(),
        version: 2,
        kind: "library-backup".into(),
        exported: iso_timestamp(),
        notes: notes.to_vec(),
    };
    write_notes(path, notes, &envelope)
}

pub fn load_freeink_file(path: &Path) -> Result<ValidatedBackup, IoError> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_NOTE_BYTES {
        return Err(IoError::Invalid(
            "FreeInk files must be smaller than 1 GB".into(),
        ));
    }
    let mut backup = parse_backup(&fs::read_to_string(path)?)?;
    let notes = match &mut backup {
        ValidatedBackup::Note(note) => std::slice::from_mut(note),
        ValidatedBackup::LibraryBackup(notes) => notes.as_mut_slice(),
    };
    for note in notes {
        note.ensure_item_ids(|| Uuid::new_v4().to_string());
    }
    Ok(backup)
}

pub fn import_image_file(path: &Path) -> Result<ImportedImage, IoError> {
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
        return Err(IoError::Invalid("File too large (75 MB limit)".into()));
    }
    let raw = fs::read(path)?;
    let reader = ImageReader::new(Cursor::new(&raw))
        .with_guessed_format()
        .map_err(|e| IoError::Image(e.to_string()))?;
    let format = reader.format();
    let (ow, oh) = reader
        .into_dimensions()
        .map_err(|e| IoError::Image(e.to_string()))?;
    if (ow as u64) * (oh as u64) > MAX_IMAGE_PIXELS {
        return Err(IoError::Invalid(
            "Image exceeds the 100-megapixel import limit".into(),
        ));
    }
    let img = image::load_from_memory(&raw).map_err(|e| IoError::Image(e.to_string()))?;
    embed_image(img, format == Some(ImageFormat::Jpeg))
}

/// Import raw pixels, such as a screenshot from the clipboard.
pub fn import_image_rgba(w: usize, h: usize, rgba: Vec<u8>) -> Result<ImportedImage, IoError> {
    if w as u64 * h as u64 > MAX_IMAGE_PIXELS {
        return Err(IoError::Invalid(
            "Image exceeds the 100-megapixel import limit".into(),
        ));
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or_else(|| IoError::Image("Invalid image data".into()))?;
    embed_image(img.into(), false)
}

fn embed_image(img: image::DynamicImage, jpeg: bool) -> Result<ImportedImage, IoError> {
    let (tw, th) = fitted_image(img.width() as f64, img.height() as f64)?;
    let resized = if tw != img.width() || th != img.height() {
        img.resize_exact(tw, th, FilterType::Lanczos3)
    } else {
        img
    };

    let mut out = Cursor::new(Vec::new());
    let mime = if jpeg {
        resized
            .to_rgb8()
            .write_to(&mut out, ImageFormat::Jpeg)
            .map_err(|e| IoError::Image(e.to_string()))?;
        "image/jpeg"
    } else {
        let rgba = resized.to_rgba8();
        image::write_buffer_with_format(
            &mut out,
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            ColorType::Rgba8,
            ImageFormat::Png,
        )
        .map_err(|e| IoError::Image(e.to_string()))?;
        "image/png"
    };
    let encoded = BASE64.encode(out.into_inner());
    Ok(ImportedImage {
        data_url: format!("data:{mime};base64,{encoded}"),
        w: tw,
        h: th,
    })
}

/// Decode an embedded data URL into JPEG bytes for PDF `/DCTDecode` embedding.
pub fn decode_data_url_jpeg(src: &str) -> Result<(Vec<u8>, u32, u32), IoError> {
    let (_header, b64) = src
        .split_once(',')
        .ok_or_else(|| IoError::Invalid("Unsupported embedded image".into()))?;
    let raw = BASE64
        .decode(b64)
        .map_err(|e| IoError::Image(e.to_string()))?;
    let img = image::load_from_memory(&raw).map_err(|e| IoError::Image(e.to_string()))?;
    let (tw, th) = fitted_image(img.width() as f64, img.height() as f64)?;
    let resized = if tw != img.width() || th != img.height() {
        img.resize_exact(tw, th, FilterType::Lanczos3)
    } else {
        img
    };
    // Composite alpha over white for PDF RGB JPEG.
    let rgba = resized.to_rgba8();
    let mut rgb = Vec::with_capacity((tw * th * 3) as usize);
    for px in rgba.pixels() {
        let a = px[3] as u32;
        let inv = 255 - a;
        rgb.push(((px[0] as u32 * a + 255 * inv + 127) / 255) as u8);
        rgb.push(((px[1] as u32 * a + 255 * inv + 127) / 255) as u8);
        rgb.push(((px[2] as u32 * a + 255 * inv + 127) / 255) as u8);
    }
    let mut out = Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, &rgb, tw, th, ColorType::Rgb8, ImageFormat::Jpeg)
        .map_err(|e| IoError::Image(e.to_string()))?;
    Ok((out.into_inner(), tw, th))
}

fn iso_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
