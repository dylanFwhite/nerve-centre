use std::f64::consts::PI;

use nerve_core::payloads::weather::Condition;

use crate::colours::{BLACK, BLUE, CLOUD_GREY, YELLOW};
use crate::svg::{Shape, Svg, n};

/// Draws the icon for `condition`, centred on `(cx, cy)`, about `s` pixels
/// across. At night, a moon replaces the sun.
pub fn icon(svg: &mut Svg, condition: Condition, cx: f64, cy: f64, s: f64, night: bool) {
    match condition {
        Condition::Clear => {
            if night {
                moon(svg, cx, cy, s * 0.3);
            } else {
                sun(svg, cx, cy, s * 0.22);
            }
        }
        Condition::PartlyCloudy => {
            let (x, y) = (cx - 0.12 * s, cy - 0.14 * s);
            if night {
                moon(svg, x, y, s * 0.22);
            } else {
                sun(svg, x, y, s * 0.16);
            }
            cloud(svg, cx + 0.08 * s, cy + 0.08 * s, s * 0.78);
        }
        Condition::Cloudy => {
            cloud(svg, cx + 0.14 * s, cy - 0.12 * s, s * 0.6);
            cloud(svg, cx - 0.04 * s, cy + 0.06 * s, s * 0.86);
        }
        Condition::Fog => {
            // Four staggered bars: (left, right, height), as fractions of s.
            let bars = [
                (-0.3, 0.3, -0.2),
                (-0.36, 0.24, -0.07),
                (-0.26, 0.36, 0.06),
                (-0.32, 0.2, 0.19),
            ];
            let bar = stroke(BLACK, s * 0.06);
            for (left, right, y) in bars {
                svg.line(cx + left * s, cy + y * s, cx + right * s, cy + y * s, &bar);
            }
        }
        Condition::Drizzle
        | Condition::Rain
        | Condition::HeavyRain
        | Condition::Snow
        | Condition::Thunderstorm => {
            cloud(svg, cx, cy - 0.12 * s, s * 0.9);
            falling(svg, condition, cx, cy + 0.1 * s, s);
        }
    }
}

/// A round-ended line, for rays, rain and fog.
fn stroke(colour: &'static str, width: f64) -> Shape {
    Shape {
        stroke: Some(colour),
        stroke_width: width,
        round_caps: true,
        ..Shape::default()
    }
}

/// A yellow disc in a black ring, with eight rays.
fn sun(svg: &mut Svg, cx: f64, cy: f64, r: f64) {
    let ray = stroke(BLACK, (r * 0.17).max(1.2));
    for k in 0..8 {
        let angle = f64::from(k) * PI / 4.0;
        let (sin, cos) = angle.sin_cos();
        svg.line(
            cx + cos * r * 1.4,
            cy + sin * r * 1.4,
            cx + cos * r * 1.85,
            cy + sin * r * 1.85,
            &ray,
        );
    }
    let disc = Shape {
        fill: Some(YELLOW),
        stroke: Some(BLACK),
        stroke_width: (r * 0.13).max(1.2),
        ..Shape::default()
    };
    svg.circle(cx, cy, r, &disc);
}

/// A crescent: a large arc out and a smaller arc back, between the same two
/// points.
fn moon(svg: &mut Svg, cx: f64, cy: f64, r: f64) {
    let x = cx + 0.5 * r;
    let (top, bottom) = (cy - 0.866 * r, cy + 0.866 * r);
    let inner = r * 0.9;
    let commands = format!(
        "M{} {} A{} {} 0 1 0 {} {} A{} {} 0 0 1 {} {}Z",
        n(x),
        n(top),
        n(r),
        n(r),
        n(x),
        n(bottom),
        n(inner),
        n(inner),
        n(x),
        n(top)
    );
    let crescent = Shape {
        fill: Some(YELLOW),
        stroke: Some(BLACK),
        stroke_width: (r * 0.12).max(1.2),
        round_caps: true,
        ..Shape::default()
    };
    svg.path(&commands, &crescent);
}

/// Three overlapping circles on a flat base, `w` pixels wide. The outline
/// is drawn first, a little larger, then the grey fill on top, so the
/// shapes merge into one cloud with one outline.
fn cloud(svg: &mut Svg, cx: f64, cy: f64, w: f64) {
    let outline = (w * 0.05).max(1.4) * 2.0;
    let circles = [
        (cx - 0.08 * w, cy - 0.05 * w, 0.22 * w),
        (cx + 0.18 * w, cy + 0.03 * w, 0.17 * w),
        (cx - 0.28 * w, cy + 0.05 * w, 0.14 * w),
    ];
    let (x, y, width, height) = (cx - 0.28 * w, cy + 0.02 * w, 0.46 * w, 0.17 * w);

    let layers = [
        Shape {
            fill: Some(BLACK),
            stroke: Some(BLACK),
            stroke_width: outline,
            ..Shape::default()
        },
        Shape {
            fill: Some(CLOUD_GREY),
            ..Shape::default()
        },
    ];
    for layer in &layers {
        for &(x, y, r) in &circles {
            svg.circle(x, y, r, layer);
        }
        svg.rect(x, y, width, height, layer);
    }
}

/// What falls from a cloud, starting at `y`.
fn falling(svg: &mut Svg, condition: Condition, cx: f64, y: f64, w: f64) {
    match condition {
        Condition::Drizzle => {
            let drop = Shape {
                fill: Some(BLUE),
                ..Shape::default()
            };
            for dx in [-0.2, 0.0, 0.2] {
                svg.circle(cx + dx * w, y + 0.1 * w, w * 0.045, &drop);
            }
        }
        Condition::Rain => {
            let streak = stroke(BLUE, w * 0.065);
            for dx in [-0.18, 0.0, 0.18] {
                let x = cx + dx * w;
                svg.line(x + 0.04 * w, y, x - 0.04 * w, y + 0.2 * w, &streak);
            }
        }
        Condition::HeavyRain => {
            let streak = stroke(BLUE, w * 0.075);
            for dx in [-0.27, -0.09, 0.09, 0.27] {
                let x = cx + dx * w;
                svg.line(x + 0.05 * w, y, x - 0.05 * w, y + 0.26 * w, &streak);
            }
        }
        Condition::Snow => {
            // Each flake is three short lines crossing at 0°, 60° and 120°.
            let arm = stroke(BLUE, w * 0.035);
            for offset in [-0.2, 0.0, 0.2] {
                let (x, y) = (cx + offset * w, y + 0.13 * w);
                for degrees in [0.0_f64, 60.0, 120.0] {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    let (dx, dy) = (cos * 0.07 * w, sin * 0.07 * w);
                    svg.line(x - dx, y - dy, x + dx, y + dy, &arm);
                }
            }
        }
        Condition::Thunderstorm => {
            let bolt = [
                (0.04, -0.04),
                (-0.1, 0.16),
                (0.0, 0.16),
                (-0.06, 0.34),
                (0.13, 0.1),
                (0.03, 0.1),
                (0.1, -0.04),
            ];
            let points: Vec<(f64, f64)> = bolt
                .iter()
                .map(|&(dx, dy)| (cx + dx * w, y + dy * w))
                .collect();
            let shape = Shape {
                fill: Some(YELLOW),
                stroke: Some(BLACK),
                stroke_width: (w * 0.035).max(1.0),
                round_caps: true,
                ..Shape::default()
            };
            svg.polygon(&points, &shape);
        }
        Condition::Clear | Condition::PartlyCloudy | Condition::Cloudy | Condition::Fog => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster;

    const ALL: [Condition; 9] = [
        Condition::Clear,
        Condition::PartlyCloudy,
        Condition::Cloudy,
        Condition::Fog,
        Condition::Drizzle,
        Condition::Rain,
        Condition::HeavyRain,
        Condition::Snow,
        Condition::Thunderstorm,
    ];

    #[test]
    fn every_icon_draws_by_day_and_night() {
        let mut svg = Svg::new();
        for (i, &condition) in ALL.iter().enumerate() {
            let cx = 40.0 + 80.0 * i as f64;
            icon(&mut svg, condition, cx, 60.0, 64.0, false);
            icon(&mut svg, condition, cx, 160.0, 64.0, true);
        }
        raster::png(&svg.finish()).unwrap();
    }

    #[test]
    fn the_moon_replaces_the_sun_at_night() {
        let draw = |night| {
            let mut svg = Svg::new();
            icon(&mut svg, Condition::Clear, 50.0, 50.0, 80.0, night);
            svg.finish()
        };
        assert!(draw(false).contains("<circle"));
        assert!(draw(true).contains("<path"));
    }
}
