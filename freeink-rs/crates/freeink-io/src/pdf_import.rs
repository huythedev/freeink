//! Imported PDFs keep their original file: pages are shown under the ink, and exported as they
//! were with the ink added on top.

use crate::pdf_parts::{drawing_of, Layout, Moved};
use crate::IoError;
use freeink_core::{Note, Page, PageTemplate, PdfPage, MAX_PAGE_H, PAGE_W};
use freeink_render::pdf_pages::PdfPictures;
use freeink_render::{guarded, pdf_page_infos, PdfPageInfo, PROTECTED};
use lopdf::encryption::DecryptionError;
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, SaveOptions, Stream};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;
use uuid::Uuid;

const MAX_PDF_BYTES: u64 = 300 * 1024 * 1024;

/// `IoError::Password` means that the PDF needs another `password`; most need none.
pub fn import_pdf_file(path: &Path, password: &str) -> Result<Note, IoError> {
    if std::fs::metadata(path)?.len() > MAX_PDF_BYTES {
        return Err(IoError::Invalid("PDF exceeds the 300 MB limit".into()));
    }
    let mut data = Arc::new(std::fs::read(path)?);
    let mut infos = pdf_page_infos(&data);
    if infos.as_ref().is_err_and(|e| e == PROTECTED) {
        data = Arc::new(unlock(&data, password)?);
        infos = pdf_page_infos(&data);
    }
    let infos = infos.map_err(IoError::Pdf)?;
    if infos.is_empty() {
        return Err(IoError::Pdf("This PDF has no pages".into()));
    }
    // Find out now, not after hours of writing on it, whether it can be exported.
    let source = load(&data)?;
    let ids: Vec<ObjectId> = source.page_iter().collect();
    let lost = |(info, &id): (&PdfPageInfo, &ObjectId)| {
        source.get_dictionary(id).is_err() || source.get_page_content(id).len() < info.content / 2
    };
    if ids.len() != infos.len() || infos.iter().zip(&ids).any(lost) {
        return Err(IoError::Pdf(
            "This PDF is damaged. Print it to a new PDF and open that one.".into(),
        ));
    }
    let file = Uuid::new_v4().to_string();
    let mut pages = Vec::with_capacity(infos.len());
    for (i, info) in infos.iter().enumerate() {
        let height = PAGE_W * info.height / info.width;
        if !(1.0..=MAX_PAGE_H).contains(&height) {
            let message = format!("Page {} of this PDF is too long or too wide", i + 1);
            return Err(IoError::Pdf(message));
        }
        let mut page = Page::new(PageTemplate::Blank);
        page.pdf = Some(PdfPage {
            file: file.clone(),
            page: i as u32,
            height,
            parts: Vec::new(),
            data: Some(data.clone()),
        });
        pages.push(page);
    }
    let title = path.file_stem().and_then(|s| s.to_str()).unwrap_or("PDF");
    let mut note = Note::new(Uuid::new_v4().to_string(), title, PageTemplate::Blank, 0);
    note.pages = pages;
    Ok(note)
}

/// The same PDF without its password: the note must open and export without asking for it.
fn unlock(data: &[u8], password: &str) -> Result<Vec<u8>, IoError> {
    if password.is_empty() {
        return Err(IoError::Password);
    }
    let pdf =
        guarded(|| Document::load_mem_with_options(data, LoadOptions::with_password(password)))
            .map_err(IoError::Pdf)?;
    let mut pdf = pdf.map_err(|e| match e {
        lopdf::Error::InvalidPassword
        | lopdf::Error::Decryption(DecryptionError::IncorrectPassword) => IoError::Password,
        e => broken(e),
    })?;
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes)?;
    Ok(bytes)
}

fn load(data: &[u8]) -> Result<Document, IoError> {
    guarded(|| Document::load_mem(data))
        .map_err(IoError::Pdf)?
        .map_err(broken)
}

fn broken(e: lopdf::Error) -> IoError {
    IoError::Pdf(format!("This PDF cannot be exported: {e}"))
}

/// Follow a reference to a dictionary and copy it.
fn dict(doc: &Document, object: Option<&Object>) -> Dictionary {
    let object = object.and_then(|o| doc.dereference(o).ok());
    object
        .and_then(|(_, o)| o.as_dict().ok())
        .cloned()
        .unwrap_or_default()
}

/// A copy of a page with everything it gets from the page tree above it written into it.
fn standalone_page(doc: &Document, id: ObjectId) -> Result<Dictionary, IoError> {
    let mut page = doc.get_dictionary(id).map_err(broken)?.clone();
    let mut above = page.clone();
    // A damaged file may contain a loop.
    for _ in 0..64 {
        above = dict(doc, above.get(b"Parent").ok());
        for key in ["Resources", "MediaBox", "CropBox", "Rotate"] {
            if let (false, Ok(value)) = (page.has(key.as_bytes()), above.get(key.as_bytes())) {
                page.set(key, value.clone());
            }
        }
    }
    Ok(page)
}

fn add_stream(doc: &mut Document, content: &str) -> Object {
    let stream = Stream::new(Dictionary::new(), content.into());
    doc.add_object(stream).into()
}

/// Put the pages of `ink` on top of the original pages they were written on.
/// The originals are copied, never redrawn, so their text, links and images stay as they were.
pub(crate) fn add_original_pages(ink: &[u8], pages: &[Page]) -> Result<Vec<u8>, IoError> {
    guarded(|| merge(ink, pages)).map_err(IoError::Pdf)?
}

fn merge(ink: &[u8], pages: &[Page]) -> Result<Vec<u8>, IoError> {
    let mut out = load(ink)?;
    out.compress();
    let ink_pages: Vec<ObjectId> = out.page_iter().collect();
    let tree = out.catalog().and_then(|c| c.get(b"Pages")?.as_reference());
    let tree = tree.map_err(broken)?;
    let mut sources = BTreeMap::new();
    let mut used = BTreeSet::new();
    let mut kids: Vec<Object> = Vec::with_capacity(pages.len());
    let mut finished = Vec::with_capacity(pages.len());
    let mut drawings_of = BTreeMap::new();
    let mut moved = Moved::new();
    let mut pictures = PdfPictures::default();

    for (page, &ink_page) in pages.iter().zip(&ink_pages) {
        let Some(pdf) = &page.pdf else {
            kids.push(ink_page.into());
            continue;
        };
        let data = pdf.data.as_ref().ok_or_else(|| {
            IoError::Pdf(format!(
                "The PDF behind a page is missing: {}",
                kids.len() + 1
            ))
        })?;
        let key = Arc::as_ptr(data);
        if !sources.contains_key(&key) {
            let mut source = load(data)?;
            source.renumber_objects_with(out.max_id + 1);
            let infos = pdf_page_infos(data).map_err(IoError::Pdf)?;
            let ids: Vec<ObjectId> = source.page_iter().collect();
            if sources.is_empty() {
                // Bookmarks, link targets, form fields and layers of the first PDF.
                let from = source.catalog().map_err(broken)?.clone();
                let to = out.catalog_mut().map_err(broken)?;
                for key in [
                    "Outlines",
                    "Names",
                    "Dests",
                    "AcroForm",
                    "OCProperties",
                    "Lang",
                ] {
                    if let Ok(value) = from.get(key.as_bytes()) {
                        to.set(key, value.clone());
                    }
                }
                if let Ok(info) = source.trailer.get(b"Info") {
                    out.trailer.set("Info", info.clone());
                }
            }
            out.max_id = out.max_id.max(source.max_id);
            out.objects.extend(source.objects);
            sources.insert(key, (ids, infos));
        }
        let (ids, infos) = &sources[&key];
        let i = pdf.page as usize;
        let (Some(&id), Some(info)) = (ids.get(i), infos.get(i)) else {
            return Err(IoError::Pdf(
                "This PDF has fewer pages than the note".into(),
            ));
        };
        let mut original = standalone_page(&out, id)?;
        original.set("Parent", tree);
        if let Some(layout) = Layout::new(pdf, info) {
            let drawing = match drawings_of.get(&id) {
                Some(drawing) => *drawing,
                None => *drawings_of
                    .entry(id)
                    .or_insert(drawing_of(&mut out, id, &original)?),
            };
            let content = layout.content("FreeInkPage", &mut pictures);
            original.set("Contents", add_stream(&mut out, &content));
            let drawing = Dictionary::from_iter([("FreeInkPage", drawing.into())]);
            original.set(
                "Resources",
                Dictionary::from_iter([("XObject", drawing.into())]),
            );
            let there = original.get(b"Annots").and_then(|a| out.dereference(a));
            let there = there.and_then(|(_, a)| a.as_array().cloned());
            let there = layout.annotations(&mut out, there.unwrap_or_default(), &mut moved);
            original.set("Annots", there);
            original.remove(b"StructParents"); // the marks for it are in the drawing now
        }

        if !page.items.is_empty() {
            let ink = out.get_dictionary(ink_page).map_err(broken)?.clone();
            let content = ink.get(b"Contents").and_then(Object::as_reference);
            let content = content.map_err(broken)?;
            let scale = info.width / PAGE_W;
            let matrix = info.to_pdf.iter().enumerate().map(|(n, v)| {
                let v = if n < 4 { v * scale } else { *v };
                Object::Real(v)
            });
            let drawing = out.get_object_mut(content).and_then(Object::as_stream_mut);
            let form = &mut drawing.map_err(broken)?.dict;
            form.set("Type", "XObject");
            form.set("Subtype", "Form");
            let size = [0.0, 0.0, PAGE_W, page.height()];
            form.set("BBox", size.map(Object::Real).to_vec());
            form.set("Matrix", matrix.collect::<Vec<_>>());
            form.set("Resources", ink.get(b"Resources").map_err(broken)?.clone());

            let mut resources = dict(&out, original.get(b"Resources").ok());
            let mut drawings = dict(&out, resources.get(b"XObject").ok());
            // An earlier export has the ink of that time under this name.
            let mut name = String::from("FreeInkInk");
            while drawings.has(name.as_bytes()) {
                name.push('_');
            }
            drawings.set(name.as_bytes(), content);
            resources.set("XObject", drawings);
            original.set("Resources", resources);

            let old = original.get(b"Contents").ok().cloned();
            let old = old.and_then(|o| {
                let (id, object) = out.dereference(&o).ok()?;
                Some(match (object, id) {
                    (Object::Array(parts), _) => parts.clone(),
                    (_, Some(id)) => vec![id.into()],
                    _ => vec![],
                })
            });
            // The original must not change how the ink is drawn: save its state around it.
            let mut contents = vec![add_stream(&mut out, "q\n")];
            contents.extend(old.unwrap_or_default());
            contents.push(add_stream(&mut out, &format!("\nQ q /{name} Do Q\n")));
            original.set("Contents", contents);
        }
        // Links point at the original page, so the first copy keeps its number.
        let id = if used.insert(id) {
            id
        } else {
            out.new_object_id()
        };
        finished.push((id, original.into()));
        kids.push(id.into());
    }
    // Only now: a page that is there twice must not get the ink of its first copy.
    out.objects.extend(finished);

    // Pages left out must not stay hidden in the file through links or bookmarks.
    for (ids, _) in sources.values() {
        for id in ids.iter().filter(|id| !used.contains(id)) {
            out.objects.insert(*id, Object::Null);
        }
    }
    let tree = out.get_dictionary_mut(tree).map_err(broken)?;
    tree.set("Count", kids.len() as i64);
    tree.set("Kids", kids);
    out.prune_objects();
    out.version = "1.7".into();
    let options = SaveOptions::builder()
        .use_object_streams(true)
        .use_xref_streams(true)
        .build();
    let mut bytes = Vec::new();
    out.save_with_options(&mut bytes, options)?;
    Ok(bytes)
}
