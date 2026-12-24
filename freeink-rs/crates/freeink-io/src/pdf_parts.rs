//! Export of a PDF page with room in it: the original page is drawn once for each of its parts,
//! moved and clipped, so its text and drawings stay what they are.

use crate::IoError;
use freeink_core::room::PdfPart;
use freeink_core::{PdfPage, PAGE_W};
use freeink_render::pdf_pages::{PdfPageInfo, PdfPictures};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::BTreeMap;
use std::fmt::Write;

/// Links and form fields as they were in the original, and whether they are on a page yet.
// shortcut: a copy of the page without room shares them, so its links move, too. Give it its own
// when someone needs that.
pub(crate) type Moved = BTreeMap<ObjectId, (Dictionary, bool)>;

/// As in PDF: a point is a row in front of it.
type Matrix = [f64; 6];

const PLACES: [&[u8]; 6] = [b"Rect", b"QuadPoints", b"Vertices", b"L", b"CL", b"InkList"];

fn then(a: Matrix, b: Matrix) -> Matrix {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn back([a, b, c, d, e, f]: Matrix) -> Matrix {
    let det = a * d - b * c;
    let (e, f) = ((c * f - d * e) / det, (b * e - a * f) / det);
    [d / det, -b / det, -c / det, a / det, e, f]
}

fn apply(m: Matrix, x: f64, y: f64) -> (f64, f64) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// The parts of one page of a note.
pub(crate) struct Layout<'a> {
    pdf: &'a PdfPage,
    /// From the page of the note to the coordinates of the PDF.
    to_pdf: Matrix,
}

impl<'a> Layout<'a> {
    /// `None` for a page that is shown as it is.
    pub(crate) fn new(pdf: &'a PdfPage, info: &PdfPageInfo) -> Option<Self> {
        let scale = info.width / PAGE_W;
        let [a, b, c, d, e, f] = info.to_pdf;
        let to_pdf = [a * scale, b * scale, c * scale, d * scale, e, f];
        (!pdf.parts.is_empty()).then_some(Self { pdf, to_pdf })
    }

    /// The commands that draw the parts of the original page, which is the object `name`.
    pub(crate) fn content(&self, name: &str, pictures: &mut PdfPictures) -> String {
        let rows = pictures.rows(self.pdf);
        let mut content = String::new();
        for part in &self.pdf.parts {
            // Most room is white. Not to draw it keeps hidden text out of it.
            if part.stretched() && rows.is_some_and(|rows| rows.is_white(part)) {
                continue;
            }
            let PdfPart {
                left,
                right,
                top,
                at,
                to,
                ..
            } = *part;
            // A stretched row is half a unit high, as it was found.
            let grow = if part.stretched() {
                (to - at) * 2.0
            } else {
                1.0
            };
            let shift = [1.0, 0.0, 0.0, grow, 0.0, at - top * grow];
            let [a, b, c, d, e, f] = then(then(back(self.to_pdf), shift), self.to_pdf);
            content.push_str("q ");
            for (x, y, step) in [
                (left, at, 'm'),
                (right, at, 'l'),
                (right, to, 'l'),
                (left, to, 'l'),
            ] {
                let (x, y) = apply(self.to_pdf, x, y);
                let _ = write!(content, "{x:.4} {y:.4} {step} ");
            }
            let _ = writeln!(
                content,
                "h W n {a:.6} {b:.6} {c:.6} {d:.6} {e:.4} {f:.4} cm /{name} Do Q"
            );
        }
        content
    }

    /// Moves the links and form fields of the original page to where their part is. Returns those
    /// that are on this page.
    pub(crate) fn annotations(
        &self,
        doc: &mut Document,
        annotations: Vec<Object>,
        moved: &mut Moved,
    ) -> Vec<Object> {
        let place = back(self.to_pdf);
        let mut here = Vec::new();
        for object in annotations {
            let Ok((id, Object::Dictionary(annotation))) = doc.dereference(&object) else {
                continue;
            };
            let mut annotation = annotation.clone();
            if let Some(id) = id {
                let first = moved.entry(id).or_insert_with(|| (annotation, false));
                annotation = first.0.clone();
            }
            let rect = annotation.get(b"Rect").and_then(Object::as_array).ok();
            let rect: Vec<f64> = rect.into_iter().flatten().filter_map(number).collect();
            let [x1, y1, x2, y2] = rect[..] else {
                continue;
            };
            let (x, y) = apply(place, (x1 + x2) / 2.0, (y1 + y2) / 2.0);
            let holds =
                |p: &&PdfPart| (p.left..p.right).contains(&x) && (p.top..p.bottom).contains(&y);
            let Some(part) = self.pdf.parts.iter().find(holds) else {
                continue;
            };
            let down = part.at - part.top;
            if down != 0.0 {
                let by = (self.to_pdf[2] * down, self.to_pdf[3] * down);
                for key in PLACES {
                    if let Ok(places) = annotation.get_mut(key) {
                        shift(places, by);
                    }
                }
            }
            annotation.remove(b"P");
            // The first one keeps its number, by which a form knows its fields.
            let first = id.and_then(|id| Some((id, moved.get_mut(&id)?)));
            here.push(match first.filter(|(_, (_, used))| !used) {
                Some((id, (_, used))) => {
                    *used = true;
                    doc.objects.insert(id, annotation.into());
                    id.into()
                }
                None => doc.add_object(annotation).into(),
            });
        }
        here
    }
}

fn number(object: &Object) -> Option<f64> {
    object.as_float().ok().map(f64::from)
}

/// Moves the points in a list, or in the lists in it.
fn shift(places: &mut Object, by: (f64, f64)) {
    let Object::Array(places) = places else {
        return;
    };
    for (n, place) in places.iter_mut().enumerate() {
        match number(place) {
            Some(v) => *place = Object::Real(v + if n % 2 == 0 { by.0 } else { by.1 }),
            None => shift(place, by),
        }
    }
}

/// The original page as an object that other pages can draw.
pub(crate) fn drawing_of(
    doc: &mut Document,
    id: ObjectId,
    page: &Dictionary,
) -> Result<ObjectId, IoError> {
    let mut form = Dictionary::new();
    form.set("Type", "XObject");
    form.set("Subtype", "Form");
    for (key, from) in [("BBox", "MediaBox"), ("Resources", "Resources")] {
        if let Ok(value) = page.get(from.as_bytes()) {
            form.set(key, value.clone());
        }
    }
    let mut stream = Stream::new(form, doc.get_page_content(id));
    let _ = stream.compress(); // it may be small already
    Ok(doc.add_object(stream))
}

#[cfg(test)]
mod tests {
    use crate::{create_vector_pdf, import_pdf_file, PdfExportOptions};
    use freeink_core::room::{make_room, Area, Room};
    use freeink_core::{Item, Page, PageTemplate, PAGE_W};
    use freeink_render::TextEngine;
    use lopdf::{Dictionary, Document, Object};
    use std::sync::Arc;

    /// Where the links of every page are, in points from the top.
    fn links(doc: &Document) -> Vec<Vec<i64>> {
        let top = |link: &Object| {
            let link = doc.dereference(link).unwrap().1.as_dict().unwrap();
            let rect = link.get(b"Rect").unwrap().as_array().unwrap();
            (792.0 - rect[3].as_float().unwrap()).round() as i64
        };
        let links = |page| {
            let page = doc.get_dictionary(page).unwrap();
            let links = page.get(b"Annots").and_then(Object::as_array);
            links.into_iter().flatten().map(top).collect()
        };
        doc.page_iter().map(links).collect()
    }

    #[test]
    fn links_and_text_move_with_their_part() {
        let mut page = Page::new(PageTemplate::Blank);
        for (y, text) in [(100.0, "One"), (400.0, "Two"), (800.0, "Three")] {
            page.items.push(Arc::new(Item::Text {
                id: None,
                text: text.into(),
                x: 90.0,
                y,
                w: 300.0,
                size: 20.0,
                weight: 400,
                font: String::new(),
                color: "#000000".into(),
                erasures: vec![],
            }));
        }
        let height = page.height();
        let options = PdfExportOptions {
            include_background: true,
        };
        let mut engine = TextEngine::new();
        let pdf = create_vector_pdf(&[page], &mut engine, options).unwrap();
        let mut doc = Document::load_mem(&pdf).unwrap();
        let id = doc.page_iter().next().unwrap();
        let link = |top: i64| {
            let rect = [70, 792 - top - 20, 200, 792 - top].map(Object::from);
            let mut link = Dictionary::new();
            link.set("Type", "Annot");
            link.set("Subtype", "Link");
            link.set("Rect", rect.to_vec());
            Object::Dictionary(link)
        };
        let all = [75, 300, 600].map(|top| Object::from(doc.add_object(link(top))));
        let page = doc.get_object_mut(id).unwrap().as_dict_mut().unwrap();
        page.set("Annots", all.to_vec());
        let path = std::env::temp_dir().join(format!("freeink-links-{}.pdf", uuid::Uuid::new_v4()));
        doc.save(&path).unwrap();
        assert_eq!(links(&doc), [[75, 300, 600]]);

        let mut note = import_pdf_file(&path, "").unwrap();
        std::fs::remove_file(path).unwrap();
        let area = Area {
            left: 0.0,
            right: PAGE_W,
            top: 0.0,
            bottom: 1000.0,
            start: 90.0,
            end: 1000.0,
            last: 850.0,
            breaks: vec![200.0, 500.0, 850.0],
        };
        let room = Room {
            x: 400.0,
            row: 200.0,
            height: 200.0,
        };
        let parts = make_room(height, &[area], &[room]);
        assert_eq!(parts.len(), 2);
        note.pages.push(note.pages[0].clone());
        for (page, parts) in note.pages.iter_mut().zip(parts) {
            page.pdf.as_mut().unwrap().parts = parts;
        }
        let out = create_vector_pdf(&note.pages, &mut engine, options).unwrap();
        let out = Document::load_mem(&out).unwrap();
        // 200 units are 150 points. The third begins the new page, 400 units higher.
        assert_eq!(links(&out), [vec![75, 450], vec![600 - 375 + 68]]);
        // The page itself is in the file once.
        let forms = out.objects.values().filter_map(|o| o.as_stream().ok());
        let forms = forms
            .filter(|s| s.dict.get(b"Subtype").and_then(Object::as_name).ok() == Some(b"Form"));
        assert_eq!(forms.count(), 1);
    }
}
