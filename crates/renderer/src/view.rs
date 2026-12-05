//! What the dashboard shows, worked out from the state at a given moment.

use chrono::{DateTime, TimeDelta, Utc};
use chrono_tz::Tz;
use nerve_core::payloads::tfl::{Level, Line, TflStatus};

use crate::config::Settings;
use crate::state::{Received, State};

const STALE_AFTER_POLLS: i64 = 3;

#[derive(Debug, Clone, PartialEq)]
pub struct Dashboard {
    pub board: Panel<Vec<Row>>,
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

pub fn view(state: &State, settings: &Settings, now: DateTime<Utc>) -> Dashboard {
    let clock = Clock {
        now,
        tz: settings.timezone,
    };
    let tfl = Poller::new(state, "poller-tfl", settings.tfl_poll_seconds);

    Dashboard {
        board: panel(&state.tfl_status, &tfl, &clock, board),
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

#[cfg(test)]
mod tests {
    use super::*;
    use nerve_core::payloads::service::{ServiceState, ServiceStatus};
    use nerve_core::payloads::tfl::LineStatus;
    use nerve_core::topics::Topics;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    fn settings() -> Settings {
        Settings {
            timezone: chrono_tz::Europe::London,
            tfl_poll_seconds: 60,
            weather_poll_seconds: 900,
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
}
