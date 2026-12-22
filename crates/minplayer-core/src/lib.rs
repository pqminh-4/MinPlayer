//! Framework-agnostic Rust Media Engine for MinPlayer (SQLite WAL + Lofty + FFmpeg + LRCLIB + Axum).

pub mod db;
pub mod lrc;
pub mod media;
pub mod models;
pub mod online;
pub mod server;
pub mod updater;
