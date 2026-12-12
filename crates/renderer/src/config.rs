//! renderer's settings: the shared `[mqtt]` section plus `[renderer]`.

use chrono_tz::Tz;
use nerve_core::config::MqttConfig;
use serde::Deserialize;
use std::net::SocketAddr;

#[derive(Deserialize)]
pub struct Config {
    pub mqtt: MqttConfig,
    pub renderer: Settings,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Settings {
    pub timezone: Tz,
    /// Poller intervals - Used to judge staleness.
    pub tfl_poll_seconds: u64,
    pub weather_poll_seconds: u64,
    pub listen: SocketAddr,
    pub refresh_seconds: u64,
}
