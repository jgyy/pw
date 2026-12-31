//! Walking, as a player does: along the way the game's own navigation finds, by holding the keys to run towards where
//! the character looks. The way is found anew every few moments, so that a character that slipped off it goes on from
//! where it is. One that does not get ahead jumps and steps aside; one that moves but gets no nearer (on top of a wall,
//! where no way leads down) breaks out in one direction after another; when none of that helps it gives up.

use std::time::{Duration, Instant};

use serde_json::json;

use super::senses::Me;
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.walk");

/// How long each order holds unless it is renewed.
const HOLD: u64 = 400;
/// How often the way is found anew.
const PLAN: Duration = Duration::from_millis(1500);
/// How near a corner of the way counts as reached.
const CORNER: f64 = 90.0;
/// How far from the goal the character still runs.
const RUN: f64 = 500.0;
/// How far it must have got to count as moving, and in what time.
const MOVED: (f64, Duration) = (60.0, Duration::from_millis(900));
/// How much nearer it must have come to count as getting ahead, and in what time.
const NEARER: (f64, Duration) = (150.0, Duration::from_secs(5));
/// The directions it breaks out in, from straight towards the goal, in degrees; after the last it gives up.
const OUT: [f64; 7] = [0.0, 60.0, -60.0, 120.0, -120.0, 180.0, 0.0];
/// How long it keeps to each of them.
const OUTWARD: Duration = Duration::from_millis(2200);
/// How far off a way is known to its end.
const KNOWN: f64 = 8000.0;
/// How far from its goal a way may end, along the ground and in height.
const SHORT: (f64, f64) = (260.0, 260.0);
/// How far it looks down while walking, in degrees.
const PITCH: f64 = -12.0;

/// How a walk goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// on the way
    Walking,
    /// near enough
    There,
    /// it cannot be got to from here
    Stuck,
}

/// A walk to one place after another.
#[derive(Debug, Default)]
pub struct Walker {
    /// where to
    goal: Option<Place>,
    /// the corners still ahead
    way: Vec<Place>,
    /// when the way was found
    planned: Option<Instant>,
    /// where the character last moved on, and when
    moved: Option<(Place, Instant)>,
    /// how often it stood still since it last moved on
    still: u32,
    /// how near it has come, and when
    nearest: Option<(f64, Instant)>,
    /// the way it breaks out (a yaw), and until when
    out: Option<(f64, Instant)>,
    /// how often it broke out
    outs: usize,
}

/// How far it is to `goal` from `at` along these corners, and from the last of them straight on.
fn length(at: Place, way: &[Place], goal: Place) -> f64 {
    let ends = std::iter::once(at).chain(way.iter().copied()).zip(way.iter().copied().chain(std::iter::once(goal)));
    ends.map(|(a, b)| a.far(b)).sum()
}

/// The way the game's navigation finds from one place to another: its corners (none when it finds none).
fn way(bridge: &Bridge, me: &Me, goal: Place) -> Result<Vec<Place>, BridgeError> {
    let args = json!({ "WorldContextObject": me.body, "PathStart": me.at.vector(), "PathEnd": goal.vector() });
    let found = match bridge.call("default:NavigationSystemV1", "FindPathToLocationSynchronously", args) {
        Ok(found) => found,
        Err(BridgeError::Refused(_)) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let Some(path) = reference(&found["return"]) else { return Ok(Vec::new()) };
    let corners = bridge.get(&path, &["PathPoints"])?;
    // (The first corner is where the character stands.)
    Ok(corners.first().map(|all| all.list().iter().skip(1).filter_map(Place::read).collect()).unwrap_or_default())
}

/// Whether the way found to a place comes near enough to it to take it or strike it. (Of what is far off only the way's
/// beginning is known: it counts as reached.)
pub fn reaches(bridge: &Bridge, me: &Me, goal: Place) -> Result<bool, BridgeError> {
    if me.at.far(goal) > KNOWN {
        return Ok(true);
    }
    Ok(way(bridge, me, goal)?.last().is_some_and(|end| end.flat(goal) < SHORT.0 && (end.z - goal.z).abs() < SHORT.1))
}

/// Whether the character stands where the game's navigation knows no ground (on a rock, in a crack): then no way leads
/// from there to anywhere, and that says nothing about what it wants to go to.
pub fn astray(bridge: &Bridge, me: &Me) -> Result<bool, BridgeError> {
    let args = json!({ "WorldContextObject": me.body, "Point": me.at.vector(), "QueryExtent": { "X": 60.0, "Y": 60.0, "Z": 200.0 } });
    Ok(!bridge.call("default:NavigationSystemV1", "K2_ProjectPointToNavigation", args)?["return"].flag())
}

/// The height of the ground the navigation knows at each of these places (none where it knows none).
pub fn ground(bridge: &Bridge, me: &Me, at: &[Place]) -> Result<Vec<Option<f64>>, BridgeError> {
    let args = |p: &Place| json!({ "WorldContextObject": me.body, "Point": p.vector(), "QueryExtent": { "X": 60.0, "Y": 60.0, "Z": 500.0 } });
    let told = bridge.ask(&at.iter().map(|p| Ask::call("default:NavigationSystemV1", "K2_ProjectPointToNavigation", args(p))).collect::<Vec<_>>())?;
    Ok(told.iter().map(|v| v["return"].flag().then(|| v["ProjectedLocation"]["Z"].float())).collect())
}

impl Walker {
    /// Stands still.
    pub fn stop(&mut self, bridge: &Bridge) -> Result<(), BridgeError> {
        *self = Walker::default();
        bridge.input(&[Input::Stop])
    }

    /// Goes on towards `goal` until within `near` of it (on the ground).
    pub fn to(&mut self, bridge: &Bridge, me: &Me, goal: Place, near: f64) -> Result<Progress, BridgeError> {
        let now = Instant::now();
        if self.goal.is_none_or(|old| old.far(goal) > 200.0) {
            *self = Walker { goal: Some(goal), ..Walker::default() };
        }
        if me.at.flat(goal) <= near {
            self.stop(bridge)?;
            return Ok(Progress::There);
        }
        if self.planned.is_none_or(|at| now - at > PLAN) {
            self.way = way(bridge, me, goal)?;
            self.planned = Some(now);
        }
        while self.way.len() > 1 && me.at.flat(self.way[0]) < CORNER {
            self.way.remove(0);
        }
        if let Some((yaw, until)) = self.out {
            if now < until {
                // (Jumping as it goes: what holds it there is often a low wall.)
                bridge.input(&[Input::Look([yaw, PITCH]), Input::Hold("W", HOLD), Input::Hold("LeftShift", HOLD), Input::Tap("SpaceBar")])?;
                return Ok(Progress::Walking);
            }
            (self.out, self.nearest, self.planned) = (None, None, None);
            return Ok(Progress::Walking);
        }
        let left = length(me.at, &self.way, goal);
        let (nearest, since) = *self.nearest.get_or_insert((left, now));
        if left < nearest - NEARER.0 {
            self.nearest = Some((left, now));
        } else if now - since > NEARER.1 {
            let Some(turn) = OUT.get(self.outs) else {
                self.stop(bridge)?;
                return Ok(Progress::Stuck);
            };
            log_debug!(LOG, "no nearer than {:.0} m: breaking out", left / 100.0);
            self.outs += 1;
            self.out = Some((me.at.yaw(goal) + turn, now + OUTWARD));
        }
        // (At the end of the way, or without one, straight on.)
        let next = self.way.first().copied().filter(|c| me.at.flat(*c) > CORNER / 2.0).unwrap_or(goal);
        let mut inputs = vec![Input::Look([me.at.yaw(next), PITCH]), Input::Hold("W", HOLD)];
        if me.at.flat(goal) > RUN {
            inputs.push(Input::Hold("LeftShift", HOLD));
        }
        let (from, since) = *self.moved.get_or_insert((me.at, now));
        if me.at.far(from) > MOVED.0 {
            (self.moved, self.still) = (Some((me.at, now)), 0);
        } else if now - since > MOVED.1 {
            self.moved = Some((me.at, now));
            self.still += 1;
            // Jumps twice, then steps aside, to the one side and to the other.
            inputs.push(Input::Tap("SpaceBar"));
            if self.still > 2 {
                inputs[1] = Input::Hold(if self.still.is_multiple_of(2) { "A" } else { "D" }, 700);
                self.planned = None;
            }
        }
        bridge.input(&inputs)?;
        Ok(Progress::Walking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_to_walk_follows_the_corners() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        assert_eq!(length(at(0.0, 0.0), &[], at(3.0, 4.0)), 5.0);
        assert_eq!(length(at(0.0, 0.0), &[at(0.0, 10.0), at(10.0, 10.0)], at(10.0, 0.0)), 30.0);
    }
}
