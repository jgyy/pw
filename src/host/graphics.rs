//! The graphics kept such that the game draws 30 to 60 frames a second on average: under 30 they go a step down, over
//! 60 a step up. (What costs the most is the size of the picture: measured on an M2 Pro on the preset Low, 26 frames a
//! second at 4112 pixels across, 45 at 2056, 60 at 1920; the render scale made next to no difference.)
//!
//! A step that turned out too dear is not tried again for a while, so that the picture does not go up and down for ever.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::base::lenient;

/// The least average frame rate accepted.
pub const LEAST: f64 = 30.0;
/// The average frame rate above which there is room for better graphics.
pub const MOST: f64 = 60.0;
/// How many of the latest seconds the average is taken over.
const SECONDS: usize = 15;
/// How many seconds after a change are not counted (the game builds what the new graphics need).
const SETTLE: usize = 4;
/// How long a step that was too dear is not tried again.
const DEAR: Duration = Duration::from_secs(20 * 60);

/// A step of the ladder: one of the game's presets, and how wide the picture is, as a share of the screen's width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rung {
    /// the game's preset (`EPalOptionGraphicsLevel`)
    pub preset: &'static str,
    /// the picture's width as a share of the screen's
    pub width: f64,
}

/// The ladder, from the cheapest to the best.
pub const LADDER: [Rung; 12] = [
    Rung { preset: "VeryLow", width: 0.31 },
    Rung { preset: "VeryLow", width: 0.39 },
    Rung { preset: "Low", width: 0.39 },
    Rung { preset: "Low", width: 0.47 },
    Rung { preset: "Medium", width: 0.47 },
    Rung { preset: "Low", width: 0.62 },
    Rung { preset: "Medium", width: 0.62 },
    Rung { preset: "High", width: 0.62 },
    Rung { preset: "VeryHigh", width: 0.62 },
    Rung { preset: "High", width: 0.93 },
    Rung { preset: "VeryHigh", width: 0.93 },
    Rung { preset: "VeryHigh", width: 1.0 },
];
/// The step started from the first time.
const FIRST: usize = 3;

/// What is kept on disk: the step the graphics stand at.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// the step's place in the ladder
    #[serde(deserialize_with = "lenient::int_opt")]
    rung: Option<i64>,
}

/// Judges the frame rate and says when the graphics are to change.
#[derive(Debug)]
pub struct Judge {
    /// the step the graphics stand at
    rung: usize,
    /// the frame rates of the latest seconds
    seconds: Vec<f64>,
    /// how many seconds are still not counted
    settling: usize,
    /// the step that was too dear, and when that was found
    dear: Option<(usize, Instant)>,
    /// where the step is kept
    file: PathBuf,
}

impl Judge {
    /// A judge that goes on from the step kept in `state_dir`.
    pub fn new(state_dir: &Path) -> Judge {
        let file = state_dir.join("graphics.json");
        let kept: Kept = std::fs::read(&file).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default();
        let rung = kept.rung.and_then(|r| usize::try_from(r).ok()).filter(|r| *r < LADDER.len()).unwrap_or(FIRST);
        Judge { rung, seconds: Vec::new(), settling: SETTLE, dear: None, file }
    }

    /// The step the graphics are to stand at.
    pub fn rung(&self) -> Rung {
        LADDER[self.rung]
    }

    /// Starts counting anew (a loading screen, a menu: no measure of play).
    pub fn pause(&mut self) {
        self.seconds.clear();
        self.settling = SETTLE;
    }

    /// Takes in the frame rate of the last second of play. When the average asks for other graphics: the average, and
    /// [`Judge::rung`] is the new step.
    pub fn second(&mut self, fps: f64, now: Instant) -> Option<f64> {
        if self.settling > 0 {
            self.settling -= 1;
            return None;
        }
        self.seconds.push(fps);
        if self.seconds.len() < SECONDS {
            return None;
        }
        let average = self.seconds.iter().sum::<f64>() / self.seconds.len() as f64;
        self.seconds.remove(0);
        let next = if average < LEAST && self.rung > 0 {
            self.dear = Some((self.rung, now));
            self.rung - 1
        } else if average > MOST && self.rung + 1 < LADDER.len() && !self.dear.is_some_and(|(rung, at)| rung == self.rung + 1 && now - at < DEAR) {
            self.rung + 1
        } else {
            return None;
        };
        self.rung = next;
        self.pause();
        if let Ok(text) = serde_json::to_string(&Kept { rung: Some(next as i64) }) {
            let _ = std::fs::write(&self.file, text);
        }
        Some(average)
    }
}

/// The screen size nearest to `share` of the widest one offered.
pub fn size(offered: &[(i64, i64)], share: f64) -> Option<(i64, i64)> {
    let wanted = offered.iter().map(|s| s.0).max()? as f64 * share;
    offered.iter().copied().min_by(|a, b| (a.0 as f64 - wanted).abs().total_cmp(&(b.0 as f64 - wanted).abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays for `n` seconds at `fps`; the averages at which the graphics changed.
    fn play(judge: &mut Judge, fps: f64, n: usize, now: Instant) -> Vec<f64> {
        (0..n).filter_map(|_| judge.second(fps, now)).collect()
    }

    #[test]
    fn the_graphics_follow_the_average() {
        let dir = tempfile::tempdir().unwrap();
        let now = Instant::now();
        let mut judge = Judge::new(dir.path());
        assert_eq!(judge.rung(), LADDER[FIRST]);
        assert!(play(&mut judge, 45.0, 100, now).is_empty(), "between 30 and 60 they stay");
        judge.pause();
        assert_eq!(play(&mut judge, 25.0, SETTLE + SECONDS, now), [25.0]);
        assert_eq!(judge.rung(), LADDER[FIRST - 1]);
        // The step just found too dear is not gone back to at once, but in time.
        assert!(play(&mut judge, 90.0, 60, now).is_empty());
        assert_eq!(play(&mut judge, 90.0, 1, now + DEAR), [90.0]);
        assert_eq!(judge.rung(), LADDER[FIRST]);
        assert_eq!(Judge::new(dir.path()).rung(), LADDER[FIRST], "kept on disk");
        play(&mut judge, 200.0, 1000, now + DEAR * 2);
        assert_eq!(judge.rung(), LADDER[LADDER.len() - 1]);
        play(&mut judge, 5.0, 1000, now + DEAR * 2);
        assert_eq!(judge.rung(), LADDER[0]);
    }

    #[test]
    fn one_slow_second_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let mut judge = Judge::new(dir.path());
        for i in 0..200 {
            assert!(judge.second(if i % 10 == 0 { 8.0 } else { 45.0 }, Instant::now()).is_none());
        }
    }

    #[test]
    fn sizes_are_those_the_game_offers() {
        let offered = [(1280, 827), (1366, 883), (1600, 1034), (1920, 1241), (2560, 1655), (3840, 2482), (4112, 2658)];
        let widths: Vec<i64> = [0.31, 0.39, 0.47, 0.62, 0.93, 1.0].iter().map(|s| size(&offered, *s).unwrap().0).collect();
        assert_eq!(widths, [1280, 1600, 1920, 2560, 3840, 4112]);
        assert!(size(&[], 0.5).is_none());
    }
}
