//! An ink object: how the engine shows it, and how it is written for Word and read again.

use crate::ink::{Ink, EMU_PER_DOT};
use crate::package::{Package, Relation};
use crate::session::failed;
use crate::story::INK;
use crate::xml::{replace, Tree};
use crate::WordError;
use freeink_core::BoxRect;
use freeink_render::{strokes_png, strokes_svg};
use yrs::Any;

/// The picture that the engine has instead of ink begins so many dots above the paragraph and
/// ends a little below its top. In a table, the engine counts the space between paragraphs too
/// often, and leaves out pictures that are not in the cell.
const ABOVE: i64 = 2000;
const TALL: i64 = ABOVE + 8;

/// Pixels for each dot of the picture that programs without ink show.
const FALLBACK_SCALE: f32 = 2.0;

fn emu(dots: f64) -> i64 {
    (dots * EMU_PER_DOT).round() as i64
}

/// An ink object. It never changes: an edited one gets a new key, so that undo finds the old one.
#[derive(Debug, Clone)]
pub struct InkObject {
    pub ink: Ink,
    /// Around the ink with its width, from the corner of its points.
    pub area: BoxRect,
    pub svg: Vec<u8>,
    /// Its place in the XML that was opened.
    pub node: Option<usize>,
    /// From the left of the column and the top of the paragraph, for ink made here.
    pub at: (f64, f64),
    /// Ink with a higher number is in front.
    pub order: u32,
    /// How far from the picture of the engine the ink is seen, and in which size. Without it, the
    /// engine places the ink itself.
    pub seen: Option<BoxRect>,
}

impl InkObject {
    pub fn new(ink: Ink, node: Option<usize>) -> Option<Self> {
        let (svg, area) = strokes_svg(&ink.strokes)?;
        Some(Self {
            ink,
            area,
            svg: svg.into(),
            node,
            at: (0.0, 0.0),
            order: HEIGHT,
            seen: None,
        })
    }

    /// The run that shows this ink in Word, whose parts go into `package`.
    pub fn write(&self, package: &mut Package, number: u32) -> Result<String, WordError> {
        let part = self.ink.write();
        let png = strokes_png(&self.ink.strokes, self.area, FALLBACK_SCALE);
        let png = png.ok_or(WordError::Ink("ink that is too large"))?;
        let ink = ("customXml", "application/inkml+xml");
        let ink = package.add(("ink", "ink", "xml"), ink, part.xml.into())?;
        let picture = package.add(("media", "ink", "png"), ("image", "image/png"), png)?;
        let (cx, cy) = part.size;
        let area = self.area;
        let extra = (emu(-area.x).max(0), emu(-area.y).max(0));
        let name = format!(r#"<wp:docPr id="{number}" name="Ink {number}"/>"#);
        let anchor = |at: (f64, f64), size: (i64, i64), effect: (i64, i64), graphic: &str| {
            let (x, y) = (emu(at.0), emu(at.1));
            let ((cx, cy), (l, t)) = (size, effect);
            format!(
                r#"<w:drawing><wp:anchor distT="0" distB="0" distL="114300" distR="114300" simplePos="0" relativeHeight="{}" behindDoc="0" locked="0" layoutInCell="1" allowOverlap="1"><wp:simplePos x="0" y="0"/><wp:positionH relativeFrom="column"><wp:posOffset>{x}</wp:posOffset></wp:positionH><wp:positionV relativeFrom="paragraph"><wp:posOffset>{y}</wp:posOffset></wp:positionV><wp:extent cx="{cx}" cy="{cy}"/><wp:effectExtent l="{l}" t="{t}" r="{l}" b="{t}"/><wp:wrapNone/>{name}<wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{graphic}</a:graphic></wp:anchor></w:drawing>"#,
                self.order
            )
        };
        let content = format!(
            r#"<a:graphicData uri="http://schemas.microsoft.com/office/word/2010/wordprocessingInk"><w14:contentPart bwMode="auto" r:id="{ink}"><w14:nvContentPartPr><w14:cNvContentPartPr/></w14:nvContentPartPr><w14:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></w14:xfrm></w14:contentPart></a:graphicData>"#
        );
        let choice = anchor(self.at, part.size, extra, &content);
        let size = (emu(area.w), emu(area.h));
        let at = (self.at.0 + area.x, self.at.1 + area.y);
        let fallback = anchor(at, size, (0, 0), &picture_xml(&picture, size));
        Ok(format!(
            r#"<w:r><mc:AlternateContent xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wpi="http://schemas.microsoft.com/office/word/2010/wordprocessingInk" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:w14="http://schemas.microsoft.com/office/word/2010/wordml" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><mc:Choice Requires="wpi">{choice}</mc:Choice><mc:Fallback>{fallback}</mc:Fallback></mc:AlternateContent></w:r>"#
        ))
    }

    /// Ties the ink to a place that is `at` away from the corner of its points.
    pub fn tie(&mut self, at: (f64, f64)) {
        self.at = at;
        self.seen = Some(BoxRect {
            x: at.0 + self.area.x,
            y: at.1 + self.area.y + ABOVE as f64,
            ..self.area
        });
    }

    /// The picture that tells where the engine has the place that this ink is tied to. The engine
    /// rounds distances, and does not let a picture leave its cell to the side, so it gets no more
    /// than that.
    pub fn payload(&self, key: &str) -> Result<Vec<(String, Any)>, WordError> {
        let json = format!(
            r#"{{"src":"{INK}{key}","alt":"{INK}{key}","embedId":"{INK}{key}","width":1,"height":{TALL},"wrapType":"inFront","displayMode":"float","cssFloat":"none","distTop":0,"distBottom":0,"distLeft":0,"distRight":0,"position":{{"horizontal":{{"relativeTo":"column","posOffset":0}},"vertical":{{"relativeTo":"paragraph","posOffset":{}}},"relativeHeight":{},"behindDoc":false}}}}"#,
            emu(-ABOVE as f64),
            self.order
        );
        match Any::from_json(&json).map_err(failed)? {
            Any::Map(map) => Ok(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect()),
            _ => Err(WordError::Damaged),
        }
    }
}

/// Above the pictures that Word itself puts in front of the text.
pub const HEIGHT: u32 = 251_700_000;
pub const PICTURE_ID: &str = "freeink-picture";

fn picture_xml(id: &str, (cx, cy): (i64, i64)) -> String {
    format!(
        r#"<a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:pic xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture"><pic:nvPicPr><pic:cNvPr id="0" name="Ink"/><pic:cNvPicPr/></pic:nvPicPr><pic:blipFill><a:blip r:embed="{id}"/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData>"#
    )
}

/// The ink objects that stand directly in the text of a paragraph.
pub fn ink_objects(tree: &Tree) -> Vec<usize> {
    let paragraphs = (0..tree.nodes.len()).filter(|&n| tree.name(n) == "w:p");
    let runs = paragraphs.flat_map(|p| tree.children(p).filter(|&r| tree.name(r) == "w:r"));
    let objects = runs.flat_map(|r| tree.children(r));
    objects
        .filter(|&n| tree.name(n) == "mc:AlternateContent" && ink_frame(tree, n).is_some())
        .collect()
}

/// The `wp:anchor` or `wp:inline` around ink, and the ink in it.
fn ink_frame(tree: &Tree, node: usize) -> Option<(usize, usize)> {
    let drawing = tree.child(tree.child(node, "mc:Choice")?, "w:drawing")?;
    let frame = tree.children(drawing).next()?;
    let data = tree.child(tree.child(frame, "a:graphic")?, "a:graphicData")?;
    let ink = tree.child(data, "w14:contentPart")?;
    (tree.children(data).count() == 1).then_some((frame, ink))
}

/// Reads an ink object of Word, and gives the picture that the engine shall see in its place.
pub fn open_ink(
    package: &Package,
    relations: &[Relation],
    tree: &Tree,
    node: usize,
    key: &str,
) -> Option<(InkObject, String)> {
    let (frame, content) = ink_frame(tree, node)?;
    let extent = tree.child(frame, "wp:extent")?;
    let side = |name| tree.attribute(extent, name)?.parse::<f64>().ok();
    let id = tree.attribute(content, "r:id")?;
    let part = &relations.iter().find(|r| r.id == id)?.target;
    let ink = Ink::read(&package.text(part).ok()?, (side("cx")?, side("cy")?)).ok()?;
    let mut object = InkObject::new(ink, Some(node))?;
    let order = tree.attribute(frame, "relativeHeight");
    object.order = order.and_then(|v| v.parse().ok()).unwrap_or(HEIGHT);
    let area = object.area;
    // Text does not flow around most ink, and then the engine only tells where it is tied to.
    let offset = |name: &str| {
        let offset = tree.child(tree.child(frame, name)?, "wp:posOffset")?;
        tree.letters(offset)?.trim().parse::<f64>().ok()
    };
    let free = tree.child(frame, "wp:wrapNone").is_some();
    let offsets = offset("wp:positionH").zip(offset("wp:positionV"));
    if let Some((x, y)) = offsets.filter(|_| free) {
        object.tie((x / EMU_PER_DOT, y / EMU_PER_DOT));
    }
    let tied = object.seen.is_some();
    let size = if tied {
        (emu(1.0), emu(TALL as f64))
    } else {
        (emu(area.w), emu(area.h))
    };
    let mut xml = String::new();
    for child in tree.children(frame) {
        match tree.name(child) {
            "wp:positionH" | "wp:positionV" if tied => {
                let offset = tree.child(child, "wp:posOffset")?;
                let span = tree.nodes[child].span.clone();
                let inner = tree.nodes[offset].inner.clone();
                let inner = inner.start - span.start..inner.end - span.start;
                let up = tree.name(child) == "wp:positionV";
                let offset = emu(if up { -ABOVE as f64 } else { 0.0 });
                xml += &replace(&tree.text[span], vec![(inner, offset.to_string())]);
            }
            "wp:extent" => xml += &format!(r#"<wp:extent cx="{}" cy="{}"/>"#, size.0, size.1),
            "wp:docPr" => {
                xml += &format!(
                    r#"<wp:docPr id="1" name="Ink" descr="{INK}{key}"/><wp:cNvGraphicFramePr/><a:graphic xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{}</a:graphic>"#,
                    picture_xml(PICTURE_ID, size)
                )
            }
            "wp:cNvGraphicFramePr" | "a:graphic" | "wp:effectExtent" => {}
            _ => xml += tree.xml(child),
        }
    }
    let name = tree.name(frame);
    let xml = format!("<w:drawing>{}{xml}</{name}></w:drawing>", tree.tag(frame));
    Some((object, xml))
}
