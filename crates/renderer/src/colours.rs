//! The colours the dashboard is drawn in. The six inks are written as pure
//! values, which the display maps to its inks. Every other colour here is a
//! tint key: part 6 replaces it with a dithered mix of inks.

// The six inks.
pub const BLACK: &str = "#000000";
pub const WHITE: &str = "#ffffff";
pub const YELLOW: &str = "#ffff00";
pub const RED: &str = "#ff0000";
pub const BLUE: &str = "#0000ff";
pub const GREEN: &str = "#00ff00";

// Tint keys.
/// Night hours in the forecast: one black pixel in eight.
pub const LIGHT_GREY: &str = "#d9d8d2";
/// Cloud fill: one black pixel in four.
pub const CLOUD_GREY: &str = "#c9c9c9";
/// The track behind each rain bar.
pub const LIGHT_BLUE: &str = "#b9c9e8";
/// Closed lines: diagonal black stripes.
pub const HATCH: &str = "#7f7f80";

/// The colour of a TfL line, by its ID. Five are an ink; the rest are tint
/// keys. A line we don't know is white, inside its black outline.
pub fn line_colour(line_id: &str) -> &'static str {
    match line_id {
        "bakerloo" => "#b36305",
        "central" => RED,
        "circle" => YELLOW,
        "district" => GREEN,
        "elizabeth" => "#6950a1",
        "hammersmith-city" => "#f4a9be",
        "jubilee" => "#a0a5a9",
        "metropolitan" => "#9b0056",
        "northern" => BLACK,
        "piccadilly" => BLUE,
        "victoria" => "#0098d4",
        "waterloo-city" => "#93ceba",
        _ => WHITE,
    }
}
