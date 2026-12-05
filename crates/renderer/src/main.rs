use std::error::Error;
use std::path::PathBuf;
use std::pin::pin;
use std::process::ExitCode;

use chrono::Utc;
use nerve_core::mqtt::Connection;
use nerve_core::shutdown::shutdown_signal;
use nerve_core::topics::Topics;

use renderer::config;
use renderer::state::{Outcome, State};
use renderer::view::{Chip, Dashboard, Freshness, Panel, view};

const SERVICE: &str = "renderer";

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

    let topics = Topics::new(&config.mqtt.topic_root)?;
    let mut state = State::new(&topics);
    let (mqtt, mut messages) =
        Connection::subscribe(&config.mqtt, SERVICE, State::filters(&topics))?;

    let mut shutdown = pin!(shutdown_signal());
    let mut shown: Option<Dashboard> = None;

    loop {
        tokio::select! {
            biased;

            _ = &mut shutdown => break,

            message = messages.recv() => {
                let Some(message) = message else {
                    return Err("MQTT event loop stopped".into());
                };
                let topic = message.topic();

                match state.apply(topic, message.payload()) {
                    Ok(Outcome::Updated) => {
                        let dashboard = view(&state, &config.renderer, Utc::now());
                        if shown.as_ref() != Some(&dashboard) {
                            print(&dashboard);
                            shown = Some(dashboard);
                        }
                    },
                    Ok(Outcome::Older) => println!("{topic}: older than the data held"),
                    Ok(Outcome::Ignored) => {}
                    Err(error) => eprintln!("skipped {topic}: {error}"),
                }
                mqtt.ack(&message).await?;
            }
        }
    }

    println!("shutting down");
    mqtt.disconnect(None).await?;
    Ok(())
}

/// Prints the dashboard as text
fn print(dashboard: &Dashboard) {
    print_panel("tube", &dashboard.board, |rows| {
        for row in rows {
            let level = format!("{:?}", row.level);
            println!("  {:<20} {level:<8} {}", row.name, row.text);
        }
    });

    print_panel("Weather", &dashboard.weather, |weather| {
        let night = if weather.night { " (night)" } else { "" };
        println!("  {}  {}{night}", weather.temp, weather.summary);
        println!("  {}", weather.range);
        println!("  {}", weather.wind);
        let hours: Vec<String> = weather
            .hours
            .iter()
            .map(|hour| format!("{} {} {}%", hour.label, hour.temp, hour.rain_chance))
            .collect();
        println!("  {}", hours.join(" | "));
        if let Some(note) = &weather.note {
            println!("  {note}");
        }
    });

    print_panel("This week", &dashboard.week, |days| {
        for day in days {
            let chips: Vec<String> = day
                .chips
                .iter()
                .map(|chip| match chip {
                    Chip::Works { name, level, .. } => format!("{name} ({level:?})"),
                    Chip::More { text } => text.clone(),
                })
                .collect();
            let chips = if chips.is_empty() {
                "-".to_string()
            } else {
                chips.join(", ")
            };
            println!("  {:<7} {chips}", day.label);
        }
    });
    println!();
}

fn print_panel<T>(title: &str, panel: &Panel<T>, body: impl FnOnce(&T)) {
    match panel {
        Panel::Waiting => println!("{title}: waiting for data"),
        Panel::Ready { data, freshness } => {
            match freshness {
                Freshness::Fresh { changed } => println!("{title} (changed {changed})"),
                Freshness::Stale { since: Some(since) } => {
                    println!("{title} (NO UPDATE SINCE {since}")
                }
                Freshness::Stale { since: None } => println!("{title} (NO UPDATE)"),
            }
            body(data)
        }
    }
}
