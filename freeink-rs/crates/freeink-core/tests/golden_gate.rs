use freeink_core::{
    erase_items, fitted_image, hex_to_hsv, hsv_to_hex, normalize_hex, parse_backup,
    parse_page_range, place_image, resize_box, stroke_bounds, transform_image, validate_page,
    BoxRect, ErasureMask, Item, MaskPoint, ResizeHandle, ValidatedBackup, PAGE_H, PAGE_W,
};
use freeink_ink::{InkTool, RawSample};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

fn approx(a: f64, b: f64, tol: f64, ctx: &str) {
    assert!((a - b).abs() <= tol, "{ctx}: expected {b}, got {a}");
}

fn fixture(name: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    fs::read_to_string(p).expect("read fixture")
}

#[test]
fn replay_runtime_golden_fixtures() {
    for (i, line) in fixture("runtime.jsonl").lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let case: Value = serde_json::from_str(line).unwrap();
        let label = format!("runtime line {}", i + 1);
        match case["fn"].as_str().unwrap() {
            "parsePageRange" => {
                let input = case["input"]["input"].as_str().unwrap();
                let total = case["input"]["total"].as_u64().unwrap() as usize;
                let got = parse_page_range(input, total);
                if let Some(arr) = case["expected"].get("ok").and_then(Value::as_array) {
                    let exp: Vec<usize> =
                        arr.iter().map(|v| v.as_u64().unwrap() as usize).collect();
                    assert_eq!(got.unwrap(), exp, "{label}");
                } else {
                    assert!(got.is_err(), "{label}: expected error");
                }
            }
            "fittedImage" => {
                let w = case["input"]["w"].as_f64().unwrap();
                let h = case["input"]["h"].as_f64().unwrap();
                let got = fitted_image(w, h).unwrap();
                assert_eq!(
                    got.0,
                    case["expected"]["w"].as_u64().unwrap() as u32,
                    "{label}.w"
                );
                assert_eq!(
                    got.1,
                    case["expected"]["h"].as_u64().unwrap() as u32,
                    "{label}.h"
                );
            }
            "strokeBounds" => {
                let pts: Vec<RawSample> =
                    serde_json::from_value(case["input"]["points"].clone()).unwrap();
                let width = case["input"]["width"].as_f64().unwrap();
                let tool: InkTool = serde_json::from_value(case["input"]["tool"].clone()).unwrap();
                let b = stroke_bounds(&pts, width, tool);
                approx(b.x, case["expected"]["x"].as_f64().unwrap(), 1e-4, &label);
                approx(b.y, case["expected"]["y"].as_f64().unwrap(), 1e-4, &label);
                approx(b.w, case["expected"]["w"].as_f64().unwrap(), 1e-4, &label);
                approx(b.h, case["expected"]["h"].as_f64().unwrap(), 1e-4, &label);
            }
            "eraseItems" => {
                let mut raw_items = case["input"]["items"].clone();
                if let Some(arr) = raw_items.as_array_mut() {
                    for it in arr {
                        if it["kind"] == "image" && it.get("src").is_none() {
                            it["src"] = Value::String(String::new());
                        }
                    }
                }
                let items: Vec<std::sync::Arc<Item>> = serde_json::from_value(raw_items).unwrap();
                let mask: ErasureMask =
                    serde_json::from_value(case["input"]["mask"].clone()).unwrap();
                let (res, changed) = erase_items(&items, mask, |it| match it {
                    Item::Stroke {
                        points,
                        width,
                        tool,
                        ..
                    } => stroke_bounds(points, *width, *tool),
                    Item::Image { x, y, w, h, .. } => BoxRect {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                    },
                    _ => BoxRect {
                        x: 0.0,
                        y: 0.0,
                        w: 0.0,
                        h: 0.0,
                    },
                });
                assert_eq!(
                    changed,
                    case["expected"]["changed"].as_bool().unwrap(),
                    "{label}"
                );
                let got_idx: Vec<usize> = res
                    .iter()
                    .enumerate()
                    .filter_map(|(idx, it)| match &**it {
                        Item::Stroke { erasures, .. } if !erasures.is_empty() => Some(idx),
                        _ => None,
                    })
                    .collect();
                let exp_idx: Vec<usize> = case["expected"]["maskedIndices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_u64().unwrap() as usize)
                    .collect();
                assert_eq!(got_idx, exp_idx, "{label}");
            }
            "validateBackup" => {
                let got = parse_backup(&case["input"].to_string());
                if let Some(ok) = case["expected"].get("ok") {
                    let parsed = got.unwrap_or_else(|e| panic!("{label}: unexpected err {e}"));
                    match (parsed, ok["kind"].as_str().unwrap()) {
                        (ValidatedBackup::Note(_), "note") => {}
                        (ValidatedBackup::LibraryBackup(notes), "library-backup") => {
                            assert_eq!(
                                notes.len(),
                                ok["noteCount"].as_u64().unwrap() as usize,
                                "{label}"
                            );
                        }
                        _ => panic!("{label}: kind mismatch"),
                    }
                } else {
                    assert!(got.is_err(), "{label}: expected error");
                }
            }
            other => panic!("Unknown runtime fixture fn: {other}"),
        }
    }
}

#[test]
fn replay_image_tools_golden_fixtures() {
    for (i, line) in fixture("image-tools.jsonl").lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let case: Value = serde_json::from_str(line).unwrap();
        let label = format!("image-tools line {}", i + 1);
        match case["fn"].as_str().unwrap() {
            "resizeBox" => {
                let b: BoxRect = serde_json::from_value(case["input"]["box"].clone()).unwrap();
                let handle: ResizeHandle =
                    serde_json::from_value(case["input"]["handle"].clone()).unwrap();
                let got = resize_box(
                    b,
                    handle,
                    case["input"]["dx"].as_f64().unwrap(),
                    case["input"]["dy"].as_f64().unwrap(),
                    PAGE_W,
                    PAGE_H,
                    case["input"]["keepAspect"].as_bool().unwrap(),
                    8.0,
                );
                approx(got.x, case["expected"]["x"].as_f64().unwrap(), 1e-3, &label);
                approx(got.y, case["expected"]["y"].as_f64().unwrap(), 1e-3, &label);
                approx(got.w, case["expected"]["w"].as_f64().unwrap(), 1e-3, &label);
                approx(got.h, case["expected"]["h"].as_f64().unwrap(), 1e-3, &label);
            }
            "placeImage" => {
                let view: BoxRect = serde_json::from_value(case["input"]["view"].clone()).unwrap();
                let got = place_image(
                    case["input"]["size"]["w"].as_f64().unwrap(),
                    case["input"]["size"]["h"].as_f64().unwrap(),
                    view,
                    PAGE_H,
                    case["input"]["offset"].as_f64().unwrap(),
                );
                approx(got.x, case["expected"]["x"].as_f64().unwrap(), 1e-3, &label);
                approx(got.y, case["expected"]["y"].as_f64().unwrap(), 1e-3, &label);
                approx(got.w, case["expected"]["w"].as_f64().unwrap(), 1e-3, &label);
                approx(got.h, case["expected"]["h"].as_f64().unwrap(), 1e-3, &label);
            }
            "transformImage" => {
                let mut cur = BoxRect {
                    x: case["input"]["item"]["x"].as_f64().unwrap(),
                    y: case["input"]["item"]["y"].as_f64().unwrap(),
                    w: case["input"]["item"]["w"].as_f64().unwrap(),
                    h: case["input"]["item"]["h"].as_f64().unwrap(),
                };
                let mut masks: Vec<ErasureMask> =
                    serde_json::from_value(case["input"]["item"]["erasures"].clone()).unwrap();
                let next: BoxRect = serde_json::from_value(case["input"]["box"].clone()).unwrap();
                transform_image(&mut cur, &mut masks, next);
                approx(
                    masks[0].width,
                    case["expected"]["maskWidth"].as_f64().unwrap(),
                    1e-3,
                    &label,
                );
                approx(
                    masks[0].aspect.unwrap(),
                    case["expected"]["maskAspect"].as_f64().unwrap(),
                    1e-3,
                    &label,
                );
                approx(
                    masks[0].points[0].x,
                    case["expected"]["maskPt"]["x"].as_f64().unwrap(),
                    1e-3,
                    &label,
                );
                approx(
                    masks[0].points[0].y,
                    case["expected"]["maskPt"]["y"].as_f64().unwrap(),
                    1e-3,
                    &label,
                );
            }
            other => panic!("Unknown image-tools fixture fn: {other}"),
        }
    }
}

#[test]
fn replay_color_picker_golden_fixtures() {
    for (i, line) in fixture("color-picker.jsonl").lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let case: Value = serde_json::from_str(line).unwrap();
        let label = format!("color-picker line {}", i + 1);
        match case["fn"].as_str().unwrap() {
            "normalizeHex" => {
                let got = normalize_hex(case["input"].as_str().unwrap());
                let exp = case["expected"].as_str().map(String::from);
                assert_eq!(got, exp, "{label}");
            }
            "hsvToHex" => {
                let got = hsv_to_hex(
                    case["input"]["h"].as_f64().unwrap(),
                    case["input"]["s"].as_f64().unwrap(),
                    case["input"]["v"].as_f64().unwrap(),
                );
                assert_eq!(got, case["expected"].as_str().unwrap(), "{label}");
            }
            "hexToHsv" => {
                let got = hex_to_hsv(
                    case["input"]["hex"].as_str().unwrap(),
                    case["input"]["previousHue"].as_f64().unwrap(),
                )
                .unwrap();
                approx(got.h, case["expected"]["h"].as_f64().unwrap(), 1e-3, &label);
                approx(got.s, case["expected"]["s"].as_f64().unwrap(), 1e-3, &label);
                approx(got.v, case["expected"]["v"].as_f64().unwrap(), 1e-3, &label);
            }
            other => panic!("Unknown color-picker fixture fn: {other}"),
        }
    }
}

/// Up to 1.5.1 the app made such notes, and then could not save them as files.
#[test]
fn notes_with_a_far_text_or_a_picture_of_an_odd_size_open() {
    let page = serde_json::json!({ "items": [
        { "kind": "text", "text": "long", "x": 100.0, "y": -22_705.8 },
        { "kind": "stroke", "points": [{ "x": 5.0, "y": -21_000.0 }] },
        { "kind": "image", "src": "data:image/png;base64,", "x": 0.0, "y": 500.0,
          "w": 0.0, "h": 0.17,
          "erasures": [{ "width": 0.0, "aspect": null, "points": [{ "x": 0.0, "y": 500.0 }] }] },
        { "kind": "image", "src": "data:image/png;base64,", "x": 0.0, "y": 0.0,
          "w": 50.0, "h": 60_000.0 },
    ] });
    let page = freeink_core::validate_page(&page.to_string()).unwrap();
    let freeink_core::Item::Image { w, h, .. } = &*page.items[2] else {
        panic!("not a picture");
    };
    assert_eq!((*w, *h), (1.0, 1.0));
}

/// The points of ink are read apart from the rest of a stroke.
#[test]
fn ink_is_read_whole_and_takes_no_spare_memory() {
    let points: Vec<_> = (0..33)
        .map(|i| serde_json::json!({ "x": i as f64 + 0.1, "y": 2.5, "p": 0.25, "tx": 7.0 }))
        .collect();
    let stroke = |points: Value| {
        serde_json::json!({ "color": "#db4545", "cut": [1.0, 0.0], "points": points,
            "erasures": [{ "width": 9.0, "points": [{ "x": 1.0, "y": 2.0 }] }],
            "inkVersion": 2, "tool": "pencil", "width": 4, "kind": "stroke" })
    };
    let json = stroke(points.into());
    let item: Item = serde_json::from_str(&json.to_string()).unwrap();
    assert_eq!(item, serde_json::from_value(json.clone()).unwrap());
    let Item::Stroke { points, width, .. } = &item else {
        panic!("not a stroke");
    };
    assert_eq!((points.len(), points.capacity(), *width), (33, 33, 4.0));
    assert_eq!((points[32].x, points[32].tx), (32.1, 7.0));
    let page = serde_json::json!({ "items": [json] }).to_string();
    assert_eq!(*validate_page(&page).unwrap().items[0], item);
    // What it writes reads back as the same.
    let again = serde_json::to_string(&item).unwrap();
    assert_eq!(serde_json::from_str::<Item>(&again).unwrap(), item);
    for bad in [Value::Null, serde_json::json!([{ "x": null, "y": 1.0 }])] {
        let page = serde_json::json!({ "items": [stroke(bad.clone())] }).to_string();
        assert!(validate_page(&page).is_err(), "{bad}");
        assert!(serde_json::from_str::<Item>(&stroke(bad).to_string()).is_err());
    }
}

/// The library is read without the checks of a file, so it may hold any number.
#[test]
fn a_line_without_end_is_not_cut() {
    for (end, width) in [(1e300, 3.0), (1e9, 3.0), (100.0, 1e12)] {
        let mut line = Item::Shape {
            id: None,
            shape: freeink_core::ShapeKind::Rect,
            x: 0.0,
            y: 0.0,
            x2: end,
            y2: 100.0,
            width,
            color: "#000000".into(),
            erasures: Vec::new(),
        };
        line.erasures_mut().push(ErasureMask {
            width: width * 7.0,
            points: vec![MaskPoint { x: 50.0, y: 0.0 }],
            aspect: None,
            even: true,
        });
        assert_eq!(freeink_core::split_ink(&line, String::new), None);
    }
}

#[test]
fn a_page_with_room_opens_and_one_with_odd_parts_does_not() {
    let page = |parts: &str| {
        let pdf = format!(r#"{{"file":"a","page":0,"height":1056.0{parts}}}"#);
        let page = format!(r#"{{"template":"blank","items":[],"pdf":{pdf}}}"#);
        validate_page(&page)
    };
    let part = |at: &str, to: &str| {
        let rows = r#""left":0.0,"right":816.0,"top":0.0,"bottom":100.0"#;
        format!(r#","parts":[{{{rows},"at":{at},"to":{to}}}]"#)
    };
    assert!(page("").unwrap().pdf.unwrap().parts.is_empty());
    let good = page(&part("956.0", "1056.0000000001")).unwrap();
    assert_eq!(good.pdf.unwrap().parts.len(), 1);
    for (at, to) in [
        ("-5.0", "9.0"),
        ("9.0", "5.0"),
        ("5.0", "1e300"),
        ("5.0", "null"),
    ] {
        assert!(page(&part(at, to)).is_err(), "{at} {to}");
    }
    assert!(page(r#","parts":7"#).is_err());
}
