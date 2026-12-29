//! The bulletin board's server, as a library so it can run on its own (`main.rs`)
//! or inside the desktop app.
pub mod api;
pub mod board;
pub mod canvas;
pub mod config;
pub mod db;
pub mod gate;
pub mod server;
pub mod sources;
pub mod sync;
pub mod task;
