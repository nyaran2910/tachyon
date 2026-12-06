//! Tachyon core: everything that does not touch the OS.
//!
//! This crate compiles and tests on any platform (`cargo test -p tachyon-core`),
//! which keeps the tricky state machines (keymap engine, language detection,
//! layout math) verifiable without a Windows machine.

pub mod action;
pub mod commands;
pub mod config;
pub mod engine;
pub mod fuzzy;
pub mod keys;
pub mod lang;
pub mod layout;
pub mod presets;
pub mod snippets;

pub use action::Action;
pub use config::Config;
