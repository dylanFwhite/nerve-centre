use std::error::Error;
use std::path::PathBuf;
use std::pin::pin;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Timelike, Utc};
use nerve_core::mqtt::Connection;
use nerve_core::shutdown::shutdown_signal;
use nerve_core::topics::Topics;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task::{self, JoinError};
use tokio::time::{Instant, sleep_until};

use renderer::config::{self, Settings};
use renderer::http;
use renderer::render::{Rendered, render};
use renderer::state::{Outcome, State};
use renderer::view::{Dashboard, view};

const SERVICE: &str = "renderer";
/// How long to wait after a change before re-drawing
const SETTLE: Duration = Duration::from_millis(250);

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<(), Box<dyn Error>> {
    let path = PathBuf::from(
        std::env::args()
            .nth(1)
            .unwrap_or_else(|| "config/dev.toml".into()),
    );
    let config: config::Config = nerve_core::config::load(&path)?;

    let listener = TcpListener::bind(config.renderer.listen).await?;

    let topics = Topics::new(&config.mqtt.topic_root)?;
    let mut state = State::new(&topics);
    let (mqtt, mut messages) =
        Connection::subscribe(&config.mqtt, SERVICE, State::filters(&topics))?;

    let mut drawer = Drawer {
        shown: None,
        images: watch::Sender::new(None),
        last_success: None,
    };

    println!("serving http://{}/dashboard.png", listener.local_addr()?);
    let (stop, stopped) = oneshot::channel::<()>();
    let mut server = tokio::spawn(
        axum::serve(
            listener,
            http::router(drawer.images.subscribe(), config.renderer.refresh_seconds),
        )
        .with_graceful_shutdown(async {
            let _ = stopped.await;
        })
        .into_future(),
    );

    let mut shutdown = pin!(shutdown_signal());
    let mut draw_at: Option<Instant> = None;
    let mut next_minute = Instant::now() + until_next_minute(Utc::now());

    loop {
        tokio::select! {
            biased;

            _ = &mut shutdown => break,

            result = &mut server => {
                result??;
                return Err("HTTP server stopped".into());
            }

            message = messages.recv() => {
                let Some(message) = message else {
                    return Err("MQTT event loop stopped".into());
                };
                let topic = message.topic();

                match state.apply(topic, message.payload()) {
                    Ok(Outcome::Updated) => {
                        draw_at.get_or_insert(Instant::now() + SETTLE);
                    },
                    Ok(Outcome::Older) => println!("{topic}: older than the data held"),
                    Ok(Outcome::Ignored) => {}
                    Err(error) => eprintln!("skipped {topic}: {error}"),
                }
                mqtt.ack(&message).await?;
            }

            () = until(draw_at) => {
                draw_at = None;
                drawer.refresh(&state, &config.renderer).await?;
            }

            // Check every minute to see if any time-based re-draws are needed
            () = sleep_until(next_minute) => {
                next_minute = Instant::now() + until_next_minute(Utc::now());
                draw_at = None;
                drawer.refresh(&state, &config.renderer).await?;
                mqtt.report_online(drawer.last_success).await?;
            }
        }
    }

    println!("shutting down");
    let _ = stop.send(());
    server.await??;
    mqtt.disconnect(drawer.last_success).await?;
    Ok(())
}

struct Drawer {
    shown: Option<Dashboard>,
    images: watch::Sender<Option<Arc<Rendered>>>,
    /// When the served image was last confirmed up to date.
    last_success: Option<DateTime<Utc>>,
}

impl Drawer {
    /// Draws the dashboard if it has changed since it was last drawn.
    async fn refresh(&mut self, state: &State, settings: &Settings) -> Result<(), JoinError> {
        let now = Utc::now();
        let dashboard = view(state, settings, now);
        if self.shown.as_ref() == Some(&dashboard) {
            self.last_success = Some(now);
            return Ok(());
        }

        let started = Instant::now();
        let to_draw = dashboard.clone();
        match task::spawn_blocking(move || render(&to_draw)).await? {
            Ok(rendered) => {
                println!(
                    "drew the dashboard: {} KB in {} ms",
                    rendered.png.len() / 1024,
                    started.elapsed().as_millis()
                );
                self.images.send_replace(Some(Arc::new(rendered)));
                self.shown = Some(dashboard);
                self.last_success = Some(now);
            }
            // `shown` is unchanged, so the next refresh tries again.
            Err(error) => eprintln!("can't draw the dashboard: {error}"),
        }
        Ok(())
    }
}

async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}

fn until_next_minute(now: DateTime<Utc>) -> Duration {
    // A leap second shows as more than 1000 ms into a second, so don't let
    // the subtraction go below zero.
    let into_minute = u64::from(now.second()) * 1000 + u64::from(now.timestamp_subsec_millis());
    Duration::from_millis(60_000_u64.saturating_sub(into_minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str) -> DateTime<Utc> {
        time.parse().unwrap()
    }

    #[test]
    fn waits_for_the_next_minute() {
        let cases = [
            ("2026-11-03T07:42:00Z", 60_000),
            ("2026-11-03T07:42:00.001Z", 59_999),
            ("2026-11-03T07:42:30Z", 30_000),
            ("2026-11-03T07:42:59.999Z", 1),
        ];
        for (now, millis) in cases {
            assert_eq!(
                until_next_minute(at(now)),
                Duration::from_millis(millis),
                "{now}"
            );
        }
    }

    #[tokio::test]
    async fn draws_only_when_the_dashboard_changes() {
        let settings = Settings {
            timezone: chrono_tz::Europe::London,
            tfl_poll_seconds: 60,
            weather_poll_seconds: 900,
            listen: ([127, 0, 0, 1], 8080).into(),
            refresh_seconds: 300,
        };
        let state = State::new(&Topics::new("home").unwrap());
        let mut drawer = Drawer {
            shown: None,
            images: watch::Sender::new(None),
            last_success: None,
        };
        let mut latest = drawer.images.subscribe();

        // The first look draws the dashboard, every panel waiting.
        drawer.refresh(&state, &settings).await.unwrap();
        assert!(latest.borrow_and_update().is_some());
        let drawn = drawer.last_success.unwrap();

        // Nothing has changed, so the second only confirms it.
        drawer.refresh(&state, &settings).await.unwrap();
        assert!(!latest.has_changed().unwrap());
        assert!(drawer.last_success.unwrap() >= drawn);
    }
}
