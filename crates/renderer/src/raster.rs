//! Turning the SVG into pixels with resvg

use std::sync::LazyLock;

use resvg::{tiny_skia, usvg};
use thiserror::Error;

use crate::fonts;

#[derive(Debug, Error)]
pub enum RasterError {
    #[error("invalid SVG: {0}")]
    Svg(#[from] usvg::Error),
    #[error("can't encode PNG: {0}")]
    Png(String),
}

// Set up once: the font database starts empty, so no system font can be
// picked up by accident.
static OPTIONS: LazyLock<usvg::Options<'static>> = LazyLock::new(|| {
    let mut options = usvg::Options {
        font_family: fonts::FAMILY.to_string(),
        ..usvg::Options::default()
    };
    let fontdb = options.fontdb_mut();
    fontdb.load_font_data(fonts::REGULAR.to_vec());
    fontdb.load_font_data(fonts::BOLD.to_vec());
    options
});

/// Draws `svg` and encodes it as a full-colour PNG.
pub fn png(svg: &str) -> Result<Vec<u8>, RasterError> {
    let tree = usvg::Tree::from_str(svg, &OPTIONS)?;
    let size = tree.size().to_int_size();
    let mut pixmap =
        tiny_skia::Pixmap::new(size.width(), size.height()).expect("the SVG has a non-zero size");
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap
        .encode_png()
        .map_err(|error| RasterError::Png(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg::{Svg, Text};

    #[test]
    fn draws_a_page_of_the_panels_size() {
        let mut svg = Svg::new();
        svg.text(20.0, 32.0, "Tube", &Text::default());
        let png = png(&svg.finish()).unwrap();

        // A PNG starts with an 8-byte signature, then the IHDR chunk: its
        // length and name (8 bytes), then width and height as big-endian
        // 32-bit numbers.
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!((width, height), (800, 480));
    }

    #[test]
    fn finds_the_embedded_fonts() {
        let faces: Vec<_> = OPTIONS
            .fontdb
            .faces()
            .flat_map(|face| face.families.iter().map(|(name, _)| name.clone()))
            .collect();
        assert_eq!(faces, [fonts::FAMILY, fonts::FAMILY]);
    }

    #[test]
    fn rejects_broken_svg() {
        assert!(matches!(png("<svg"), Err(RasterError::Svg(_))));
    }
}
