//! Starting and stopping Palworld: the Mac App Store's build, run directly so that the bridge can be inserted into it.
//!
//! - One game at a time: nothing is started while a game runs (the bot attaches to it instead).
//! - The game outlives the bot (a bot started again attaches to it): it runs in a session of its own.
//! - Only a game the bot started is ever stopped: its process id is kept in `game.pid`. One the user started by hand is
//!   theirs, and has no bridge in it: the bot says so and leaves it alone.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::mac::process;
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.launch");

/// The game's executable inside its application.
const EXECUTABLE: &str = "Contents/MacOS/Palworld";
/// The bridge library's file name.
const BRIDGE: &str = "libpalbridge.dylib";

/// Why the game could not be started or stopped.
#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    /// The game is not installed where looked for.
    #[error("Palworld is not at {0} (set --game or PALWORLD_APP)")]
    NoGame(PathBuf),
    /// The bridge library was not built.
    #[error("the bridge library is not at {0} (cargo build --release --workspace)")]
    NoBridge(PathBuf),
    /// A game runs that the bot did not start.
    #[error("Palworld (pid {0}) was not started by the bot: quit it first, the bot starts its own")]
    NotOurs(i32),
    /// The game would not go.
    #[error("the game (pid {0}) is still running after being told to stop")]
    Stays(i32),
    /// Starting failed.
    #[error("could not start the game: {0}")]
    Io(#[from] std::io::Error),
}

/// Where things are, and how the game is started.
#[derive(Debug, Clone)]
pub struct Launcher {
    /// the game's application (`/Applications/Palworld.app`)
    pub app: PathBuf,
    /// the bridge library to insert into the game
    pub bridge: PathBuf,
    /// the bot's state folder (logs, the game's process id)
    pub state_dir: PathBuf,
    /// the bridge's port
    pub port: u16,
    /// start the game full screen
    pub full_screen: bool,
}

/// The game's application unless told otherwise: `$PALWORLD_APP`, else where the App Store puts it.
pub fn default_app() -> PathBuf {
    std::env::var_os("PALWORLD_APP").filter(|p| !p.is_empty()).map_or_else(|| PathBuf::from("/Applications/Palworld.app"), PathBuf::from)
}

/// The bridge library beside the bot's own program.
pub fn default_bridge() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(BRIDGE))).unwrap_or_else(|| PathBuf::from("target/release").join(BRIDGE))
}

/// The pids of the running games.
pub fn game_pids() -> Vec<i32> {
    process::pids().into_iter().filter(|pid| process::executable(*pid).is_some_and(|p| p.ends_with(EXECUTABLE))).collect()
}

/// Where the process id of the game the bot started is kept.
fn pid_file(state_dir: &Path) -> PathBuf {
    state_dir.join("game.pid")
}

/// Whether the game `pid` is one the bot started.
pub fn ours(state_dir: &Path, pid: i32) -> bool {
    fs::read_to_string(pid_file(state_dir)).is_ok_and(|text| text.trim() == pid.to_string())
}

impl Launcher {
    /// Starts the game; its pid. One that runs already is attached to when it is the bot's.
    pub fn start(&self) -> Result<i32, LaunchError> {
        if let Some(&pid) = game_pids().first() {
            return if ours(&self.state_dir, pid) { Ok(pid) } else { Err(LaunchError::NotOurs(pid)) };
        }
        let exe = self.app.join(EXECUTABLE);
        if !exe.exists() {
            return Err(LaunchError::NoGame(self.app.clone()));
        }
        if !self.bridge.exists() {
            return Err(LaunchError::NoBridge(self.bridge.clone()));
        }
        fs::create_dir_all(&self.state_dir)?;
        let out = fs::File::create(self.state_dir.join("game.log"))?;
        let mut command = Command::new(&exe);
        command.env("DYLD_INSERT_LIBRARIES", std::path::absolute(&self.bridge)?).env("PALBOT_PORT", self.port.to_string());
        if self.full_screen {
            command.arg("-FullScreen");
        }
        command.stdin(Stdio::null()).stdout(out.try_clone()?).stderr(out);
        // SAFETY: setsid is one of the few calls allowed between a fork and an exec.
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            })
        };
        let mut child = command.spawn()?;
        let pid = child.id() as i32;
        fs::write(pid_file(&self.state_dir), pid.to_string())?;
        log_info!(LOG, "started the game (pid {pid})");
        // Reaped when it exits, so that it does not linger as a zombie of the bot's.
        let _ = std::thread::Builder::new().name("palbot-reaper".into()).spawn(move || child.wait());
        Ok(pid)
    }

    /// Stops the game the bot started, if it runs: SIGTERM, then SIGKILL after `grace`; whether one ran.
    pub fn stop(&self, grace: Duration) -> Result<bool, LaunchError> {
        let Some(&pid) = game_pids().first() else { return Ok(false) };
        if !ours(&self.state_dir, pid) {
            return Err(LaunchError::NotOurs(pid));
        }
        log_info!(LOG, "stopping the game (pid {pid})");
        for (signal, wait) in [(libc::SIGTERM, grace), (libc::SIGKILL, Duration::from_secs(10))] {
            // SAFETY: kill only sends a signal, to a process just seen to be the game the bot started.
            unsafe { libc::kill(pid, signal) };
            let asked = Instant::now();
            while asked.elapsed() < wait {
                if !game_pids().contains(&pid) {
                    return Ok(true);
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        Err(LaunchError::Stays(pid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_told() {
        let dir = tempfile::tempdir().unwrap();
        let launcher = Launcher { app: dir.path().join("Palworld.app"), bridge: dir.path().join(BRIDGE), state_dir: dir.path().join("state"), port: 15542, full_screen: true };
        if game_pids().is_empty() {
            assert!(matches!(launcher.start(), Err(LaunchError::NoGame(_))));
            assert!(!launcher.stop(Duration::ZERO).unwrap());
        } else {
            // (A game that runs is another state folder's: it is neither attached to nor stopped.)
            assert!(matches!(launcher.start(), Err(LaunchError::NotOurs(_))));
            assert!(matches!(launcher.stop(Duration::ZERO), Err(LaunchError::NotOurs(_))));
        }
    }

    #[test]
    fn only_the_game_the_bot_started_is_its_own() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!ours(dir.path(), 42));
        fs::write(pid_file(dir.path()), "42\n").unwrap();
        assert!(ours(dir.path(), 42) && !ours(dir.path(), 4));
    }
}
