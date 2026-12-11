//! The settings window (component 15): `daemon_client` is its only connection to the daemon, `model` is what it
//! knows and does, `app` puts them behind the Slint screens in `ui/`.

pub mod app;
pub mod daemon_client;
pub mod model;
pub mod text;
