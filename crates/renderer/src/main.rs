use std::error::Error;
use std::path::PathBuf;
use std::pin::pin;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use chrono::Utc;
use nerve_core::mqtt::Connection;
use nerve_core::shutdown::shutdown_signal;
use nerve_core::topics::Topics;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, watch};
use tokio::task;
use tokio::time::{Instant, sleep_until};

use renderer::config;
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

    let images: watch::Sender<Option<Arc<Rendered>>> = watch::Sender::new(None);

    println!("serving http://{}/dashboard.png", listener.local_addr()?);
    let (stop, stopped) = oneshot::channel::<()>();
    let mut server = tokio::spawn(
        axum::serve(listener, http::router(images.subscribe()))
            .with_graceful_shutdown(async {
                let _ = stopped.await;
            })
            .into_future(),
    );

    let mut shutdown = pin!(shutdown_signal());
    let mut shown: Option<Dashboard> = None;
    let mut draw_at: Option<Instant> = None;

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
                let dashboard = view(&state, &config.renderer, Utc::now());
                if shown.as_ref() != Some(&dashboard) {
                    shown = Some(dashboard.clone());
                    let started = Instant::now();
                    match task::spawn_blocking(move || render(&dashboard)).await? {
                        Ok(rendered) => {
                            println!(
                                "drew the dashboard: {} KB in {} ms",
                                rendered.png.len() / 1024,
                                started.elapsed().as_millis()
                            );
                            images.send_replace(Some(Arc::new(rendered)));
                        },
                        Err(error) => {
                            eprintln!("can't draw the dashboard: {error}");
                            // Try again on the next change.
                            shown = None;
                        }
                    }
                }
            }
        }
    }

    println!("shutting down");
    let _ = stop.send(());
    server.await??;
    mqtt.disconnect(None).await?;
    Ok(())
}

async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => std::future::pending().await,
    }
}
