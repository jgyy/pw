//! Through the air: up on a draught, and down on the glider.

use std::time::{Duration, Instant};

use super::land::{Draught, CELL, LEAP, MIDDLE};
use super::{steer, turn, Progress, Walker, HOLD, LOG, PACE, PITCH, SOARS};
use crate::base::{JsonExt, FASTER};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_debug;
use crate::play::senses::Me;

/// How near along the ground it is right above where it means to land, in centimetres.
const OVER: f64 = 250.0;

/// From how deep on a hop is a drop over an edge, how far past where it should land it runs on to find that, and for how long.
pub(super) const BRINK: (f64, f64, Duration) = (250.0, 500.0, Duration::from_millis(4000 / FASTER));
/// How near a fence at the edge is for it to jump over it.
const FENCE: f64 = 150.0;
/// How much higher than the goal it stands on a roof over it, and how near along the ground that counts for.
const ROOF: (f64, f64) = (250.0, 400.0);
/// How much higher than the goal it stands on a cliff over it rather than on a roof: it gets down from there as its way over land
/// leads, and on the glider.
pub(super) const CLIFF: f64 = 600.0;
/// How far about the goal it looks for ground to step down to, in places of the grid; how much lower or higher than the goal
/// that is at the most; how long a step down takes, and how often it tries.
const OFF: (i32, f64, Duration, u32) = (5, 200.0, Duration::from_secs(5), 3);

/// The ground nearest to `at` from which one gets to a `goal` under a roof: one of the `spots` at the height of that.
fn beside(at: Place, goal: Place, spots: &[Place]) -> Option<Place> {
    spots.iter().copied().filter(|to| (to.z - goal.z).abs() < OFF.1).min_by(|a, b| at.flat(*a).total_cmp(&at.flat(*b)))
}

/// Whether who is at `at` is right under its goal, and not with it.
pub(super) fn under(at: Place, goal: Place, near: f64) -> bool {
    near <= ROOF.1 && goal.z - at.z > ROOF.0
}

/// Whether who is at `at` is on a cliff right over its goal, and not with it.
pub(super) fn over(at: Place, goal: Place, near: f64) -> bool {
    near <= ROOF.1 && at.z - goal.z > CLIFF
}

impl Walker {
    /// Runs to drop down to the ground at `to`: straight over it and some way on, and with a jump over what stands at the edge.
    /// (The edge may be further out than the ground was felt to be, and it is over the place then and still on top: turning back
    /// to it, it would run to and fro there.) Whether it is still at it.
    pub(super) fn drop_down(&mut self, bridge: &Bridge, me: &Me, to: Place, now: Instant) -> Result<bool, BridgeError> {
        let (_, from, since) = *self.edge.insert(self.edge.filter(|(old, ..)| *old == to).unwrap_or((to, me.at, now)));
        let left = from.flat(to) + BRINK.1 - from.flat(me.at);
        if left < 0.0 || now - since > BRINK.2 {
            self.edge = None;
            return Ok(false);
        }
        let yaw = from.yaw(to);
        let mut inputs = steer(yaw, HOLD);
        inputs.extend([Input::Look([yaw, PITCH]), Input::Release("LeftShift")]);
        if super::feel::veer(bridge, me, yaw, left.min(FENCE), 0.0)? != 0.0 {
            inputs.push(Input::Tap("SpaceBar"));
        }
        bridge.input(&inputs)?;
        Ok(true)
    }

    /// On the roof over its goal it is not there yet: it steps off it, down to the nearest ground beside. Whether it does.
    pub(super) fn step_off(&mut self, bridge: &Bridge, me: &Me, goal: Place, near: f64, now: Instant) -> Result<bool, BridgeError> {
        if near > ROOF.1 || me.at.z - goal.z < ROOF.0 || me.swimming || over(me.at, goal, near) {
            self.off = None;
            return Ok(false);
        }
        let to = match self.off.filter(|(_, until)| now < *until) {
            Some((to, _)) => to,
            None if me.at.flat(goal) > near || me.falling || self.offs >= OFF.3 => return Ok(false),
            None => {
                let mut spots = Vec::new();
                for (x, y) in (-OFF.0..=OFF.0).flat_map(|x| (-OFF.0..=OFF.0).map(move |y| (x, y))) {
                    let at = Place { x: goal.x + f64::from(x) * CELL, y: goal.y + f64::from(y) * CELL, z: goal.z };
                    if let Some(spot) = self.land.ground(bridge, &me.body, at)?.filter(|spot| !spot.water) {
                        spots.push(Place { z: spot.z + MIDDLE, ..at });
                    }
                }
                let Some(to) = beside(me.at, goal, &spots) else { return Ok(false) };
                log_debug!(LOG, "on a roof, {:.0} m above the goal: down to the ground {:.0} m off", (me.at.z - goal.z) / 100.0, me.at.flat(to) / 100.0);
                (self.off, self.offs) = (Some((to, now + OFF.2)), self.offs + 1);
                to
            }
        };
        let yaw = me.at.yaw(to);
        let mut inputs = steer(yaw, HOLD);
        inputs.extend([Input::Look([yaw, PITCH]), Input::Release("LeftShift")]);
        bridge.input(&inputs)?;
        Ok(true)
    }

    /// Into the middle of a draught of air, and no further; there it turns to where it means to land, for it is thrown the way
    /// it faces, and jumps: whoever jumps in it is thrown up.
    pub(super) fn take_off(&mut self, bridge: &Bridge, me: &Me, draught: Draught, to: Place) -> Result<Progress, BridgeError> {
        let told = bridge.get(&me.body, &["RootComponent.RelativeRotation.Yaw", "ActionComponent.CurrentAction"])?;
        if told[1]["class"].s().contains("JumpSpot") {
            // (It crouches for the jump already. Pressed once more, the key would open the glider half-way up.)
            bridge.input(&[Input::Look([me.at.yaw(to), PITCH])])?;
            return Ok(Progress::Walking);
        }
        let (left, wide) = (me.at.flat(draught.at), draught.wide());
        self.rises = left < wide * if self.rises { 0.9 } else { 0.5 };
        let yaw = me.at.yaw(if self.rises { to } else { draught.at });
        let ready = self.rises && turn(told[0].float(), yaw).abs() < 25.0;
        let hold = match (ready, self.rises) {
            (true, _) => 0,
            (_, true) => 120,
            _ => ((left / PACE * 800.0) as u64).clamp(90, HOLD),
        };
        let mut inputs = steer(yaw, hold);
        inputs.extend([Input::Look([yaw, PITCH]), Input::Release("LeftShift")]);
        if ready {
            inputs.push(Input::Tap("SpaceBar"));
        }
        bridge.input(&inputs)?;
        Ok(Progress::Walking)
    }

    /// On its way through the air: towards where it means to land, on the glider when it is so high up that it would be hurt,
    /// or when it has to get somewhere; down low it folds it up, and is on its feet the sooner.
    pub(super) fn fly(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<Progress, BridgeError> {
        let (since, from, last) = *self.air.get_or_insert((now, me.at, me.at.z));
        self.air = Some((since, from, me.at.z));
        let to = self.hop.map_or_else(|| self.next(me, goal), |(to, _)| to);
        let sinks = me.at.z < last - 1.0 || me.gliding;
        let high = if sinks { self.land.ground(bridge, &me.body, me.at)?.map_or(0.0, |ground| me.at.z - ground.z) } else { 0.0 };
        let left = me.at.flat(to);
        // (Right above where it lands it lets itself fall, and looks to where it goes on: steering still it would go about the
        // place in circles all the way down, and its view with it.)
        let mut inputs = steer(me.at.yaw(to), if left < OVER { 0 } else { HOLD });
        if left > OVER || me.at.flat(goal) > OVER * 2.0 {
            inputs.push(Input::Look([me.at.yaw(if left > OVER { to } else { goal }), PITCH]));
        }
        // (Short of where it lands it stays up, unless it would fall on the ground there all the same; folded up it still goes
        // on as fast as before while it falls.)
        let short = self.hop.is_some() && left > SOARS.2.max(SOARS.4 * (high / 800.0).sqrt());
        let opens = !me.gliding && me.glides && sinks && (high > LEAP.1 || short && high > SOARS.1);
        let folds = me.gliding && !short && high < LEAP.1;
        if opens || folds {
            inputs.push(Input::Tap("SpaceBar"));
        }
        bridge.input(&inputs)?;
        Ok(Progress::Walking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_cliff_over_its_goal_it_is_not_there() {
        let at = |x: f64, z: f64| Place { x, y: 0.0, z };
        assert!(over(at(73.0, 3360.0), at(0.0, -1941.0), 160.0), "fifty metres over it");
        assert!(!over(at(73.0, -1850.0), at(0.0, -1941.0), 160.0) && !over(at(73.0, 400.0), at(0.0, 0.0), 160.0), "with it, or on a roof");
        assert!(!over(at(73.0, 3360.0), at(0.0, -1941.0), 3000.0), "to somewhere there only it is near enough");
    }

    #[test]
    fn it_steps_off_a_roof_to_the_ground_the_goal_is_on() {
        let at = |x: f64, z: f64| Place { x, y: 0.0, z };
        let spots = [at(0.0, 400.0), at(300.0, 400.0), at(-900.0, 20.0), at(600.0, -30.0), at(300.0, -900.0)];
        assert_eq!(beside(at(100.0, 400.0), at(0.0, 0.0), &spots), Some(at(600.0, -30.0)), "not on the roof, nor down the cliff behind");
        assert_eq!(beside(at(100.0, 400.0), at(0.0, 0.0), &spots[..2]), None);
    }
}
