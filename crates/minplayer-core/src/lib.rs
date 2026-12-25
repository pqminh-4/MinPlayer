//! Framework-agnostic Rust Media Engine for MinPlayer (SQLite WAL + Lofty + FFmpeg/FFprobe + LRCLIB + Ed25519 Updater).

pub mod db;
pub mod lrc;
pub mod media;
pub mod models;
pub mod online;
pub mod paths;
pub mod smart_playlist;
pub mod updater;
