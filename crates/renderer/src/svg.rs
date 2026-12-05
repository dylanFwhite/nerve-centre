use std::fmt::Write;

use crate::colours::{BLACK, WHITE};
use crate::fonts::{FAMILY, Weight};

/// The panel's size in pixels.
pub const WIDTH: u32 = 800;
pub const HEIGHT: u32 = 480;

#[derive(Debug, Clone, Copy)]
pub struct Shape {
    pub fill: Option<&'static str>,
    pub stroke: Option<&'static str>,
    pub stroke_width: f64,
    pub dash: Option<&'static str>,
    pub radius: f64,
    pub round_caps: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Self {
            fill: None,
            stroke: None,
            stroke_width: 1.5,
            dash: None,
            radius: 0.0,
            round_caps: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

/// How text is set.
#[derive(Debug, Clone, Copy)]
pub struct Text {
    pub size: f64,
    pub weight: Weight,
    pub fill: &'static str,
    /// Which part of the text sits at its `x`.
    pub anchor: Anchor,
    pub letter_spacing: f64,
}

impl Default for Text {
    fn default() -> Self {
        Self {
            size: 16.0,
            weight: Weight::Regular,
            fill: BLACK,
            anchor: Anchor::Start,
            letter_spacing: 0.0,
        }
    }
}

pub struct Svg {
    out: String,
}

impl Svg {
    /// A blank, white page.
    pub fn new() -> Self {
        let mut out = String::new();
        let _ = write!(
            out,
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 {WIDTH} {HEIGHT}" font-family="{FAMILY}">"#
        );
        let _ = write!(
            out,
            r#"<rect width="{WIDTH}" height="{HEIGHT}" fill="{WHITE}"/>"#
        );
        Self { out }
    }

    /// The finished document.
    pub fn finish(mut self) -> String {
        self.out.push_str("</svg>");
        self.out
    }

    pub fn rect(&mut self, x: f64, y: f64, width: f64, height: f64, shape: &Shape) {
        let _ = write!(
            self.out,
            r#"<rect x="{}" y="{}" width="{}" height="{}""#,
            n(x),
            n(y),
            n(width),
            n(height)
        );
        if shape.radius > 0.0 {
            let _ = write!(self.out, r#" rx="{}""#, n(shape.radius));
        }
        self.shape(shape);
    }

    pub fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, shape: &Shape) {
        let _ = write!(
            self.out,
            r#"<line x1="{}" y1="{}" x2="{}" y2="{}""#,
            n(x1),
            n(y1),
            n(x2),
            n(y2)
        );
        self.shape(shape);
    }

    pub fn circle(&mut self, cx: f64, cy: f64, r: f64, shape: &Shape) {
        let _ = write!(
            self.out,
            r#"<circle cx="{}" cy="{}" r="{}""#,
            n(cx),
            n(cy),
            n(r)
        );
        self.shape(shape);
    }

    /// A shape from SVG path commands, e.g. `M 0 0 L 10 10 Z`.
    pub fn path(&mut self, commands: &str, shape: &Shape) {
        let _ = write!(self.out, r#"<path d="{commands}""#);
        self.shape(shape);
    }

    pub fn polygon(&mut self, points: &[(f64, f64)], shape: &Shape) {
        self.out.push_str(r#"<polygon points=""#);
        for (i, &(x, y)) in points.iter().enumerate() {
            let gap = if i == 0 { "" } else { " " };
            let _ = write!(self.out, "{gap}{},{}", n(x), n(y));
        }
        self.out.push('"');
        self.shape(shape);
    }

    /// `content` with its baseline at `y`.
    pub fn text(&mut self, x: f64, y: f64, content: &str, text: &Text) {
        let weight = match text.weight {
            Weight::Regular => 400,
            Weight::Bold => 700,
        };
        let _ = write!(
            self.out,
            r#"<text x="{}" y="{}" font-size="{}" font-weight="{weight}" fill="{}""#,
            n(x),
            n(y),
            n(text.size),
            text.fill
        );
        match text.anchor {
            Anchor::Start => {}
            Anchor::Middle => self.out.push_str(r#" text-anchor="middle""#),
            Anchor::End => self.out.push_str(r#" text-anchor="end""#),
        }
        if text.letter_spacing != 0.0 {
            let _ = write!(self.out, r#" letter-spacing="{}""#, n(text.letter_spacing));
        }
        self.out.push('>');
        escape(&mut self.out, content);
        self.out.push_str("</text>");
    }

    /// Writes a shape's fill and outline, and closes the element.
    fn shape(&mut self, shape: &Shape) {
        let _ = write!(self.out, r#" fill="{}""#, shape.fill.unwrap_or("none"));
        if let Some(stroke) = shape.stroke {
            let _ = write!(
                self.out,
                r#" stroke="{stroke}" stroke-width="{}""#,
                n(shape.stroke_width)
            );
            if let Some(dash) = shape.dash {
                let _ = write!(self.out, r#" stroke-dasharray="{dash}""#);
            }
            if shape.round_caps {
                self.out
                    .push_str(r#" stroke-linecap="round" stroke-linejoin="round""#);
            }
        }
        self.out.push_str("/>");
    }
}

impl Default for Svg {
    fn default() -> Self {
        Self::new()
    }
}

/// A coordinate rounded to a tenth of a pixel. `f64` prints `48.0` as `48`.
pub(crate) fn n(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

/// Writes `text` with the characters that mean something in XML escaped.
fn escape(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The elements written, without the page around them.
    fn body(draw: impl FnOnce(&mut Svg)) -> String {
        let mut svg = Svg::new();
        let start = svg.out.len();
        draw(&mut svg);
        svg.out[start..].to_string()
    }

    #[test]
    fn escapes_text() {
        let out = body(|svg| svg.text(36.0, 68.0, "Hammersmith & City <3>", &Text::default()));
        assert!(
            out.contains(">Hammersmith &amp; City &lt;3&gt;</text>"),
            "{out}"
        );
    }

    #[test]
    fn writes_only_the_styles_given() {
        let out = body(|svg| {
            svg.rect(
                250.0,
                51.0,
                220.0,
                22.0,
                &Shape {
                    fill: Some("#ff0000"),
                    radius: 3.0,
                    ..Shape::default()
                },
            )
        });
        assert_eq!(
            out,
            r##"<rect x="250" y="51" width="220" height="22" rx="3" fill="#ff0000"/>"##
        );
    }

    #[test]
    fn rounds_coordinates_to_a_tenth() {
        let out = body(|svg| svg.circle(1.0 / 3.0, 2.25, 10.0, &Shape::default()));
        assert_eq!(out, r#"<circle cx="0.3" cy="2.3" r="10" fill="none"/>"#);
    }

    #[test]
    fn sets_text_style() {
        let style = Text {
            size: 14.0,
            weight: Weight::Bold,
            fill: WHITE,
            anchor: Anchor::End,
            ..Text::default()
        };
        let out = body(|svg| svg.text(470.0, 31.0, "No update since 06:58", &style));
        assert_eq!(
            out,
            r##"<text x="470" y="31" font-size="14" font-weight="700" fill="#ffffff" text-anchor="end">No update since 06:58</text>"##
        );
    }
}
