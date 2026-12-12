//! Draws the dashboard for each of the design page's scenarios, to check
//! the layout by eye. Run from the project root with:
//!
//!     cargo run -p renderer --example render
//!
//! and open the PNGs in `target/renders/`.

use std::error::Error;
use std::fs;
use std::path::Path;

use chrono::{DateTime, NaiveDate, Utc};
use nerve_core::payloads::service::{ServiceState, ServiceStatus};
use nerve_core::payloads::tfl::{
    Level, Line, LineStatus, Period, PlannedDisruption, TflPlanned, TflStatus,
};
use nerve_core::payloads::weather::{Condition, Forecast, Hour, Now, Today};
use nerve_core::topics::Topics;

use renderer::config::Settings;
use renderer::draw::draw;
use renderer::raster;
use renderer::state::{Received, State};
use renderer::view::view;

fn main() -> Result<(), Box<dyn Error>> {
    let settings = Settings {
        timezone: chrono_tz::Europe::London,
        tfl_poll_seconds: 60,
        weather_poll_seconds: 900,
        listen: ([127, 0, 0, 1], 8080).into(),
        refresh_seconds: 300,
    };
    let folder = Path::new("target/renders");
    fs::create_dir_all(folder)?;

    for (name, now, state) in scenarios() {
        let svg = draw(&view(&state, &settings, at(now)));
        let png = raster::png(&svg)?;
        fs::write(folder.join(format!("{name}.svg")), &svg)?;
        fs::write(folder.join(format!("{name}.png")), png)?;
        println!("wrote {}", folder.join(format!("{name}.png")).display());
    }
    Ok(())
}

/// Each scenario's name, the moment it's drawn at, and the state then. All
/// are on Tuesday 3 November, when London is on GMT.
fn scenarios() -> Vec<(&'static str, &'static str, State)> {
    use Condition::*;

    let mut quiet = state();
    let quiet_hours = [
        (8.0, PartlyCloudy, 5),
        (9.0, PartlyCloudy, 5),
        (10.0, Clear, 0),
        (11.0, Clear, 0),
        (12.0, PartlyCloudy, 10),
        (12.0, PartlyCloudy, 15),
    ];
    weather(
        &mut quiet,
        now(7.8, 5.2, PartlyCloudy),
        55,
        hours(8, &quiet_hours),
        "2026-11-03T07:41:00Z",
    );
    tfl(
        &mut quiet,
        lines(&[]),
        "2026-11-03T06:12:00Z",
        "2026-11-03T07:41:00Z",
    );
    planned(&mut quiet, this_week());

    let mut disrupted = state();
    let rainy_hours = [
        (10.0, Rain, 85),
        (10.0, HeavyRain, 90),
        (11.0, Rain, 80),
        (11.0, Drizzle, 60),
        (12.0, Cloudy, 35),
        (12.0, Cloudy, 25),
    ];
    weather(
        &mut disrupted,
        now(10.4, 7.9, Rain),
        90,
        hours(9, &rainy_hours),
        "2026-11-03T08:04:00Z",
    );
    let problems = [
        ("central", 6, "Severe Delays"),
        ("hammersmith-city", 3, "Part Suspended"),
        ("metropolitan", 99, "Information"),
        ("northern", 9, "Minor Delays"),
        ("waterloo-city", 16, "Suspended"),
    ];
    tfl(
        &mut disrupted,
        lines(&problems),
        "2026-11-03T07:51:00Z",
        "2026-11-03T08:04:00Z",
    );
    // A busy Saturday: more lines than fit under it.
    let saturday = ("2026-11-07T04:30:00Z", "2026-11-07T23:59:00Z");
    let mut busy = this_week();
    busy.push(works("bakerloo", Level::Minor, saturday));
    busy.push(works("victoria", Level::Minor, saturday));
    planned(&mut disrupted, busy);

    let mut stale = state();
    weather(
        &mut stale,
        now(7.8, 5.2, PartlyCloudy),
        55,
        hours(8, &quiet_hours),
        "2026-11-03T07:41:00Z",
    );
    tfl(
        &mut stale,
        lines(&[]),
        "2026-11-03T06:12:00Z",
        "2026-11-03T06:58:00Z",
    );
    planned(&mut stale, this_week());

    // A clear night with two hours left. The forecast stops at midnight.
    let mut evening = state();
    let last_hours = [(5.0, Clear, 0), (5.0, Clear, 0)];
    weather(
        &mut evening,
        now(6.1, 3.4, Clear),
        0,
        hours(22, &last_hours),
        "2026-11-03T21:09:00Z",
    );
    tfl(
        &mut evening,
        lines(&[]),
        "2026-11-03T19:40:00Z",
        "2026-11-03T21:09:00Z",
    );
    planned(&mut evening, this_week());

    // Not a design scenario: every other icon, after dark, to check them.
    let mut icons = state();
    let icon_hours = [
        (3.0, Fog, 10),
        (1.0, Snow, 60),
        (9.0, Thunderstorm, 70),
        (8.0, Drizzle, 40),
        (7.0, PartlyCloudy, 20),
        (6.0, Cloudy, 15),
    ];
    weather(
        &mut icons,
        now(-0.4, -3.0, Snow),
        70,
        hours(18, &icon_hours),
        "2026-11-03T17:09:00Z",
    );

    vec![
        ("quiet", "2026-11-03T07:42:00Z", quiet),
        ("disrupted", "2026-11-03T08:05:00Z", disrupted),
        ("stale", "2026-11-03T07:42:00Z", stale),
        ("evening", "2026-11-03T21:10:00Z", evening),
        ("icons", "2026-11-03T17:10:00Z", icons),
        ("waiting", "2026-11-03T07:42:00Z", state()),
    ]
}

fn at(time: &str) -> DateTime<Utc> {
    time.parse().unwrap()
}

fn state() -> State {
    State::new(&Topics::new("dev").unwrap())
}

/// Every line, with good service except for `problems`: each a line ID,
/// TfL severity code and description.
fn lines(problems: &[(&str, u8, &str)]) -> Vec<Line> {
    let names = [
        ("bakerloo", "Bakerloo"),
        ("central", "Central"),
        ("circle", "Circle"),
        ("district", "District"),
        ("elizabeth", "Elizabeth line"),
        ("hammersmith-city", "Hammersmith & City"),
        ("jubilee", "Jubilee"),
        ("metropolitan", "Metropolitan"),
        ("northern", "Northern"),
        ("piccadilly", "Piccadilly"),
        ("victoria", "Victoria"),
        ("waterloo-city", "Waterloo & City"),
    ];
    names
        .iter()
        .map(|&(id, name)| {
            let (code, description) = problems
                .iter()
                .find(|(problem, _, _)| *problem == id)
                .map_or((10, "Good Service"), |&(_, code, description)| {
                    (code, description)
                });
            Line {
                id: id.into(),
                name: name.into(),
                mode: "tube".into(),
                level: Level::from_code(code),
                statuses: vec![LineStatus {
                    code,
                    description: description.into(),
                    reason: None,
                }],
            }
        })
        .collect()
}

/// Puts line statuses that last changed at `changed` into `state`, from a
/// poller that last succeeded at `success`.
fn tfl(state: &mut State, lines: Vec<Line>, changed: &str, success: &str) {
    state.tfl_status = Some(Received {
        data: TflStatus { lines },
        ts: at(changed),
    });
    online(state, "poller-tfl", success);
}

/// The design page's planned works: the Elizabeth line on Thursday night,
/// the District line all weekend, the Metropolitan line on Saturday and the
/// Jubilee line closed on Sunday.
fn this_week() -> Vec<PlannedDisruption> {
    vec![
        works(
            "elizabeth",
            Level::Severe,
            ("2026-11-05T22:00:00Z", "2026-11-06T00:29:00Z"),
        ),
        works(
            "district",
            Level::Severe,
            ("2026-11-07T04:30:00Z", "2026-11-09T00:29:00Z"),
        ),
        works(
            "metropolitan",
            Level::Minor,
            ("2026-11-07T04:30:00Z", "2026-11-07T23:59:00Z"),
        ),
        works(
            "jubilee",
            Level::Closed,
            ("2026-11-08T04:30:00Z", "2026-11-08T23:59:00Z"),
        ),
    ]
}

/// Planned works on one line, from `starts` until `ends`.
fn works(line_id: &str, level: Level, (starts, ends): (&str, &str)) -> PlannedDisruption {
    PlannedDisruption {
        line_id: line_id.into(),
        level,
        description: "Planned Closure".into(),
        detail: String::new(),
        periods: vec![Period {
            starts: at(starts),
            ends: at(ends),
        }],
    }
}

/// Puts planned works for the week from 3 November into `state`, published
/// at 07:15.
fn planned(state: &mut State, disruptions: Vec<PlannedDisruption>) {
    state.tfl_planned = Some(Received {
        data: TflPlanned {
            from: NaiveDate::from_ymd_opt(2026, 11, 3).unwrap(),
            to: NaiveDate::from_ymd_opt(2026, 11, 9).unwrap(),
            disruptions,
        },
        ts: at("2026-11-03T07:15:00Z"),
    });
}

/// The weather now: temperature, feels-like and condition.
fn now(temp_c: f64, feels_like_c: f64, condition: Condition) -> Now {
    Now {
        temp_c,
        feels_like_c,
        condition,
        precip_mm: 0.0,
        wind_mph: 9.0,
        gust_mph: 18.0,
    }
}

/// Hourly forecasts from `first` o'clock: each a temperature, condition and
/// chance of rain.
fn hours(first: u32, forecasts: &[(f64, Condition, u8)]) -> Vec<Hour> {
    forecasts
        .iter()
        .zip(first..)
        .map(|(&(temp_c, condition, rain_chance), hour)| Hour {
            time: format!("2026-11-03T{hour:02}:00:00+00:00").parse().unwrap(),
            temp_c,
            condition,
            rain_chance,
        })
        .collect()
}

/// Puts a forecast published at 07:30 into `state`, from a poller that last
/// succeeded at `success`. Sunrise and sunset are 3 November's.
fn weather(state: &mut State, now: Now, rain_chance_max: u8, hours: Vec<Hour>, success: &str) {
    let today = Today {
        high_c: 12.0,
        low_c: 4.0,
        rain_chance_max,
        sunrise: "2026-11-03T06:56:00+00:00".parse().unwrap(),
        sunset: "2026-11-03T16:25:00+00:00".parse().unwrap(),
    };
    state.forecast = Some(Received {
        data: Forecast {
            location: "London".into(),
            now,
            today,
            hours,
        },
        ts: at("2026-11-03T07:30:00Z"),
    });
    online(state, "poller-weather", success);
}

fn online(state: &mut State, service: &str, success: &str) {
    state.services.insert(
        service.into(),
        ServiceStatus {
            state: ServiceState::Online,
            last_success: Some(at(success)),
        },
    );
}
