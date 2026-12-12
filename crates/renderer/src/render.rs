//! Drawing the dashboard into the images the HTTP side serves.

use crate::draw::draw;
use crate::raster::{self, RasterError};
use crate::view::Dashboard;

pub struct Rendered {
    pub svg: String,
    pub png: Vec<u8>,
}

pub fn render(dashboard: &Dashboard) -> Result<Rendered, RasterError> {
    let svg = draw(dashboard);
    let png = raster::png(&svg)?;
    Ok(Rendered { svg, png })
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
    }
}
