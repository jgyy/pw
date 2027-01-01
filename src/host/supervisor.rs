//! Keeps the game and the bot going: starts the game (or attaches to the one the bot started before), sets its options,
//! plays step by step, and starts a game again that crashed or hangs.

use std::time::{Duration, Instant};

use super::launch::{self, LaunchError, Launcher};
use super::options;
use super::watch::Watch;
use crate::base::{sleep, stopped, Interrupted};
use crate::bridge::{Bridge, BridgeError};
use crate::logging::Logger;
use crate::play::{Player, Step};
use crate::{log_debug, log_info, log_warning};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.supervisor");

/// A game drawing no frame for this long is started again.
const HANG: Duration = Duration::from_secs(60);
/// How long a start may take before the bridge answers.
const START: Duration = Duration::from_secs(120);
/// How long the game is given to go when it is told to.
pub const GRACE: Duration = Duration::from_secs(10);
/// The pause between two steps that did something.
const PACE: Duration = Duration::from_millis(30);
/// The pause after a step that only waited.
const WAIT: Duration = Duration::from_millis(250);
/// How long the character may take to come down to the ground when the bot is told to stop.
const LANDS: Duration = Duration::from_secs(10);
/// How many starts within [`STARTS_IN`] are too many: something is wrong that starting again does not mend.
const STARTS: usize = 6;
/// The span those are counted in.
const STARTS_IN: Duration = Duration::from_secs(15 * 60);

/// Why the bot stopped playing.
#[derive(Debug, thiserror::Error)]
pub enum Stop {
    /// It was told to.
    #[error("interrupted")]
    Interrupted(#[from] Interrupted),
    /// The game could not be started or stopped.
    #[error(transparent)]
    Launch(#[from] LaunchError),
    /// A world is open that is not the bot's.
    #[error("the game is in the world \"{0}\", which is not the bot's: leave it for the title, or end the game (palbot stop), and run the bot again")]
    Elsewhere(String),
    /// The game keeps failing.
    #[error("the game was started {STARTS} times in {} minutes and never lasted: see game.log", STARTS_IN.as_secs() / 60)]
    KeepsFailing,
}

/// The supervisor.
pub struct Supervisor {
    /// how the game is started
    pub launcher: Launcher,
    /// the connection to it
    pub bridge: Bridge,
    /// the player
    pub player: Player,
    /// stop after so many steps
    pub max_steps: Option<u64>,
}

impl Supervisor {
    /// Plays until told to stop (or `max_steps` are done), and then until the character stands on the ground.
    pub fn run(&mut self) -> Result<(), Stop> {
        let ended = self.play();
        let since = Instant::now();
        while matches!(ended, Err(Stop::Interrupted(_))) && since.elapsed() < LANDS && self.player.aloft() {
            if let Err(e) = self.player.step() {
                log_debug!(LOG, "landing: {e}");
            }
            std::thread::sleep(PACE);
        }
        ended
    }

    /// Plays until told to stop (or `max_steps` are done).
    fn play(&mut self) -> Result<(), Stop> {
        let watch = Watch::start(self.bridge.clone(), &self.launcher.state_dir, self.launcher.full_screen);
        let mut starts: Vec<Instant> = Vec::new();
        let mut steps = 0;
        // (The game's process whose options were set, its last frame count, and when that last changed.)
        let (mut set, mut last, mut alive) = (0, -1, Instant::now());
        let mut limit = START;
        while self.max_steps.is_none_or(|most| steps < most) {
            if stopped() {
                return Err(Interrupted.into());
            }
            if launch::game_pids().is_empty() {
                starts.retain(|at| at.elapsed() < STARTS_IN);
                if starts.len() >= STARTS {
                    return Err(Stop::KeepsFailing);
                }
                if last >= 0 {
                    log_warning!(LOG, "the game is gone: starting it again");
                }
                starts.push(Instant::now());
                self.launcher.start()?;
                self.player.leave();
                watch.playing(false);
                (last, alive, limit) = (-1, Instant::now(), START);
            }
            match self.bridge.ping() {
                Ok(ping) if ping.frame != last && ping.ready => (last, alive, limit) = (ping.frame, Instant::now(), HANG),
                Ok(_) | Err(_) if alive.elapsed() > limit => {
                    log_warning!(LOG, "the game has drawn nothing for {} s: starting it again", limit.as_secs());
                    self.launcher.stop(GRACE)?;
                    continue;
                }
                Ok(_) => {}
                Err(e) => {
                    log_debug!(LOG, "{e}");
                    watch.playing(false);
                    // (A game that runs without the bridge is not the bot's to wait for.)
                    self.launcher.start()?;
                    sleep(WAIT)?;
                    continue;
                }
            }
            if let Some(&pid) = launch::game_pids().first().filter(|pid| **pid != set) {
                match options::full_volume(&self.bridge) {
                    Ok(volume) => {
                        log_info!(LOG, "in-game volume: {:.0}%", volume * 100.0);
                        set = pid;
                    }
                    Err(e) => log_debug!(LOG, "the volume cannot be set yet: {e}"),
                }
            }
            if self.player.stuck() {
                log_warning!(LOG, "the game is stuck in a menu or a loading screen: starting it again");
                self.launcher.stop(GRACE)?;
                continue;
            }
            steps += 1;
            let step = self.player.step();
            watch.playing(self.player.in_world);
            if let Some(other) = self.player.elsewhere() {
                return Err(Stop::Elsewhere(other.to_string()));
            }
            match step {
                Ok(Step::Acted) => sleep(PACE)?,
                Ok(Step::Waited) => sleep(WAIT)?,
                Err(BridgeError::Unavailable(e)) => {
                    log_debug!(LOG, "the game does not answer: {e}");
                    sleep(WAIT)?;
                }
                Err(e) => {
                    log_warning!(LOG, "{e}");
                    sleep(WAIT)?;
                }
            }
        }
        Ok(())
    }
}
