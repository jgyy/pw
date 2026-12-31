//! Small helpers every module uses: reading the bridge's JSON leniently, and stopping cleanly on Ctrl+C or SIGTERM.

pub mod lenient;
pub mod signals;
pub mod value;

pub use signals::{install_handlers, sleep, stopped, Interrupted};
pub use value::JsonExt;

/// The user's home directory.
pub fn home() -> std::path::PathBuf {
    std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("/"))
}

/// Where the bot keeps its logs and what it learns, unless `--log-dir` says otherwise.
pub fn default_state_dir() -> std::path::PathBuf {
    home().join("Library/Application Support/palbot")
}
