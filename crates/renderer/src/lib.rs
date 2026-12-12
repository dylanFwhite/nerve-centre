//! The renderer's parts, as a library: `main.rs` runs them as a service,
//! and tests and examples can use them directly.

pub mod colours;
pub mod config;
pub mod draw;
pub mod fonts;
pub mod http;
pub mod icons;
pub mod raster;
pub mod render;
pub mod state;
pub mod svg;
pub mod view;
