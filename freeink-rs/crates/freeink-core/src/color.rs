use serde::{Deserialize, Serialize};

#[inline]
fn clamp01(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0).min(1.0)
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Hsv {
    pub h: f64,
    pub s: f64,
    pub v: f64,
}

pub fn normalize_hex(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#').unwrap_or(value.trim());
    if hex.len() == 3 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        let mut expanded = String::with_capacity(7);
        expanded.push('#');
        for c in hex.chars() {
            let l = c.to_ascii_lowercase();
            expanded.push(l);
            expanded.push(l);
        }
        return Some(expanded);
    }
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(format!("#{}", hex.to_ascii_lowercase()));
    }
    None
}

pub fn hsv_to_hex(h: f64, s: f64, v: f64) -> String {
    let h = ((h % 360.0) + 360.0) % 360.0;
    let s = clamp01(s);
    let v = clamp01(v);
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };
    let to_u8 = |ch: f64| ((ch + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", to_u8(r), to_u8(g), to_u8(b))
}

pub fn hex_to_hsv(value: &str, previous_hue: f64) -> Result<Hsv, &'static str> {
    let hex = normalize_hex(value).ok_or("Invalid ink color")?;
    let r = u8::from_str_radix(&hex[1..3], 16).unwrap() as f64 / 255.0;
    let g = u8::from_str_radix(&hex[3..5], 16).unwrap() as f64 / 255.0;
    let b = u8::from_str_radix(&hex[5..7], 16).unwrap() as f64 / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let h = if d == 0.0 {
        previous_hue
    } else if max == r {
        60.0 * ((g - b) / d + if g < b { 6.0 } else { 0.0 })
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    Ok(Hsv {
        h,
        s: if max == 0.0 { 0.0 } else { d / max },
        v: max,
    })
}

pub fn parse_rgba8(hex: &str) -> [u8; 4] {
    let norm = normalize_hex(hex).unwrap_or_else(|| "#262e3a".to_string());
    let r = u8::from_str_radix(&norm[1..3], 16).unwrap_or(0x26);
    let g = u8::from_str_radix(&norm[3..5], 16).unwrap_or(0x2e);
    let b = u8::from_str_radix(&norm[5..7], 16).unwrap_or(0x3a);
    [r, g, b, 255]
}
