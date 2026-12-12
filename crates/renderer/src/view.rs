//! What the dashboard shows, worked out from the state at a given moment.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use chrono_tz::Tz;
use nerve_core::payloads::tfl::{Level, Line, Period, TflPlanned, TflStatus};
use nerve_core::payloads::weather::{Condition, Forecast, Today};

use crate::config::Settings;
use crate::state::{Received, State};

const STALE_AFTER_POLLS: i64 = 3;
const HOURS: usize = 6;
const DAYS: i64 = 7;
const CHIPS: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    pub board: Panel<Vec<Row>>,
    pub weather: Panel<Weather>,
    pub week: Panel<Vec<Day>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Panel<T> {
    Waiting,
    Ready { data: T, freshness: Freshness },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Freshness {
    Fresh { changed: String },
    Stale { since: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub line_id: String,
    pub name: String,
    pub level: Level,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub condition: Condition,
    pub night: bool,
    pub temp: String,
    pub summary: String,
    pub range: String,
    pub wind: String,
    pub hours: Vec<HourView>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HourView {
    pub label: String,
    pub condition: Condition,
    pub night: bool,
    pub temp: String,
    pub rain_chance: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub label: String,
    pub today: bool,
    pub chips: Vec<Chip>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Chip {
    Works {
        line_id: String,
        name: String,
        level: Level,
    },
    More {
        text: String,
    },
}

pub fn view(state: &State, settings: &Settings, now: DateTime<Utc>) -> Dashboard {
    let clock = Clock {
        now,
        tz: settings.timezone,
    };
    let tfl = Poller::new(state, "poller-tfl", settings.tfl_poll_seconds);
    let weather_poller = Poller::new(state, "poller-weather", settings.weather_poll_seconds);

    Dashboard {
        board: panel(&state.tfl_status, &tfl, &clock, board),
        weather: panel(&state.forecast, &weather_poller, &clock, |forecast| {
            weather(forecast, &clock)
        }),
        week: panel(&state.tfl_planned, &tfl, &clock, |planned| {
            week(planned, state.tfl_status.as_ref(), &clock)
        }),
    }
}

struct Clock {
    now: DateTime<Utc>,
    tz: Tz,
}

impl Clock {
    fn stamp(&self, time: DateTime<Utc>) -> String {
        let local = time.with_timezone(&self.tz);
        let today = self.now.with_timezone(&self.tz).date_naive();
        if local.date_naive() == today {
            local.format("%H:%M").to_string()
        } else {
            local.format("%a %H:%M").to_string()
        }
    }
}

/// What staleness is judged on
struct Poller {
    last_success: Option<DateTime<Utc>>,
    stale_after: TimeDelta,
}

impl Poller {
    fn new(state: &State, service: &str, poll_seconds: u64) -> Self {
        Self {
            last_success: state
                .services
                .get(service)
                .and_then(|status| status.last_success),
            stale_after: TimeDelta::seconds(poll_seconds as i64 * STALE_AFTER_POLLS),
        }
    }
}

fn panel<T, U>(
    received: &Option<Received<T>>,
    poller: &Poller,
    clock: &Clock,
    build: impl FnOnce(&T) -> U,
) -> Panel<U> {
    let Some(received) = received else {
        return Panel::Waiting;
    };

    let freshness = match poller.last_success {
        Some(success) if clock.now - success <= poller.stale_after => Freshness::Fresh {
            changed: clock.stamp(received.ts),
        },
        Some(success) => Freshness::Stale {
            since: Some(clock.stamp(success)),
        },
        None => Freshness::Stale { since: None },
    };

    Panel::Ready {
        data: build(&received.data),
        freshness,
    }
}

/// One row per line, in alphabetical order
fn board(status: &TflStatus) -> Vec<Row> {
    let mut rows: Vec<Row> = status.lines.iter().map(row).collect();
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

fn row(line: &Line) -> Row {
    let mut texts: Vec<&str> = Vec::new();
    for status in &line.statuses {
        let description = status.description.as_str();
        if Level::from_code(status.code) == line.level && !texts.contains(&description) {
            texts.push(description);
        }
    }

    Row {
        line_id: line.id.clone(),
        name: line.name.clone(),
        level: line.level,
        text: texts.join(" · "),
    }
}

fn weather(forecast: &Forecast, clock: &Clock) -> Weather {
    let now = &forecast.now;
    let today = &forecast.today;

    let hours: Vec<HourView> = forecast
        .hours
        .iter()
        .filter(|hour| hour.time > clock.now)
        .take(HOURS)
        .map(|hour| HourView {
            label: hour.time.with_timezone(&clock.tz).format("%H").to_string(),
            condition: hour.condition,
            night: is_night(hour.time.with_timezone(&Utc), today),
            temp: degrees(hour.temp_c),
            rain_chance: hour.rain_chance,
        })
        .collect();

    let note = if hours.len() < HOURS {
        Some("Forecast ends at midnight".to_string())
    } else {
        None
    };

    Weather {
        condition: now.condition,
        night: is_night(clock.now, today),
        temp: degrees(now.temp_c),
        summary: format!(
            "{} · feels {}",
            condition_name(now.condition),
            degrees(now.feels_like_c)
        ),
        range: format!(
            "High {}  Low {}  ·  Rain {}%",
            degrees(today.high_c),
            degrees(today.low_c),
            today.rain_chance_max
        ),
        wind: format!(
            "Wind {} mph, gusts {}",
            now.wind_mph.round() as i64,
            now.gust_mph.round() as i64
        ),
        hours,
        note,
    }
}

fn is_night(time: DateTime<Utc>, today: &Today) -> bool {
    time < today.sunrise || time >= today.sunset
}

fn degrees(celsius: f64) -> String {
    format!("{}°", celsius.round() as i64)
}

fn condition_name(condition: Condition) -> &'static str {
    match condition {
        Condition::Clear => "Clear",
        Condition::PartlyCloudy => "Partly cloudy",
        Condition::Cloudy => "Cloudy",
        Condition::Fog => "Fog",
        Condition::Drizzle => "Drizzle",
        Condition::Rain => "Rain",
        Condition::HeavyRain => "Heavy rain",
        Condition::Snow => "Snow",
        Condition::Thunderstorm => "Thunderstorms",
    }
}

fn week(planned: &TflPlanned, status: Option<&Received<TflStatus>>, clock: &Clock) -> Vec<Day> {
    let names: HashMap<&str, &str> = status
        .map(|status| {
            status
                .data
                .lines
                .iter()
                .map(|line| (line.id.as_str(), line.name.as_str()))
                .collect()
        })
        .unwrap_or_default();

    let today = clock.now.with_timezone(&clock.tz).date_naive();

    (0..DAYS)
        .map(|offset| {
            let date = today + TimeDelta::days(offset);
            Day {
                label: if offset == 0 {
                    "Today".to_string()
                } else {
                    date.format("%a %-d").to_string()
                },
                today: offset == 0,
                chips: chips(planned, date, &names, clock),
            }
        })
        .collect()
}

/// The chips for one day
fn chips(
    planned: &TflPlanned,
    date: NaiveDate,
    names: &HashMap<&str, &str>,
    clock: &Clock,
) -> Vec<Chip> {
    let starts = service_day_start(date, clock.tz);
    let ends = service_day_start(date + TimeDelta::days(1), clock.tz);
    let applies =
        |period: &Period| period.ends > clock.now && period.starts < ends && period.ends > starts;

    let mut worst: HashMap<&str, Level> = HashMap::new();
    for disruption in &planned.disruptions {
        if disruption.periods.iter().any(applies) {
            let level = worst
                .entry(disruption.line_id.as_str())
                .or_insert(disruption.level);
            *level = (*level).max(disruption.level);
        }
    }

    let mut lines: Vec<(Level, &str, &str)> = worst
        .into_iter()
        .map(|(line_id, level)| {
            (
                level,
                names.get(line_id).copied().unwrap_or(line_id),
                line_id,
            )
        })
        .collect();
    lines.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));

    let shown = if lines.len() > CHIPS {
        CHIPS - 1
    } else {
        lines.len()
    };
    let mut chips: Vec<Chip> = lines[..shown]
        .iter()
        .map(|&(level, name, line_id)| Chip::Works {
            line_id: line_id.to_string(),
            name: name.to_string(),
            level,
        })
        .collect();

    if lines.len() > shown {
        chips.push(Chip::More {
            text: format!("+{} more", lines.len() - shown),
        });
    }

    chips
}

fn service_day_start(date: NaiveDate, tz: Tz) -> DateTime<Utc> {
    let local = date.and_hms_opt(4, 30, 0).expect("04:30 is a valid time");
    match local.and_local_timezone(tz).earliest() {
        Some(time) => time.with_timezone(&Utc),
        None => local.and_utc(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nerve_core::payloads::service::{ServiceState, ServiceStatus};
    use nerve_core::payloads::tfl::{LineStatus, PlannedDisruption};
    use nerve_core::payloads::weather::{Hour, Now};
    use nerve_core::topics::Topics;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    fn settings() -> Settings {
        Settings {
            timezone: chrono_tz::Europe::London,
            tfl_poll_seconds: 60,
            weather_poll_seconds: 900,
            listen: ([127, 0, 0, 1], 8080).into(),
            refresh_seconds: 300,
        }
    }

    fn line(id: &str, name: &str, statuses: &[(u8, &str)]) -> Line {
        let statuses: Vec<LineStatus> = statuses
            .iter()
            .map(|&(code, description)| LineStatus {
                code,
                description: description.into(),
                reason: None,
            })
            .collect();
        Line {
            id: id.into(),
            name: name.into(),
            mode: "tube".into(),
            level: statuses
                .iter()
                .map(|status| Level::from_code(status.code))
                .max()
                .unwrap_or(Level::Unknown),
            statuses,
        }
    }

    fn good(id: &str, name: &str) -> Line {
        line(id, name, &[(10, "Good Service")])
    }

    /// A state holding `lines`, which last changed at `changed`, from a
    /// poller that last succeeded at `success`.
    fn state(lines: Vec<Line>, changed: &str, success: Option<&str>) -> State {
        let mut state = State::new(&Topics::new("home").unwrap());
        state.tfl_status = Some(Received {
            data: TflStatus { lines },
            ts: at(changed),
        });
        state.services.insert(
            "poller-tfl".into(),
            ServiceStatus {
                state: ServiceState::Online,
                last_success: success.map(at),
            },
        );
        state
    }

    fn freshness(dashboard: &Dashboard) -> &Freshness {
        match &dashboard.board {
            Panel::Ready { freshness, .. } => freshness,
            Panel::Waiting => panic!("board is waiting"),
        }
    }

    fn rows(dashboard: &Dashboard) -> &[Row] {
        match &dashboard.board {
            Panel::Ready { data, .. } => data,
            Panel::Waiting => panic!("board is waiting"),
        }
    }

    #[test]
    fn waits_until_data_arrives() {
        let state = State::new(&Topics::new("home").unwrap());
        let dashboard = view(&state, &settings(), at("2026-11-01T08:00:00Z"));
        assert_eq!(dashboard.board, Panel::Waiting);
    }

    #[test]
    fn shows_when_the_data_changed_in_local_time() {
        // 07:51 UTC is 08:51 in London during summer time.
        let state = state(
            vec![good("victoria", "Victoria")],
            "2026-10-12T07:51:00Z",
            Some("2026-10-12T08:29:30Z"),
        );
        let dashboard = view(&state, &settings(), at("2026-10-12T08:30:00Z"));

        let changed = "08:51".to_string();
        assert_eq!(freshness(&dashboard), &Freshness::Fresh { changed });
    }

    #[test]
    fn goes_stale_after_three_missed_polls() {
        let state = state(
            vec![good("victoria", "Victoria")],
            "2026-11-01T06:12:00Z",
            Some("2026-11-01T07:00:00Z"),
        );
        let fresh = view(&state, &settings(), at("2026-11-01T07:03:00Z"));
        let stale = view(&state, &settings(), at("2026-11-01T07:03:01Z"));

        let changed = "06:12".to_string();
        assert_eq!(freshness(&fresh), &Freshness::Fresh { changed });
        let since = Some("07:00".to_string());
        assert_eq!(freshness(&stale), &Freshness::Stale { since });
    }

    #[test]
    fn is_stale_when_the_poller_has_never_succeeded() {
        let state = state(
            vec![good("victoria", "Victoria")],
            "2026-11-01T06:12:00Z",
            None,
        );
        let dashboard = view(&state, &settings(), at("2026-11-01T07:00:00Z"));

        assert_eq!(freshness(&dashboard), &Freshness::Stale { since: None });
    }

    #[test]
    fn names_the_day_for_times_before_today() {
        // Sunday 1 November. The last success was on Saturday evening.
        let state = state(
            vec![good("victoria", "Victoria")],
            "2026-10-31T18:00:00Z",
            Some("2026-10-31T21:40:00Z"),
        );
        let dashboard = view(&state, &settings(), at("2026-11-01T08:00:00Z"));

        let since = Some("Sat 21:40".to_string());
        assert_eq!(freshness(&dashboard), &Freshness::Stale { since });
    }

    #[test]
    fn judges_today_by_the_local_date() {
        // 23:30 UTC on 11 October is 00:30 on the 12th in London, so it's
        // today, not yesterday.
        let state = state(
            vec![good("victoria", "Victoria")],
            "2026-10-11T23:30:00Z",
            Some("2026-10-12T07:59:00Z"),
        );
        let dashboard = view(&state, &settings(), at("2026-10-12T08:00:00Z"));

        let changed = "00:30".to_string();
        assert_eq!(freshness(&dashboard), &Freshness::Fresh { changed });
    }

    #[test]
    fn lists_lines_by_name() {
        let state = state(
            vec![good("victoria", "Victoria"), good("bakerloo", "Bakerloo")],
            "2026-11-01T06:12:00Z",
            Some("2026-11-01T07:00:00Z"),
        );
        let dashboard = view(&state, &settings(), at("2026-11-01T07:00:00Z"));

        let names: Vec<&str> = rows(&dashboard)
            .iter()
            .map(|row| row.name.as_str())
            .collect();
        assert_eq!(names, ["Bakerloo", "Victoria"]);
    }

    #[test]
    fn describes_a_line_by_its_worst_statuses() {
        let lines = vec![
            line(
                "jubilee",
                "Jubilee",
                &[(6, "Severe Delays"), (3, "Part Suspended")],
            ),
            line(
                "northern",
                "Northern",
                &[(9, "Minor Delays"), (6, "Severe Delays")],
            ),
            line(
                "victoria",
                "Victoria",
                &[(9, "Minor Delays"), (9, "Minor Delays")],
            ),
        ];
        let state = state(lines, "2026-11-01T06:12:00Z", Some("2026-11-01T07:00:00Z"));
        let dashboard = view(&state, &settings(), at("2026-11-01T07:00:00Z"));

        let texts: Vec<(Level, &str)> = rows(&dashboard)
            .iter()
            .map(|row| (row.level, row.text.as_str()))
            .collect();
        assert_eq!(
            texts,
            [
                (Level::Severe, "Severe Delays · Part Suspended"),
                (Level::Severe, "Severe Delays"),
                (Level::Minor, "Minor Delays"),
            ]
        );
    }

    fn forecast() -> Forecast {
        let hours = (7..24)
            .map(|hour| Hour {
                time: format!("2026-11-03T{hour:02}:00:00+00:00").parse().unwrap(),
                temp_c: 8.0,
                condition: Condition::PartlyCloudy,
                rain_chance: 10,
            })
            .collect();

        Forecast {
            location: "London".into(),
            now: Now {
                temp_c: 7.8,
                feels_like_c: 5.2,
                condition: Condition::PartlyCloudy,
                precip_mm: 0.0,
                wind_mph: 9.3,
                gust_mph: 17.6,
            },
            today: Today {
                high_c: 12.4,
                low_c: 3.6,
                rain_chance_max: 55,
                sunrise: "2026-11-03T06:56:00+00:00".parse().unwrap(),
                sunset: "2026-11-03T16:25:00+00:00".parse().unwrap(),
            },
            hours,
        }
    }

    /// A state holding `forecast`, from a poller that last succeeded at
    /// `success`.
    fn weather_state(forecast: Forecast, success: &str) -> State {
        let mut state = State::new(&Topics::new("home").unwrap());
        state.forecast = Some(Received {
            data: forecast,
            ts: at("2026-11-03T07:30:00Z"),
        });
        state.services.insert(
            "poller-weather".into(),
            ServiceStatus {
                state: ServiceState::Online,
                last_success: Some(at(success)),
            },
        );
        state
    }

    fn weather_at(forecast: Forecast, now: &str) -> Weather {
        let state = weather_state(forecast, now);
        match view(&state, &settings(), at(now)).weather {
            Panel::Ready { data, .. } => data,
            Panel::Waiting => panic!("weather is waiting"),
        }
    }

    #[test]
    fn describes_the_weather_now() {
        let weather = weather_at(forecast(), "2026-11-03T07:42:00Z");

        assert_eq!(weather.condition, Condition::PartlyCloudy);
        assert!(!weather.night);
        assert_eq!(weather.temp, "8°");
        assert_eq!(weather.summary, "Partly cloudy · feels 5°");
        assert_eq!(weather.range, "High 12°  Low 4°  ·  Rain 55%");
        assert_eq!(weather.wind, "Wind 9 mph, gusts 18");
    }

    #[test]
    fn rounds_to_zero_without_a_minus_sign() {
        assert_eq!(degrees(-0.4), "0°");
        assert_eq!(degrees(-0.6), "-1°");
        assert_eq!(degrees(12.5), "13°");
    }

    #[test]
    fn shows_the_next_six_hours() {
        // 07:00 has already started, so the forecast begins at 08:00.
        let weather = weather_at(forecast(), "2026-11-03T07:42:00Z");

        let labels: Vec<&str> = weather
            .hours
            .iter()
            .map(|hour| hour.label.as_str())
            .collect();
        assert_eq!(labels, ["08", "09", "10", "11", "12", "13"]);
        assert_eq!(weather.note, None);
    }

    #[test]
    fn marks_hours_after_sunset_as_night() {
        // Sunset is 16:25, so the 16:00 hour starts in daylight.
        let weather = weather_at(forecast(), "2026-11-03T14:10:00Z");

        let nights: Vec<(&str, bool)> = weather
            .hours
            .iter()
            .map(|hour| (hour.label.as_str(), hour.night))
            .collect();
        assert_eq!(
            nights,
            [
                ("15", false),
                ("16", false),
                ("17", true),
                ("18", true),
                ("19", true),
                ("20", true)
            ]
        );
    }

    #[test]
    fn says_when_the_forecast_runs_out() {
        let weather = weather_at(forecast(), "2026-11-03T21:10:00Z");

        assert!(weather.night);
        assert_eq!(weather.hours.len(), 2);
        assert_eq!(weather.note.as_deref(), Some("Forecast ends at midnight"));
    }

    #[test]
    fn judges_the_weather_by_its_own_poller() {
        // poller-weather polls every 900 s, so it's fresh for 45 minutes,
        // long after poller-tfl's 3 minutes.
        let state = weather_state(forecast(), "2026-11-03T07:30:00Z");
        let fresh = view(&state, &settings(), at("2026-11-03T08:15:00Z"));
        let stale = view(&state, &settings(), at("2026-11-03T08:15:01Z"));

        assert!(matches!(
            fresh.weather,
            Panel::Ready {
                freshness: Freshness::Fresh { .. },
                ..
            }
        ));
        assert!(matches!(
            stale.weather,
            Panel::Ready {
                freshness: Freshness::Stale { .. },
                ..
            }
        ));
    }

    fn works(line_id: &str, level: Level, periods: &[(&str, &str)]) -> PlannedDisruption {
        PlannedDisruption {
            line_id: line_id.into(),
            level,
            description: "Planned Closure".into(),
            detail: String::new(),
            periods: periods
                .iter()
                .map(|&(starts, ends)| Period {
                    starts: at(starts),
                    ends: at(ends),
                })
                .collect(),
        }
    }

    /// Thursday 22 October, 09:00 in London. The clocks go back on
    /// Sunday the 25th.
    const THURSDAY: &str = "2026-10-22T08:00:00Z";

    /// The week strip for `disruptions` at `now`, with line names from a
    /// status message.
    fn week_at(disruptions: Vec<PlannedDisruption>, now: &str) -> Vec<Day> {
        let lines = vec![
            good("district", "District"),
            good("elizabeth", "Elizabeth line"),
            good("jubilee", "Jubilee"),
            good("victoria", "Victoria"),
        ];
        let mut state = state(lines, "2026-10-22T06:00:00Z", Some(now));
        state.tfl_planned = Some(Received {
            data: TflPlanned {
                from: NaiveDate::from_ymd_opt(2026, 10, 22).unwrap(),
                to: NaiveDate::from_ymd_opt(2026, 10, 28).unwrap(),
                disruptions,
            },
            ts: at("2026-10-22T07:15:00Z"),
        });
        match view(&state, &settings(), at(now)).week {
            Panel::Ready { data, .. } => data,
            Panel::Waiting => panic!("week is waiting"),
        }
    }

    /// The labels of the days that have chips.
    fn days_with_chips(week: &[Day]) -> Vec<&str> {
        week.iter()
            .filter(|day| !day.chips.is_empty())
            .map(|day| day.label.as_str())
            .collect()
    }

    fn chip(line_id: &str, name: &str, level: Level) -> Chip {
        Chip::Works {
            line_id: line_id.into(),
            name: name.into(),
            level,
        }
    }

    #[test]
    fn labels_today_and_the_next_six_days() {
        let week = week_at(vec![], THURSDAY);

        let labels: Vec<&str> = week.iter().map(|day| day.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Today", "Fri 23", "Sat 24", "Sun 25", "Mon 26", "Tue 27", "Wed 28"
            ]
        );
        assert!(week[0].today);
        assert!(!week[1].today);
    }

    #[test]
    fn works_ending_after_midnight_belong_to_the_day_before() {
        // Saturday 04:30 BST until 00:29 GMT on Monday, across the night
        // the clocks go back. That's Saturday and Sunday, not Monday.
        let closure = works(
            "district",
            Level::Severe,
            &[("2026-10-24T03:30:00Z", "2026-10-26T00:29:00Z")],
        );
        let week = week_at(vec![closure], THURSDAY);

        assert_eq!(days_with_chips(&week), ["Sat 24", "Sun 25"]);
    }

    #[test]
    fn night_works_show_on_their_evening() {
        // 23:00 to 23:59 BST on Friday.
        let night = works(
            "elizabeth",
            Level::Minor,
            &[("2026-10-23T22:00:00Z", "2026-10-23T22:59:00Z")],
        );
        let week = week_at(vec![night], THURSDAY);

        assert_eq!(days_with_chips(&week), ["Fri 23"]);
    }

    #[test]
    fn drops_works_that_have_finished() {
        // Ended at 08:00 BST this morning, an hour before now.
        let finished = works(
            "victoria",
            Level::Minor,
            &[("2026-10-22T03:30:00Z", "2026-10-22T07:00:00Z")],
        );
        let week = week_at(vec![finished], THURSDAY);

        assert!(days_with_chips(&week).is_empty());
    }

    #[test]
    fn shows_one_chip_per_line_at_its_worst_level() {
        let saturday = ("2026-10-24T03:30:00Z", "2026-10-24T22:00:00Z");
        let week = week_at(
            vec![
                works("elizabeth", Level::Minor, &[saturday]),
                works("elizabeth", Level::Closed, &[saturday]),
                works("district", Level::Severe, &[saturday]),
            ],
            THURSDAY,
        );

        assert_eq!(
            week[2].chips,
            [
                chip("elizabeth", "Elizabeth line", Level::Closed),
                chip("district", "District", Level::Severe),
            ]
        );
    }

    #[test]
    fn sums_up_lines_that_do_not_fit() {
        let saturday = ("2026-10-24T03:30:00Z", "2026-10-24T22:00:00Z");
        let week = week_at(
            vec![
                works("district", Level::Minor, &[saturday]),
                works("jubilee", Level::Severe, &[saturday]),
                works("victoria", Level::Minor, &[saturday]),
                works("bakerloo", Level::Minor, &[saturday]),
            ],
            THURSDAY,
        );

        assert_eq!(
            week[2].chips,
            [
                chip("jubilee", "Jubilee", Level::Severe),
                Chip::More {
                    text: "+3 more".into()
                },
            ]
        );
    }

    #[test]
    fn names_lines_missing_from_the_status_by_id() {
        let saturday = ("2026-10-24T03:30:00Z", "2026-10-24T22:00:00Z");
        let week = week_at(vec![works("bakerloo", Level::Minor, &[saturday])], THURSDAY);

        assert_eq!(week[2].chips, [chip("bakerloo", "bakerloo", Level::Minor)]);
    }
}
