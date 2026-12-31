//! The watch on the frame rate beside the play, on a thread of its own: once a second it takes in how fast the game
//! draws, and has the graphics changed when the average leaves 30 to 60 (see [`super::graphics`]).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::graphics::Judge;
use super::options;
use crate::bridge::Bridge;
use crate::logging::Logger;
use crate::{log_debug, log_info, log_warning};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.graphics");

/// How often the frame rate is taken in.
const EVERY: Duration = Duration::from_secs(1);

/// The watch; it ends when dropped.
pub struct Watch {
    /// whether it is to go on
    going: Arc<AtomicBool>,
    /// whether the world is being played now (a menu or a loading screen is no measure)
    playing: Arc<AtomicBool>,
}

impl Watch {
    /// Starts watching the game behind `bridge`, whose graphics' step is kept in `state_dir`.
    pub fn start(bridge: Bridge, state_dir: &Path, full_screen: bool) -> Watch {
        let watch = Watch { going: Arc::new(AtomicBool::new(true)), playing: Arc::new(AtomicBool::new(false)) };
        let (going, playing) = (watch.going.clone(), watch.playing.clone());
        let mut judge = Judge::new(state_dir);
        let _ = std::thread::Builder::new().name("palbot-graphics".into()).spawn(move || {
            // (The process whose graphics were set: a game started again is set anew.)
            let mut set = 0;
            while going.load(Ordering::Relaxed) {
                std::thread::sleep(EVERY);
                let Ok(ping) = bridge.ping() else {
                    judge.pause();
                    continue;
                };
                let changed = if ping.pid != set {
                    judge.pause();
                    true
                } else if playing.load(Ordering::Relaxed) {
                    log_debug!(LOG, "{:.0} frames a second", ping.fps);
                    judge.second(ping.fps, Instant::now()).inspect(|average| log_info!(LOG, "{average:.0} frames a second on average: the graphics change")).is_some()
                } else {
                    judge.pause();
                    false
                };
                if !changed {
                    continue;
                }
                match options::graphics(&bridge, judge.rung(), full_screen) {
                    Ok(now) => {
                        set = ping.pid;
                        log_info!(LOG, "graphics: {now}");
                    }
                    Err(e) => log_warning!(LOG, "the graphics could not be set: {e}"),
                }
            }
        });
        watch
    }

    /// Tells whether the world is being played now.
    pub fn playing(&self, now: bool) {
        self.playing.store(now, Ordering::Relaxed);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.going.store(false, Ordering::Relaxed);
    }
}
