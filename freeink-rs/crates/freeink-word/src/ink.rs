//! Strokes as Word keeps them: InkML, one part for each ink object.

use crate::WordError;
use freeink_core::{normalize_hex, Item};
use freeink_ink::{clamp, InkTool, RawSample};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Word counts ink in thousandths of a centimetre, and a page has 96 dots per inch.
const UNITS_PER_DOT: f64 = 2540.0 / 96.0;
/// Word measures objects in 914,400 parts of an inch.
pub const EMU_PER_DOT: f64 = 9525.0;
const EMU_PER_UNIT: f64 = 360.0;
const FULL_PRESSURE: f64 = 32767.0;
/// How much wider than its number the highlighter draws; see `freeink_ink::width_at`.
const HIGHLIGHTER: f64 = 5.0;
/// Of 255. The pencil is drawn with an opacity of 0.72.
const PENCIL_TRANSPARENCY: u8 = 71;
const MAX_SAMPLES: usize = 2_000_000;

/// An ink object: strokes in dots, from the top left corner of the box around their points.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ink {
    pub strokes: Vec<Item>,
}

/// An ink part to be saved, with the size that Word wants to be told, in EMU.
#[derive(Debug)]
pub struct InkPart {
    pub xml: String,
    pub size: (i64, i64),
}

#[derive(Debug, Clone, Default)]
struct Channel {
    name: String,
    max: Option<f64>,
    /// Steps in a centimetre, for places.
    resolution: Option<f64>,
}

#[derive(Debug, Clone)]
struct Brush {
    tool: InkTool,
    /// In dots.
    width: f64,
    color: String,
    even: bool,
}

impl Default for Brush {
    fn default() -> Self {
        Self {
            tool: InkTool::Pen,
            width: 0.053 * 96.0 / 2.54,
            color: "#000000".into(),
            even: false,
        }
    }
}

fn attribute(e: &BytesStart, name: &str) -> Option<String> {
    let mut all = e.attributes().flatten();
    let found = all.find(|a| a.key.local_name().as_ref() == name)?;
    Some(found.value.trim().to_owned())
}

/// Centimetres in a unit of length.
fn centimetres(unit: &str) -> Option<f64> {
    Some(match unit {
        "cm" => 1.0,
        "mm" => 0.1,
        "in" => 2.54,
        "pt" => 2.54 / 72.0,
        "himetric" => 0.001,
        _ => return None,
    })
}

impl Ink {
    /// The strokes of an ink part that is shown `size` large, in EMU. Fails for ink that this app
    /// could not draw as Word does, so that it is left as it is.
    pub fn read(xml: &str, size: (f64, f64)) -> Result<Self, WordError> {
        let mut reader = Reader::from_str(xml);
        let mut contexts: HashMap<String, Vec<Channel>> = HashMap::new();
        let mut brushes: HashMap<String, Brush> = HashMap::new();
        let (mut context, mut brush) = (String::new(), String::new());
        let mut trace: Option<(String, String)> = None;
        let mut strokes: Vec<(Vec<RawSample>, Brush, [f64; 2])> = Vec::new();
        let mut cut = [0.0; 2];
        let mut samples = 0;
        loop {
            let event = reader.read_event()?;
            let empty = matches!(event, Event::Empty(_));
            match event {
                Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                    "context" => {
                        context = attribute(&e, "id").unwrap_or_default();
                        contexts.insert(context.clone(), Vec::new());
                    }
                    "channel" => {
                        if let Some(list) = contexts.get_mut(&context) {
                            list.push(Channel {
                                name: attribute(&e, "name").unwrap_or_default(),
                                max: attribute(&e, "max").and_then(|v| v.parse().ok()),
                                resolution: None,
                            });
                        }
                    }
                    "channelProperty" if attribute(&e, "name").as_deref() == Some("resolution") => {
                        let channel = attribute(&e, "channel").unwrap_or_default();
                        let value = attribute(&e, "value").and_then(|v| v.parse::<f64>().ok());
                        let unit = attribute(&e, "units").unwrap_or_default();
                        let unit = centimetres(unit.trim_start_matches("1/"));
                        let list = contexts.get_mut(&context).into_iter().flatten();
                        for c in list.filter(|c| c.name == channel) {
                            let steps = value.zip(unit).map(|(v, unit)| v / unit);
                            c.resolution = steps.filter(|v| v.is_finite() && *v > 0.0);
                        }
                    }
                    "brush" => {
                        brush = attribute(&e, "id").unwrap_or_default();
                        brushes.insert(brush.clone(), Brush::default());
                    }
                    "brushProperty" => {
                        if let Some(brush) = brushes.get_mut(&brush) {
                            brush.set(&e)?;
                        }
                    }
                    "trace" if !empty => {
                        let link = |name| attribute(&e, name).unwrap_or_default();
                        let of = |v: String| v.trim_start_matches('#').to_owned();
                        trace = Some((of(link("contextRef")), of(link("brushRef"))));
                        cut = cut_of(&link("id"));
                    }
                    _ => {}
                },
                Event::Text(text) => {
                    let Some((context, brush)) = &trace else {
                        continue;
                    };
                    let channels = contexts.get(context).or(contexts.values().next());
                    let channels = channels.ok_or(WordError::Ink("ink without channels"))?;
                    let brush = brushes.get(brush).cloned().unwrap_or_default();
                    let points = points(&text, channels, brush.even)?;
                    samples += points.len();
                    if samples > MAX_SAMPLES {
                        return Err(WordError::Ink("ink with too many points"));
                    }
                    if !points.is_empty() {
                        strokes.push((points, brush, cut));
                    }
                }
                Event::End(e) if e.local_name().as_ref() == "trace" => trace = None,
                Event::Eof => break,
                _ => {}
            }
        }
        if strokes.is_empty() {
            return Err(WordError::Ink("ink without strokes"));
        }
        let (left, top, right, bottom) = edges(strokes.iter().flat_map(|(p, ..)| p));
        // Word fits the box of the points, one unit larger, into the size of the object.
        let scale = |size: f64, length: f64| {
            let natural = length * EMU_PER_DOT + EMU_PER_UNIT;
            if (size - natural).abs() <= 3.0 * EMU_PER_UNIT || size <= 0.0 {
                1.0
            } else {
                size / natural
            }
        };
        let (sx, sy) = (scale(size.0, right - left), scale(size.1, bottom - top));
        let strokes = strokes.into_iter().map(|(mut points, brush, cut)| {
            for p in &mut points {
                p.x = (p.x - left) * sx;
                p.y = (p.y - top) * sy;
                *p = p.rounded();
            }
            stroke(points, brush, cut)
        });
        Ok(Self {
            strokes: strokes.collect(),
        })
    }

    /// The strokes with the corner of their box at 0, and where that corner was.
    pub fn gather(mut strokes: Vec<Item>) -> (Self, (f64, f64)) {
        let (left, top, _, _) = edges(strokes.iter().flat_map(samples));
        for item in &mut strokes {
            if let Item::Stroke { points, .. } = item {
                for p in points {
                    p.x -= left;
                    p.y -= top;
                }
            }
        }
        (Self { strokes }, (left, top))
    }

    /// The width and height of the box around the points, in dots.
    pub fn size(&self) -> (f64, f64) {
        let (left, top, right, bottom) = edges(self.strokes.iter().flat_map(samples));
        (right - left, bottom - top)
    }

    /// The part that Word reads. `size` belongs into the object that shows it.
    pub fn write(&self) -> InkPart {
        let unit = |v: f64| (v * UNITS_PER_DOT).round() as i64;
        let tilted = |s: &RawSample| s.tx != 0.0 || s.ty != 0.0;
        let tilt = self.strokes.iter().flat_map(samples).any(tilted);
        let total_pts: usize = self.strokes.iter().map(|s| samples(s).len()).sum();
        let mut brushes = String::new();
        let mut traces = String::with_capacity(total_pts * 18 + self.strokes.len() * 64);
        let mut known: Vec<String> = Vec::new();
        let (mut right, mut bottom, mut count) = (0, 0, 0);
        for item in &self.strokes {
            let Item::Stroke {
                tool,
                color,
                width,
                points,
                cut,
                ..
            } = item
            else {
                continue;
            };
            let brush = brush_xml(*tool, color, *width);
            let n = known.iter().position(|b| *b == brush).unwrap_or_else(|| {
                let n = known.len();
                let _ = write!(
                    brushes,
                    r#"<inkml:brush xml:id="br{n}">{brush}</inkml:brush>"#
                );
                known.push(brush);
                n
            });
            let id = if *cut == [0.0; 2] {
                String::new()
            } else {
                count += 1;
                format!(r#" xml:id="{CUT}{:.1}_{:.1}_{count}""#, cut[0], cut[1])
            };
            let _ = write!(
                traces,
                r##"<inkml:trace{id} contextRef="#ctx0" brushRef="#br{n}">"##
            );
            for (i, p) in points.iter().enumerate() {
                let (x, y) = (unit(p.x), unit(p.y));
                right = right.max(x);
                bottom = bottom.max(y);
                let force = (clamp(p.p, 0.0, 1.0) * FULL_PRESSURE).round() as i64;
                let comma = if i == 0 { "" } else { "," };
                let _ = write!(traces, "{comma}{x} {y} {force}");
                if tilt {
                    let _ = write!(traces, " {} {}", p.tx.round(), p.ty.round());
                }
            }
            traces.push_str("</inkml:trace>");
        }
        let place = |name: &str| {
            format!(
                r#"<inkml:channel name="{name}" type="integer" min="-2.14748E9" max="2.14748E9" units="cm"/>"#
            )
        };
        let resolution = |name: &str, value: u32, unit: &str| {
            format!(
                r#"<inkml:channelProperty channel="{name}" name="resolution" value="{value}" units="1/{unit}"/>"#
            )
        };
        let mut format = place("X") + &place("Y");
        format += r#"<inkml:channel name="F" type="integer" max="32767" units="dev"/>"#;
        let mut properties = resolution("X", 1000, "cm") + &resolution("Y", 1000, "cm");
        properties += &resolution("F", 0, "dev");
        if tilt {
            for name in ["OTx", "OTy"] {
                let _ = write!(
                    format,
                    r#"<inkml:channel name="{name}" type="integer" min="-90" max="90" units="deg"/>"#
                );
                properties += &resolution(name, 1, "deg");
            }
        }
        InkPart {
            xml: format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<inkml:ink xmlns:inkml="http://www.w3.org/2003/InkML"><inkml:definitions><inkml:context xml:id="ctx0"><inkml:inkSource xml:id="inkSrc0"><inkml:traceFormat>{format}</inkml:traceFormat><inkml:channelProperties>{properties}</inkml:channelProperties></inkml:inkSource></inkml:context>{brushes}</inkml:definitions>{traces}</inkml:ink>"#
            ),
            size: ((right + 1) * 360, (bottom + 1) * 360),
        }
    }
}

impl Brush {
    fn set(&mut self, e: &BytesStart) -> Result<(), WordError> {
        let value = attribute(e, "value").unwrap_or_default();
        let length = || {
            let unit = attribute(e, "units").unwrap_or_default();
            let dots = value.parse::<f64>().ok()? * centimetres(&unit).unwrap_or(1.0) * 96.0 / 2.54;
            (dots.is_finite() && dots > 0.0).then_some(dots)
        };
        match attribute(e, "name").unwrap_or_default().as_str() {
            "width" => self.width = length().unwrap_or(self.width),
            // A pen has the same height. The tip of a highlighter is higher than wide.
            "height" => self.width = length().unwrap_or(0.0).max(self.width),
            "color" => self.color = normalize_hex(&value).unwrap_or(self.color.clone()),
            "rasterOp" if value == "maskPen" => self.tool = InkTool::Highlighter,
            "transparency" if self.tool == InkTool::Pen => match value.parse::<f64>() {
                Ok(v) if v >= 100.0 => self.tool = InkTool::Highlighter,
                Ok(v) if v > 0.0 => self.tool = InkTool::Pencil,
                _ => {}
            },
            "ignorePressure" => self.even = matches!(value.as_str(), "1" | "true"),
            "inkEffects" if value != "none" => {
                return Err(WordError::Ink("ink with an effect"));
            }
            _ => {}
        }
        Ok(())
    }
}

fn brush_xml(tool: InkTool, color: &str, width: f64) -> String {
    let highlighter = tool == InkTool::Highlighter;
    let width = if highlighter {
        width * HIGHLIGHTER
    } else {
        width
    };
    let width = (width * 2.54 / 96.0 * 1e5).round() / 1e5;
    let color = normalize_hex(color).unwrap_or("#000000".into());
    let mut out = String::new();
    let mut add = |name: &str, value: &str| {
        let _ = write!(
            out,
            r#"<inkml:brushProperty name="{name}" value="{value}"/>"#
        );
    };
    add("color", &color.to_uppercase());
    match tool {
        InkTool::Pen => {}
        InkTool::Pencil => add("transparency", &PENCIL_TRANSPARENCY.to_string()),
        InkTool::Highlighter => {
            add("rasterOp", "maskPen");
            add("ignorePressure", "1");
        }
    }
    let length =
        |name: &str| format!(r#"<inkml:brushProperty name="{name}" value="{width}" units="cm"/>"#);
    length("width") + &length("height") + &out
}

/// The names of traces whose ends are not the ends of the pen's line, with how much is gone there.
/// Word has no place for this.
const CUT: &str = "cut_";

fn cut_of(id: &str) -> [f64; 2] {
    let mut parts = id.strip_prefix(CUT).unwrap_or_default().split('_');
    let mut next = || parts.next()?.parse::<f64>().ok().filter(|v| *v >= 0.0);
    [next().unwrap_or(0.0), next().unwrap_or(0.0)]
}

fn stroke(points: Vec<RawSample>, brush: Brush, cut: [f64; 2]) -> Item {
    let width = if brush.tool == InkTool::Highlighter {
        brush.width / HIGHLIGHTER
    } else {
        brush.width
    };
    Item::Stroke {
        id: None,
        ink_version: 2,
        tool: brush.tool,
        color: brush.color,
        width: (width * 1e3).round() / 1e3,
        smoothing: None,
        points,
        cut,
        erasures: Vec::new(),
    }
}

fn samples(item: &Item) -> &[RawSample] {
    match item {
        Item::Stroke { points, .. } => points,
        _ => &[],
    }
}

/// Left, top, right and bottom.
fn edges<'a>(points: impl Iterator<Item = &'a RawSample>) -> (f64, f64, f64, f64) {
    let start = (
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    );
    let all = points.fold(start, |(l, t, r, b), p| {
        (l.min(p.x), t.min(p.y), r.max(p.x), b.max(p.y))
    });
    if all.0.is_finite() {
        all
    } else {
        (0.0, 0.0, 0.0, 0.0)
    }
}

/// The points of a trace. Each number stands for itself (`!`), for the change since the last one
/// (`'`) or for the change of that change (`"`), and the sign holds until the next one.
fn points(text: &str, channels: &[Channel], even: bool) -> Result<Vec<RawSample>, WordError> {
    const BROKEN: WordError = WordError::Ink("ink with damaged points");
    let place = |name: &str| channels.iter().position(|c| c.name == name);
    let (Some(x), Some(y)) = (place("X"), place("Y")) else {
        return Err(WordError::Ink("ink without channels"));
    };
    let force = place("F").filter(|_| !even);
    let (tilt_x, tilt_y) = (place("OTx"), place("OTy"));
    let mut state = vec![(b'!', 0.0_f64, 0.0_f64); channels.len()];
    let mut out = Vec::with_capacity(text.bytes().filter(|&b| b == b',').count() + 1);
    for point in text.split(',') {
        let bytes = point.as_bytes();
        let (mut at, mut channel) = (0, 0);
        loop {
            while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                at += 1;
            }
            let Some(&first) = bytes.get(at) else {
                break;
            };
            let (mode, value, change) = state.get_mut(channel).ok_or(BROKEN)?;
            if matches!(first, b'!' | b'\'' | b'"') {
                *mode = first;
                at += 1;
                while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
                    at += 1;
                }
            }
            if bytes.get(at) == Some(&b'*') {
                at += 1;
                channel += 1;
                continue;
            }
            let start = at;
            if matches!(bytes.get(at), Some(b'-' | b'+')) {
                at += 1;
            }
            let mut dot = false;
            while let Some(&b) = bytes.get(at) {
                if b == b'.' && !dot {
                    dot = true;
                } else if !b.is_ascii_digit() {
                    break;
                }
                at += 1;
            }
            let number: f64 = point[start..at].parse().map_err(|_| BROKEN)?;
            match *mode {
                b'!' => (*value, *change) = (number, 0.0),
                b'\'' => (*value, *change) = (*value + number, number),
                _ => {
                    *change += number;
                    *value += *change;
                }
            }
            channel += 1;
        }
        if channel == 0 {
            continue;
        }
        let dots = |i: usize| state[i].1 / channels[i].resolution.unwrap_or(1000.0) * 96.0 / 2.54;
        let degrees = |i: Option<usize>| i.map_or(0.0, |i| clamp(state[i].1, -90.0, 90.0) as f32);
        let mut sample = RawSample::new(dots(x), dots(y), 0.5);
        if let Some(i) = force {
            let full = channels[i].max.filter(|m| *m > 0.0);
            sample.p = clamp(state[i].1 / full.unwrap_or(FULL_PRESSURE), 0.0, 1.0);
        }
        (sample.tx, sample.ty) = (degrees(tilt_x), degrees(tilt_y));
        if !sample.x.is_finite() || !sample.y.is_finite() {
            return Err(BROKEN);
        }
        out.push(sample);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Word for Mac saved it, in the parts that matter here.
    const FROM_WORD: &str = r##"<inkml:ink xmlns:inkml="http://www.w3.org/2003/InkML"><inkml:definitions><inkml:context xml:id="ctx0"><inkml:inkSource xml:id="inkSrc0"><inkml:traceFormat><inkml:channel name="X" type="integer" min="-2.14748E9" max="2.14748E9" units="cm"/><inkml:channel name="Y" type="integer" min="-2.14748E9" max="2.14748E9" units="cm"/><inkml:channel name="F" type="integer" max="32767" units="dev"/></inkml:traceFormat><inkml:channelProperties><inkml:channelProperty channel="X" name="resolution" value="1000" units="1/cm"/><inkml:channelProperty channel="Y" name="resolution" value="1000" units="1/cm"/><inkml:channelProperty channel="F" name="resolution" value="0" units="1/dev"/></inkml:channelProperties></inkml:inkSource></inkml:context><inkml:brush xml:id="br0"><inkml:brushProperty name="width" value="0.05" units="cm"/><inkml:brushProperty name="height" value="0.05" units="cm"/><inkml:brushProperty name="color" value="#E71224"/></inkml:brush><inkml:brush xml:id="br1"><inkml:brushProperty name="width" value="0.3" units="cm"/><inkml:brushProperty name="height" value="0.6" units="cm"/><inkml:brushProperty name="color" value="#FFFC00"/><inkml:brushProperty name="tip" value="rectangle"/><inkml:brushProperty name="rasterOp" value="maskPen"/><inkml:brushProperty name="ignorePressure" value="1"/></inkml:brush></inkml:definitions><inkml:trace contextRef="#ctx0" brushRef="#br0">0 300 8000,'200'-200'8000,"100"100"0,100 350-2000,100 100-24000</inkml:trace><inkml:trace contextRef="#ctx0" brushRef="#br1">0 800 16383,'1500'0'0</inkml:trace></inkml:ink>"##;

    #[test]
    fn ink_of_word_is_read() {
        let ink = Ink::read(FROM_WORD, (540360.0, 288360.0)).unwrap();
        let [Item::Stroke {
            tool,
            color,
            width,
            points,
            ..
        }, Item::Stroke {
            tool: second,
            width: wide,
            points: line,
            ..
        }] = &ink.strokes[..]
        else {
            panic!("{ink:?}")
        };
        assert_eq!((*tool, color.as_str()), (InkTool::Pen, "#e71224"));
        assert!((width - 1.89).abs() < 0.01);
        // 0, 200, 500, 900 and 1400 thousandths of a centimetre.
        let units: Vec<_> = points
            .iter()
            .map(|p| {
                let unit = |v: f64| (v * UNITS_PER_DOT).round();
                (unit(p.x), unit(p.y), (p.p * FULL_PRESSURE).round())
            })
            .collect();
        assert_eq!(units.len(), 5);
        assert_eq!(units[1], (200.0, 100.0, 16000.0));
        assert_eq!(units[2].0, 500.0);
        assert_eq!(*second, InkTool::Highlighter);
        assert!((wide * HIGHLIGHTER - 0.6 * 96.0 / 2.54).abs() < 0.01);
        assert_eq!(line[0].p, 0.5, "this brush has one width");
        // An object that was made twice as wide in Word.
        let wider = Ink::read(FROM_WORD, (1080720.0, 288360.0)).unwrap();
        assert!((wider.size().0 - 2.0 * ink.size().0).abs() < 0.1);
        assert!((wider.size().1 - ink.size().1).abs() < 0.1);
    }

    #[test]
    fn strokes_are_the_same_after_saving() {
        let item = |tool, width, points: &[(f64, f64, f64, f32)]| Item::Stroke {
            id: None,
            ink_version: 2,
            tool,
            color: "#262e3a".into(),
            width,
            smoothing: None,
            points: points
                .iter()
                .map(|&(x, y, p, tx)| RawSample {
                    tx,
                    ..RawSample::new(x, y, p)
                })
                .collect(),
            cut: [0.0; 2],
            erasures: Vec::new(),
        };
        let strokes = vec![
            item(
                InkTool::Pen,
                3.0,
                &[(110.0, 60.0, 0.2, 12.0), (150.5, 90.25, 0.9, -30.0)],
            ),
            item(InkTool::Pencil, 2.0, &[(100.0, 70.0, 0.5, 0.0)]),
            item(
                InkTool::Highlighter,
                4.0,
                &[(120.0, 50.0, 0.5, 0.0), (140.0, 50.0, 0.5, 0.0)],
            ),
        ];
        let (ink, corner) = Ink::gather(strokes);
        assert_eq!(corner, (100.0, 50.0));
        let part = ink.write();
        let size = (part.size.0 as f64, part.size.1 as f64);
        let again = Ink::read(&part.xml, size).unwrap();
        assert_eq!(again.strokes.len(), 3);
        for (a, b) in ink.strokes.iter().zip(&again.strokes) {
            let (
                Item::Stroke {
                    tool, width, color, ..
                },
                Item::Stroke {
                    tool: tool2,
                    width: width2,
                    color: color2,
                    ..
                },
            ) = (a, b)
            else {
                unreachable!()
            };
            assert_eq!((tool, color), (tool2, color2));
            assert!((width - width2).abs() < 0.01, "{width} {width2}");
            for (p, q) in samples(a).iter().zip(samples(b)) {
                assert!((p.x - q.x).abs() < 0.03 && (p.y - q.y).abs() < 0.03);
                assert!((p.p - q.p).abs() < 0.001 && p.tx == q.tx);
            }
        }
        // Saving once more changes nothing.
        assert_eq!(again.write().xml, part.xml);
    }

    #[test]
    fn damaged_ink_is_refused() {
        let points = |text: &str| FROM_WORD.replace("0 800 16383,'1500'0'0", text);
        let read = |xml: String| Ink::read(&xml, (540360.0, 288360.0));
        for text in ["0 800 1 2", "a b", "0 '", "1-", "é 1"] {
            assert!(read(points(text)).is_err(), "{text}");
        }
        for text in ["", "0 800 16383,", "60 65 0,'-1'-3'0,.5.5 0,* * *"] {
            assert!(read(points(text)).is_ok(), "{text}");
        }
        assert!(read(FROM_WORD.replace(r#"name="X""#, r#"name="Q""#)).is_err());
        let glitter = r#"name="inkEffects" value="galaxy""#;
        assert!(read(FROM_WORD.replace(r#"name="tip" value="rectangle""#, glitter)).is_err());
    }
}
