//! Small helpers every module uses: reading the bridge's JSON leniently, and stopping cleanly on Ctrl+C or SIGTERM.

pub mod laps;
pub mod lenient;
pub mod signals;
pub mod value;

pub use signals::{install_handlers, sleep, stopped, Interrupted};
pub use value::JsonExt;

/// How many times as fast as by itself the game runs (the bridge takes 1 and 2): what is measured by the game's clock takes that much less.
pub const FASTER: u64 = 2;

/// The user's home directory.
pub fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/"))
}

/// Where the bot keeps its logs and what it learns, unless `--log-dir` says otherwise.
pub fn default_state_dir() -> std::path::PathBuf {
    home().join("Library/Application Support/palbot")
}

/// The names met so far, for [`named`].
static NAMES: std::sync::Mutex<std::collections::BTreeSet<&'static str>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// A name of the game's that is kept as long as the bot runs, so that it can stand where the bot's own names do. Each is
/// kept once, and the game has only so many.
pub fn named(name: &str) -> &'static str {
    let mut names = NAMES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(known) = names.get(name) {
        return known;
    }
    let kept: &'static str = Box::leak(name.to_string().into_boxed_str());
    names.insert(kept);
    kept
}
