//! Sonder Tide's recording engine and local library.
//!
//! This crate has no Tauri dependency. It owns native capture adapters, the
//! compositor, FFmpeg encoding, SQLite metadata, and whisper.cpp integration so
//! that all of it can be exercised with synthetic sources in tests.

pub mod capture;
pub mod compose;
pub mod config;
pub mod encode;
pub mod engine;
pub mod frame;
pub mod library;
pub mod media;
pub mod service;
pub mod transcript;
