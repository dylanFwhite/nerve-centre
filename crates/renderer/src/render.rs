//! Drawing the dashboard into the images the HTTP side serves.
use std::fmt::Write;

use sha2::{Digest, Sha256};

use crate::draw::draw;
use crate::raster::{self, RasterError};
use crate::view::Dashboard;

pub struct Rendered {
    pub svg: String,
    pub png: Vec<u8>,
    pub svg_etag: String,
    pub png_etag: String,
}

impl Rendered {
    pub fn new(svg: String, png: Vec<u8>) -> Self {
        Self {
            svg_etag: etag(svg.as_bytes()),
            png_etag: etag(&png),
            svg,
            png,
        }
    }
}

pub fn render(dashboard: &Dashboard) -> Result<Rendered, RasterError> {
    let svg = draw(dashboard);
    let png = raster::png(&svg)?;
    Ok(Rendered::new(svg, png))
}

fn etag(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    let mut tag = String::from('"');
    for byte in &hash[..8] {
        let _ = write!(tag, "{byte:02x}");
    }
    tag.push('"');
    tag
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::Panel;

    #[test]
    fn renders_both_forms() {
        let dashboard = Dashboard {
            board: Panel::Waiting,
            weather: Panel::Waiting,
            week: Panel::Waiting,
        };

        let rendered = render(&dashboard).unwrap();

        assert!(rendered.svg.starts_with("<svg"));
        assert_eq!(&rendered.png[..8], b"\x89PNG\r\n\x1a\n");
        assert_ne!(rendered.svg_etag, rendered.png_etag);
    }

    #[test]
    fn fingerprints_the_content() {
        // SHA-256 of "abc", from the standard's own examples.
        assert_eq!(etag(b"abc"), r#""ba7816bf8f01cfea""#);
        assert_eq!(etag(b"abc"), etag(b"abc"));
        assert_ne!(etag(b"abc"), etag(b"abd"));
    }
}
