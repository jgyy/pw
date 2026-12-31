#![deny(warnings)]
#![deny(missing_docs)]
#![deny(clippy::unwrap_used)]
#![deny(clippy::expect_used)]
#![deny(clippy::missing_docs_in_private_items)]
//! A bot that plays Palworld on macOS.
//!
//! The game runs with a small library inserted (`bridge/`): it reports what the bot asks to see (the game's objects,
//! their values, the menus on screen) and carries out what a player could do (keys, looking about, pressing a menu's
//! buttons). Every decision is made here, in Rust:
//!
//! - `bridge` talks to the game: the HTTP client and the models of what it answers,
//! - `play` plays: the menus, and what a character does in the world,
//! - `host` keeps the game going: starting it, its display, sound and graphics, crashes, the background service.

pub(crate) mod base;
pub(crate) mod bridge;
pub mod cli;
pub(crate) mod host;
pub(crate) mod logging;
pub(crate) mod play;
