//! The signs that Word keeps as a place in a font for symbols, such as the arrow that it makes
//! of `-->`.

/// The font Symbol, from its place 0x20. `�` stands for the places without a sign.
const SYMBOL: &str = " !∀#∃%&∋()∗+,−./0123456789:;<=>?\
≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_\
‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼�\
��������������������������������\
€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵\
ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓\
◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪�〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭�";

/// The sign at a place, such as `F0E0`, of a font.
pub(super) fn sign(font: &str, place: &str) -> Option<char> {
    let code = u32::from_str_radix(place, 16).ok()?;
    // Word adds 0xF000 to the places in fonts for symbols.
    let place = code & 0xff;
    let found = match font {
        "Symbol" => SYMBOL.chars().nth(place.checked_sub(0x20)? as usize)?,
        "Wingdings" => match place {
            0x4a => '☺',
            0x4b => '😐',
            0x4c => '☹',
            0x6c => '●',
            0x6e => '■',
            0x6f | 0xa8 => '☐',
            0x75 => '◆',
            0x76 => '❖',
            0xa7 => '▪',
            0xd8 => '➢',
            0xdf | 0xe7 => '←',
            0xe0 | 0xe8 => '→',
            0xe1 => '↑',
            0xe2 => '↓',
            0xef => '⇐',
            0xf0 => '⇒',
            0xf3 => '⇔',
            0xfb => '✗',
            0xfc => '✓',
            0xfd => '☒',
            0xfe => '☑',
            _ => '\u{fffd}',
        },
        "Wingdings 2" => match place {
            0x4f => '✗',
            0x50 => '✓',
            0x52 => '☑',
            0x54 => '☒',
            0xa3 => '☐',
            _ => '\u{fffd}',
        },
        _ if (0xe000..0xf900).contains(&code) => '\u{fffd}',
        _ => char::from_u32(code)?,
    };
    Some(found)
}
