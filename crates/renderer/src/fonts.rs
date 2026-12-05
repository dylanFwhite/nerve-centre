//! The dashboard's typeface, built into the binary, and measuring text set
//! in it. SVG can't trim or wrap text, so the layout does it with these.

use std::sync::LazyLock;

use ttf_parser::{Face, GlyphId};

/// Atkinson Hyperlegible, by the Braille Institute, from Google Fonts. Under
/// the SIL Open Font License: see `fonts/OFL.txt`.
pub const REGULAR: &[u8] = include_bytes!("../fonts/AtkinsonHyperlegible-Regular.ttf");
pub const BOLD: &[u8] = include_bytes!("../fonts/AtkinsonHyperlegible-Bold.ttf");

pub const FAMILY: &str = "Atkinson Hyperlegible";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Bold,
}

// Each font is parsed once, the first time it's measured.
static REGULAR_FACE: LazyLock<Face<'static>> = LazyLock::new(|| parse(REGULAR));
static BOLD_FACE: LazyLock<Face<'static>> = LazyLock::new(|| parse(BOLD));

fn parse(data: &'static [u8]) -> Face<'static> {
    Face::parse(data, 0).expect("the embedded font is valid")
}

impl Weight {
    fn face(self) -> &'static Face<'static> {
        match self {
            Weight::Regular => &REGULAR_FACE,
            Weight::Bold => &BOLD_FACE,
        }
    }
}

/// How wide `text` is, in pixels, at a font size of `size` pixels.
pub fn width(text: &str, size: f64, weight: Weight) -> f64 {
    let face = weight.face();
    let units: u32 = text
        .chars()
        .map(|c| {
            // A character the font lacks is drawn as its "missing" glyph, 0.
            let glyph = face.glyph_index(c).unwrap_or(GlyphId(0));
            u32::from(face.glyph_hor_advance(glyph).unwrap_or(0))
        })
        .sum();
    f64::from(units) * size / f64::from(face.units_per_em())
}

/// `text` if it fits in `max` pixels. Otherwise as much of it as fits,
/// followed by `…`.
pub fn fit(text: &str, size: f64, weight: Weight, max: f64) -> String {
    if width(text, size, weight) <= max {
        return text.to_string();
    }
    // Drop one character at a time from the end. `char_indices` gives the
    // byte position of each character, so a cut never splits one in half.
    for (end, _) in text.char_indices().rev() {
        let trimmed = format!("{}…", text[..end].trim_end());
        if width(&trimmed, size, weight) <= max {
            return trimmed;
        }
    }
    "…".to_string()
}

/// Breaks `text` between words into lines no wider than `max` pixels, and
/// at most `max_lines` of them. Whatever doesn't fit ends in `…`.
pub fn wrap(text: &str, size: f64, weight: Weight, max: f64, max_lines: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() {
            word.to_string()
        } else {
            format!("{line} {word}")
        };
        if line.is_empty() || width(&longer, size, weight) <= max {
            line = longer;
        } else {
            lines.push(std::mem::replace(&mut line, word.to_string()));
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }

    // Too many lines: put the rest on the last one allowed, to be trimmed.
    let max_lines = max_lines.max(1);
    if lines.len() > max_lines {
        let rest = lines.split_off(max_lines - 1).join(" ");
        lines.push(rest);
    }
    lines
        .iter()
        .map(|line| fit(line, size, weight, max))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_are_the_family_and_weights_expected() {
        for weight in [Weight::Regular, Weight::Bold] {
            let face = weight.face();
            let family = face
                .names()
                .into_iter()
                .filter(|name| name.name_id == ttf_parser::name_id::FAMILY)
                .find_map(|name| name.to_string());
            assert_eq!(family.as_deref(), Some(FAMILY));
        }
        assert_eq!(Weight::Regular.face().weight(), ttf_parser::Weight::Normal);
        assert_eq!(Weight::Bold.face().weight(), ttf_parser::Weight::Bold);
    }

    #[test]
    fn width_grows_with_size_and_weight() {
        let name = "Hammersmith & City";
        let small = width(name, 10.0, Weight::Bold);

        assert_eq!(width("", 18.0, Weight::Bold), 0.0);
        assert!((width(name, 20.0, Weight::Bold) - 2.0 * small).abs() < 1e-9);
        assert!(width(name, 18.0, Weight::Bold) > width(name, 18.0, Weight::Regular));
    }

    #[test]
    fn leaves_text_that_fits() {
        assert_eq!(fit("Victoria", 18.0, Weight::Bold, 200.0), "Victoria");
    }

    #[test]
    fn trims_text_that_does_not_fit() {
        let text = "Severe Delays · Part Suspended";
        let max = width(text, 15.0, Weight::Bold) * 0.6;

        let trimmed = fit(text, 15.0, Weight::Bold, max);

        assert!(trimmed.ends_with('…'), "{trimmed}");
        assert!(width(&trimmed, 15.0, Weight::Bold) <= max);
        // No space is left before the `…`.
        assert!(!trimmed.ends_with(" …"), "{trimmed}");
    }

    #[test]
    fn trims_between_characters_not_bytes() {
        // `·` takes two bytes in UTF-8. Cutting between them would panic.
        let text = "a·b·c·d·e·f·g·h";
        for max in (0..60).map(f64::from) {
            fit(text, 16.0, Weight::Regular, max);
        }
    }

    #[test]
    fn wraps_between_words() {
        let text = "Forecast ends at midnight";
        let max = width("Forecast ends", 14.0, Weight::Regular);

        let lines = wrap(text, 14.0, Weight::Regular, max, 3);

        assert_eq!(lines, ["Forecast ends", "at midnight"]);
    }

    #[test]
    fn trims_the_last_line_when_lines_run_out() {
        let text = "Forecast ends at midnight";
        let max = width("Forecast", 14.0, Weight::Regular);

        let lines = wrap(text, 14.0, Weight::Regular, max, 2);

        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "Forecast");
        assert!(lines[1].ends_with('…'), "{lines:?}");
    }
}
