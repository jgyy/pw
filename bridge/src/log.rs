//! The bridge's log: lines on the standard error the bot started the game with (its `game.log`). The game is
//! sandboxed: it may write to a file handed to it open, but could not open one of the bot's itself.

use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

/// Writes one line.
pub fn line(args: std::fmt::Arguments) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let _ = writeln!(std::io::stderr().lock(), "{}.{:03} palbridge: {args}", now / 1000, now % 1000);
}

/// Writes a line to the bridge's log, `format!`-style.
#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::log::line(format_args!($($t)*)) };
}
