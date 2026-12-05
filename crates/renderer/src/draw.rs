//! The layout: draws a [`Dashboard`] as SVG

use nerve_core::payloads::tfl::Level;

use crate::colours::{BLACK, BLUE, GREEN, HATCH, RED, WHITE, YELLOW, line_colour};
use crate::fonts::{Weight, fit, width, wrap};
use crate::icons::icon;
use crate::svg::{Anchor, Shape, Svg, Text};
use crate::view::{Chip, Dashboard, Day, Freshness, Panel, Row, Weather};

/// How many lines the board has room for.
const ROWS: usize = 12;

pub fn draw(dashboard: &Dashboard) -> String {
    let mut svg = Svg::new();
    board(&mut svg, &dashboard.board);
    svg.line(490.0, 14.0, 490.0, 378.0, &rule(2.0));
    weather(&mut svg, &dashboard.weather);
    week(&mut svg, &dashboard.week);
    svg.finish()
}

/// A plain black line.
fn rule(width: f64) -> Shape {
    Shape {
        stroke: Some(BLACK),
        stroke_width: width,
        ..Shape::default()
    }
}

fn header(svg: &mut Svg, x1: f64, x2: f64, title: &str, freshness: Option<&Freshness>) {
    let title_style = Text {
        size: 20.0,
        weight: Weight::Bold,
        ..Text::default()
    };
    let note_style = Text {
        size: 14.0,
        anchor: Anchor::End,
        ..Text::default()
    };

    match freshness {
        Some(Freshness::Stale { since }) => {
            let block = Shape {
                fill: Some(BLACK),
                radius: 3.0,
                ..Shape::default()
            };
            svg.rect(x1 - 8.0, 10.0, x2 - x1 + 16.0, 32.0, &block);
            svg.text(
                x1,
                32.0,
                title,
                &Text {
                    fill: WHITE,
                    ..title_style
                },
            );
            let note = match since {
                Some(since) => format!("No update since {since}"),
                None => "No update".to_string(),
            };
            let note_style = Text {
                weight: Weight::Bold,
                fill: WHITE,
                ..note_style
            };
            svg.text(x2, 31.0, &note, &note_style);
        }
        Some(Freshness::Fresh { changed }) => {
            svg.text(x1, 32.0, title, &title_style);
            svg.text(x2, 31.0, &format!("changed {changed}"), &note_style);
            svg.line(x1, 42.0, x2, 42.0, &rule(2.0));
        }
        None => {
            svg.text(x1, 32.0, title, &title_style);
            svg.line(x1, 42.0, x2, 42.0, &rule(2.0));
        }
    }
}

/// A panel with nothing to show yet.
fn waiting(svg: &mut Svg, x: f64, y: f64) {
    svg.text(x, y, "Waiting for data…", &Text::default());
}

fn board(svg: &mut Svg, panel: &Panel<Vec<Row>>) {
    let Panel::Ready {
        data: rows,
        freshness,
    } = panel
    else {
        header(svg, 20.0, 470.0, "Tube", None);
        waiting(svg, 20.0, 72.0);
        return;
    };
    header(svg, 20.0, 470.0, "Tube", Some(freshness));
    let stale = matches!(freshness, Freshness::Stale { .. });

    for (i, row) in rows.iter().take(ROWS).enumerate() {
        let top = (48.0 + i as f64 * 27.5).round();

        // The line's colour, in a black outline so pale ones still show.
        let stripe = Shape {
            fill: Some(line_colour(&row.line_id)),
            stroke: Some(BLACK),
            stroke_width: 1.0,
            ..Shape::default()
        };
        svg.rect(19.5, top + 3.5, 8.0, 21.0, &stripe);

        let name = Text {
            size: 18.0,
            weight: Weight::Bold,
            ..Text::default()
        };
        let fitted = fit(&row.name, name.size, name.weight, 200.0);
        svg.text(36.0, top + 20.0, &fitted, &name);

        status(svg, 250.0, top + 3.0, 220.0, 22.0, row, stale);
    }
}

fn status(svg: &mut Svg, x: f64, y: f64, w: f64, h: f64, row: &Row, stale: bool) {
    let baseline = y + h - 6.0;

    if stale {
        let outline = Shape {
            stroke: Some(BLACK),
            dash: Some("5 3"),
            radius: 3.0,
            ..Shape::default()
        };
        svg.rect(x, y, w, h, &outline);
        let text = Text {
            size: 15.0,
            ..Text::default()
        };
        svg.text(
            x + 10.0,
            baseline,
            &fit(&row.text, text.size, text.weight, w - 20.0),
            &text,
        );
        return;
    }

    let bold = Text {
        size: 15.0,
        weight: Weight::Bold,
        ..Text::default()
    };
    match row.level {
        Level::Good => {
            let square = Shape {
                fill: Some(GREEN),
                stroke: Some(BLACK),
                stroke_width: 1.0,
                ..Shape::default()
            };
            svg.rect(x + 2.0, y + 6.0, 12.0, 12.0, &square);
            let text = Text::default();
            let fitted = fit(&row.text, text.size, text.weight, w - 22.0);
            svg.text(x + 22.0, baseline, &fitted, &text);
        }
        Level::Closed => {
            // Hatched like barrier tape, with the words on a white label.
            let fitted = fit(&row.text, bold.size, bold.weight, w - 30.0);
            let hatch = Shape {
                fill: Some(HATCH),
                stroke: Some(BLACK),
                stroke_width: 1.0,
                ..Shape::default()
            };
            svg.rect(x, y, w, h, &hatch);
            let label = Shape {
                fill: Some(WHITE),
                ..Shape::default()
            };
            let label_width = width(&fitted, bold.size, bold.weight) + 10.0;
            svg.rect(x + 5.0, y + 3.0, label_width, h - 6.0, &label);
            svg.text(x + 10.0, baseline, &fitted, &bold);
        }
        Level::Minor | Level::Severe | Level::Unknown => {
            let (block, text_colour) = block(row.level);
            svg.rect(
                x,
                y,
                w,
                h,
                &Shape {
                    radius: 3.0,
                    ..block
                },
            );
            let text = Text {
                fill: text_colour,
                ..bold
            };
            let fitted = fit(&row.text, text.size, text.weight, w - 20.0);
            svg.text(x + 10.0, baseline, &fitted, &text);
        }
    }
}

fn weather(svg: &mut Svg, panel: &Panel<Weather>) {
    const LEFT: f64 = 506.0;
    const RIGHT: f64 = 784.0;
    const WIDTH: f64 = RIGHT - LEFT;
    /// Where the rain bars stand.
    const BASELINE: f64 = 350.0;

    let Panel::Ready {
        data: weather,
        freshness,
    } = panel
    else {
        header(svg, LEFT, RIGHT, "Weather", None);
        waiting(svg, LEFT, 72.0);
        return;
    };
    header(svg, LEFT, RIGHT, "Weather", Some(freshness));

    // Now.
    icon(svg, weather.condition, 551.0, 96.0, 80.0, weather.night);
    let big = Text {
        size: 64.0,
        weight: Weight::Bold,
        ..Text::default()
    };
    svg.text(604.0, 120.0, &weather.temp, &big);
    let detail = Text::default();
    for (y, line) in [
        (150.0, &weather.summary),
        (171.0, &weather.range),
        (192.0, &weather.wind),
    ] {
        svg.text(
            LEFT,
            y,
            &fit(line, detail.size, detail.weight, WIDTH),
            &detail,
        );
    }

    // The next hours, one column each.
    let column = WIDTH / 6.0;
    let centred = |size: f64| Text {
        size,
        anchor: Anchor::Middle,
        ..Text::default()
    };
    let rain_bar = Shape {
        fill: Some(BLUE),
        ..Shape::default()
    };
    for (i, hour) in weather.hours.iter().enumerate() {
        let cx = LEFT + column * i as f64 + column / 2.0;
        let label = Text {
            weight: Weight::Bold,
            ..centred(14.0)
        };
        svg.text(cx, 220.0, &hour.label, &label);
        icon(svg, hour.condition, cx, 245.0, 32.0, hour.night);
        svg.text(cx, 283.0, &hour.temp, &centred(16.0));

        // Half a pixel per percent, standing on the baseline.
        let height = (f64::from(hour.rain_chance) * 0.5).round();
        if height > 0.0 {
            svg.rect(
                (cx - 9.0).round(),
                BASELINE - height,
                18.0,
                height,
                &rain_bar,
            );
        }
        let chance = format!("{}%", hour.rain_chance);
        svg.text(cx, 368.0, &chance, &centred(13.0));
    }
    svg.line(LEFT, BASELINE + 0.5, RIGHT, BASELINE + 0.5, &rule(1.0));

    // In the empty columns, say why they're empty.
    if let Some(note) = &weather.note {
        let x = LEFT + column * weather.hours.len() as f64 + 10.0;
        let style = Text {
            size: 14.0,
            ..Text::default()
        };
        let lines = wrap(note, style.size, style.weight, RIGHT - x, 3);
        for (i, line) in lines.iter().enumerate() {
            svg.text(x, 250.0 + 18.0 * i as f64, line, &style);
        }
    }
}

fn block(level: Level) -> (Shape, &'static str) {
    let outlined = Shape {
        stroke: Some(BLACK),
        stroke_width: 1.0,
        ..Shape::default()
    };
    match level {
        Level::Minor => (
            Shape {
                fill: Some(YELLOW),
                ..outlined
            },
            BLACK,
        ),
        Level::Severe => (
            Shape {
                fill: Some(RED),
                ..Shape::default()
            },
            WHITE,
        ),
        // A TfL code we don't map yet, or no disruption at all.
        Level::Unknown | Level::Good | Level::Closed => (
            Shape {
                fill: Some(WHITE),
                dash: Some("3 3"),
                ..outlined
            },
            BLACK,
        ),
    }
}

fn week(svg: &mut Svg, panel: &Panel<Vec<Day>>) {
    const LEFT: f64 = 20.0;
    const RIGHT: f64 = 784.0;

    svg.line(LEFT, 386.0, RIGHT, 386.0, &rule(2.0));
    let Panel::Ready {
        data: days,
        freshness,
    } = panel
    else {
        caps_header(svg, LEFT, RIGHT, 405.0, "THIS WEEK", None);
        waiting(svg, LEFT, 452.0);
        return;
    };
    caps_header(svg, LEFT, RIGHT, 405.0, "THIS WEEK", Some(freshness));
    let stale = matches!(freshness, Freshness::Stale { .. });

    let column = (RIGHT - LEFT) / days.len().max(1) as f64;
    let label = Text {
        size: 14.0,
        weight: Weight::Bold,
        ..Text::default()
    };
    for (i, day) in days.iter().enumerate() {
        // Whole-pixel columns, with a 4 px gap between them.
        let x = (LEFT + column * i as f64).round();
        let w = (LEFT + column * (i + 1) as f64).round() - x - 4.0;

        if day.today {
            let block = Shape {
                fill: Some(BLACK),
                radius: 2.0,
                ..Shape::default()
            };
            svg.rect(x + 2.0, 412.0, w, 20.0, &block);
            svg.text(
                x + 8.0,
                427.0,
                &day.label,
                &Text {
                    fill: WHITE,
                    ..label
                },
            );
        } else {
            svg.text(x + 8.0, 427.0, &day.label, &label);
        }

        if day.chips.is_empty() {
            let dash = Text {
                size: 14.0,
                ..Text::default()
            };
            svg.text(x + 8.0, 452.0, "–", &dash);
        }
        for (k, chip) in day.chips.iter().enumerate() {
            let y = 435.0 + 22.0 * k as f64;
            week_chip(svg, x + 2.0, y, w, chip, stale);
        }
    }
}

/// One chip, `w` wide: a line's planned works, or how many more there are.
fn week_chip(svg: &mut Svg, x: f64, y: f64, w: f64, chip: &Chip, stale: bool) {
    const HEIGHT: f64 = 19.0;
    let text = Text {
        size: 12.0,
        weight: Weight::Bold,
        ..Text::default()
    };

    let (line_id, name, level) = match chip {
        Chip::More { text: more } => {
            svg.text(x + 6.0, y + 14.0, more, &text);
            return;
        }
        Chip::Works {
            line_id,
            name,
            level,
        } => (line_id, name, *level),
    };

    // The name sits right of the line's colour stripe.
    let text_x = x + 12.0;
    let name = fit(name, text.size, text.weight, x + w - text_x - 6.0);
    let stripe = Shape {
        fill: Some(line_colour(line_id)),
        ..Shape::default()
    };
    let outlined = Shape {
        stroke: Some(BLACK),
        stroke_width: 1.0,
        ..Shape::default()
    };

    if stale {
        let box_ = Shape {
            fill: Some(WHITE),
            dash: Some("3 3"),
            ..outlined
        };
        svg.rect(x, y, w, HEIGHT, &box_);
        svg.rect(x, y, 6.0, HEIGHT, &stripe);
        svg.text(text_x, y + 14.0, &name, &text);
    } else if level == Level::Closed {
        svg.rect(
            x,
            y,
            w,
            HEIGHT,
            &Shape {
                fill: Some(HATCH),
                ..outlined
            },
        );
        svg.rect(x, y, 6.0, HEIGHT, &stripe);
        let label = Shape {
            fill: Some(WHITE),
            ..Shape::default()
        };
        let label_width = width(&name, text.size, text.weight) + 6.0;
        svg.rect(text_x - 3.0, y + 3.0, label_width, 13.0, &label);
        svg.text(text_x, y + 14.0, &name, &text);
    } else {
        let (block, text_colour) = block(level);
        svg.rect(x, y, w, HEIGHT, &block);
        svg.rect(x, y, 6.0, HEIGHT, &stripe);
        svg.text(
            text_x,
            y + 14.0,
            &name,
            &Text {
                fill: text_colour,
                ..text
            },
        );
    }
}

/// A small capitals header for the week strip, with when it changed beside
/// it. Stale, it turns black, like the panel headers.
fn caps_header(
    svg: &mut Svg,
    x1: f64,
    x2: f64,
    y: f64,
    title: &str,
    freshness: Option<&Freshness>,
) {
    let caps = Text {
        size: 13.0,
        weight: Weight::Bold,
        letter_spacing: 1.2,
        ..Text::default()
    };
    // Letter spacing adds to every character, so the note starts after it.
    let title_width =
        width(title, caps.size, caps.weight) + caps.letter_spacing * title.chars().count() as f64;
    let note_x = x1 + title_width + 12.0;

    match freshness {
        Some(Freshness::Stale { since }) => {
            let block = Shape {
                fill: Some(BLACK),
                radius: 2.0,
                ..Shape::default()
            };
            svg.rect(x1 - 6.0, y - 15.0, x2 - x1 + 12.0, 21.0, &block);
            let white = Text {
                fill: WHITE,
                ..caps
            };
            svg.text(x1, y, title, &white);
            let note = match since {
                Some(since) => format!("NO UPDATE SINCE {since}"),
                None => "NO UPDATE".to_string(),
            };
            svg.text(note_x, y, &note, &white);
        }
        Some(Freshness::Fresh { changed }) => {
            svg.text(x1, y, title, &caps);
            let note = Text {
                size: 13.0,
                ..Text::default()
            };
            svg.text(note_x, y, &format!("changed {changed}"), &note);
        }
        None => svg.text(x1, y, title, &caps),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::raster;
    use crate::view::{Chip, Day, HourView};
    use nerve_core::payloads::weather::Condition;

    fn row(line_id: &str, name: &str, level: Level, text: &str) -> Row {
        Row {
            line_id: line_id.into(),
            name: name.into(),
            level,
            text: text.into(),
        }
    }

    fn dashboard(board: Panel<Vec<Row>>) -> Dashboard {
        Dashboard {
            board,
            weather: Panel::Waiting,
            week: Panel::Waiting,
        }
    }

    fn weather(hours: usize, note: Option<&str>) -> Panel<Weather> {
        let hour = HourView {
            label: "22".into(),
            condition: Condition::Clear,
            night: true,
            temp: "5°".into(),
            rain_chance: 40,
        };
        Panel::Ready {
            data: Weather {
                condition: Condition::Rain,
                night: false,
                temp: "10°".into(),
                summary: "Rain · feels 8°".into(),
                range: "High 12°  Low 8°  ·  Rain 90%".into(),
                wind: "Wind 14 mph, gusts 29".into(),
                hours: vec![hour; hours],
                note: note.map(String::from),
            },
            freshness: Freshness::Fresh {
                changed: "08:00".into(),
            },
        }
    }

    #[test]
    fn draws_every_level_as_valid_svg() {
        let rows = vec![
            row("central", "Central", Level::Severe, "Severe Delays"),
            row(
                "hammersmith-city",
                "Hammersmith & City",
                Level::Minor,
                "Minor Delays",
            ),
            row("jubilee", "Jubilee", Level::Unknown, ""),
            row("victoria", "Victoria", Level::Good, "Good Service"),
            row(
                "waterloo-city",
                "Waterloo & City",
                Level::Closed,
                "Suspended",
            ),
        ];
        let fresh = Freshness::Fresh {
            changed: "07:51".into(),
        };
        let svg = draw(&dashboard(Panel::Ready {
            data: rows,
            freshness: fresh,
        }));

        assert!(svg.contains("Hammersmith &amp; City"), "{svg}");
        assert!(svg.contains("changed 07:51"));
        raster::png(&svg).unwrap();
    }

    #[test]
    fn says_when_a_stale_board_last_updated() {
        let rows = vec![row("victoria", "Victoria", Level::Good, "Good Service")];
        let stale = Freshness::Stale {
            since: Some("06:58".into()),
        };
        let svg = draw(&dashboard(Panel::Ready {
            data: rows,
            freshness: stale,
        }));

        assert!(svg.contains("No update since 06:58"));
        // The green square is gone.
        assert!(!svg.contains(GREEN));
    }

    #[test]
    fn draws_the_weather_and_its_note() {
        let mut full = dashboard(Panel::Waiting);
        full.weather = weather(6, None);
        let mut short = dashboard(Panel::Waiting);
        short.weather = weather(2, Some("Forecast ends at midnight"));

        let full = draw(&full);
        let short = draw(&short);

        assert!(full.contains(">10°</text>"));
        assert!(!full.contains("Forecast"));
        assert!(short.contains("Forecast ends"));
        raster::png(&full).unwrap();
        raster::png(&short).unwrap();
    }

    fn day(label: &str, today: bool, chips: Vec<Chip>) -> Day {
        Day {
            label: label.into(),
            today,
            chips,
        }
    }

    fn works(line_id: &str, name: &str, level: Level) -> Chip {
        Chip::Works {
            line_id: line_id.into(),
            name: name.into(),
            level,
        }
    }

    #[test]
    fn draws_the_week_strip() {
        let days = vec![
            day("Today", true, vec![]),
            day(
                "Sat 7",
                false,
                vec![
                    works("district", "District", Level::Severe),
                    Chip::More {
                        text: "+3 more".into(),
                    },
                ],
            ),
            day(
                "Sun 8",
                false,
                vec![works("jubilee", "Jubilee", Level::Closed)],
            ),
        ];
        let mut dashboard = dashboard(Panel::Waiting);
        dashboard.week = Panel::Ready {
            data: days,
            freshness: Freshness::Fresh {
                changed: "07:15".into(),
            },
        };

        let svg = draw(&dashboard);

        for text in [
            "THIS WEEK",
            "changed 07:15",
            "Today",
            ">–<",
            "+3 more",
            "Jubilee",
        ] {
            assert!(svg.contains(text), "{text}");
        }
        raster::png(&svg).unwrap();
    }

    #[test]
    fn says_when_it_is_waiting() {
        let svg = draw(&dashboard(Panel::Waiting));
        assert!(svg.contains("Waiting for data"));
    }
}
