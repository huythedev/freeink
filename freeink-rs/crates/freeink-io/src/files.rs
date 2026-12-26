use crate::IoError;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use freeink_core::{
    check_files, fitted_image, parse_backup, validate_page, Note, ValidatedBackup, WordFile,
};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{ColorType, ImageDecoder, ImageFormat, ImageReader};
use rayon::prelude::*;
use serde::Serialize;
use serde_json::value::{to_raw_value, RawValue};
use std::collections::BTreeMap;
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

/// A title as a file name that Windows and Mac accept. The caller adds the ending.
pub fn sanitize_file_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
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
    // Windows keeps these for devices, also with an ending.
    let device = limited.split('.').next().unwrap_or("").trim_end();
    let device = device.to_ascii_uppercase();
    let numbered = device.len() == 4
        && (device.starts_with("COM") || device.starts_with("LPT"))
        && device.ends_with(|c: char| c.is_ascii_digit());
    if limited.is_empty() {
        fallback.to_string()
    } else if numbered || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) {
        format!("_{limited}")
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

fn files_as_text(notes: &[Note]) -> BTreeMap<String, String> {
    let files = notes.iter().flat_map(Note::files);
    files
        .map(|(id, data)| (id, BASE64.encode(&*data)))
        .collect()
}

/// A note whose pages have already been serialized and validated once.
#[derive(Serialize)]
struct CheckedNote<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: &'a Option<String>,
    title: &'a str,
    created: i64,
    modified: i64,
    pages: Vec<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    word: &'a Option<WordFile>,
}

#[derive(Serialize)]
struct CheckedSingleNoteEnvelope<'a> {
    app: &'static str,
    version: u32,
    exported: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pdfs: BTreeMap<String, String>,
    note: CheckedNote<'a>,
}

#[derive(Serialize)]
struct CheckedLibraryBackupEnvelope<'a> {
    app: &'static str,
    version: u32,
    kind: &'static str,
    exported: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pdfs: BTreeMap<String, String>,
    notes: Vec<CheckedNote<'a>>,
}

/// Serialize and validate each page once on all cores so saving does not serialize twice.
fn checked_note(note: &Note) -> Result<CheckedNote<'_>, IoError> {
    check_files(note)?;
    let pages = note
        .pages
        .par_iter()
        .map(|page| {
            let raw = to_raw_value(page)?;
            validate_page(raw.get())?;
            Ok(raw)
        })
        .collect::<Result<Vec<_>, IoError>>()?;
    Ok(CheckedNote {
        id: &note.id,
        title: &note.title,
        created: note.created,
        modified: note.modified,
        pages,
        word: &note.word,
    })
}

/// Whether the note would open again from a file.
fn check_note(note: &Note) -> Result<(), IoError> {
    checked_note(note).map(|_| ())
}

/// The notes that would open again from a file, and how many would not: one of those must not stop
/// the others. It is an error if there is no good one.
pub(crate) fn good_notes(
    notes: impl Iterator<Item = Result<Note, IoError>>,
) -> Result<(Vec<Note>, usize), IoError> {
    let mut good = Vec::new();
    let mut left_out = 0;
    let mut problem = IoError::Invalid("Backup contains no notes".into());
    for note in notes {
        match note.and_then(|note| check_note(&note).map(|()| note)) {
            Ok(note) => good.push(note),
            Err(e) => (left_out, problem) = (left_out + 1, e),
        }
    }
    if good.is_empty() {
        return Err(problem);
    }
    Ok((good, left_out))
}

fn write_file(path: &Path, envelope: &impl Serialize) -> Result<(), IoError> {
    let bytes = serde_json::to_vec(envelope)?;
    if bytes.len() as u64 > MAX_NOTE_BYTES {
        return Err(IoError::Invalid(
            "FreeInk files must be smaller than 1 GB".into(),
        ));
    }
    write_atomic(path, &bytes)
}

/// Write a `.freeink` file, but only one that opens again.
pub fn save_note_file(path: &Path, note: &Note) -> Result<(), IoError> {
    let checked = checked_note(note)?;
    let envelope = CheckedSingleNoteEnvelope {
        app: "FreeInk",
        version: 2,
        exported: iso_timestamp(),
        pdfs: files_as_text(std::slice::from_ref(note)),
        note: checked,
    };
    write_file(path, &envelope)
}

/// Write the notes that open again into one file. Returns how many had to be left out.
pub fn save_library_backup(path: &Path, notes: &[Note]) -> Result<usize, IoError> {
    let mut good_refs = Vec::new();
    let mut checked = Vec::new();
    let mut left_out = 0;
    let mut problem = IoError::Invalid("Backup contains no notes".into());
    for note in notes {
        match checked_note(note) {
            Ok(c) => {
                good_refs.push(note);
                checked.push(c);
            }
            Err(e) => (left_out, problem) = (left_out + 1, e),
        }
    }
    if checked.is_empty() {
        return Err(problem);
    }
    let pdfs: BTreeMap<String, String> = good_refs
        .iter()
        .flat_map(|n| n.files())
        .map(|(id, data)| (id, BASE64.encode(&*data)))
        .collect();
    let envelope = CheckedLibraryBackupEnvelope {
        app: "FreeInk",
        version: 2,
        kind: "library-backup",
        exported: iso_timestamp(),
        pdfs,
        notes: checked,
    };
    write_file(path, &envelope)?;
    Ok(left_out)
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
    import_image(&fs::read(path)?)
}

pub(crate) fn import_image(raw: &[u8]) -> Result<ImportedImage, IoError> {
    let reader = ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|e| IoError::Image(e.to_string()))?;
    let format = reader.format();
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| IoError::Image(e.to_string()))?;
    let (ow, oh) = decoder.dimensions();
    if (ow as u64) * (oh as u64) > MAX_IMAGE_PIXELS {
        return Err(IoError::Invalid(
            "Image exceeds the 100-megapixel import limit".into(),
        ));
    }
    let jpeg = format == Some(ImageFormat::Jpeg);
    // Phones store photos sideways, with a note on how to turn them.
    let turn = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img =
        image::DynamicImage::from_decoder(decoder).map_err(|e| IoError::Image(e.to_string()))?;
    img.apply_orientation(turn);
    if jpeg && turn == Orientation::NoTransforms && fitted_image(ow.into(), oh.into())? == (ow, oh)
    {
        // Keep the photo as it is: compressing it again loses quality.
        return Ok(ImportedImage {
            data_url: format!("data:image/jpeg;base64,{}", BASE64.encode(raw)),
            w: ow,
            h: oh,
        });
    }
    embed_image(img, jpeg)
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
        JpegEncoder::new_with_quality(&mut out, 92)
            .encode_image(&resized.to_rgb8())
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

fn iso_timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}
