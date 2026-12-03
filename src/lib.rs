//! Gloss: the window (app, theme, ui) on top of gloss-core.
pub mod app;
pub mod chat;
pub mod speak;
pub mod teach;
pub mod theme;
pub mod ui;
#[cfg(windows)]
pub mod voice;
pub mod web;
pub use gloss_core as core;
