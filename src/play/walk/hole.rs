//! Holes: a cleft among rocks looks like level ground from above, and is too narrow for the land as it is known, in steps of three
//! metres, to show its sides. Once it has slid into one the character finds every way barred. It climbs out over the rim then, and the ways
//! that it finds from there on lead about the hole instead of into it again.

use std::time::Instant;

use super::land::MIDDLE;
use super::{about, Walker, HOP};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError};
use crate::log_debug;
use crate::logging::Logger;
use crate::play::senses::Me;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.walk");

/// How far about it the rim is looked for, and in how many directions.
const ABOUT: ([f64; 4], u32) = ([300.0, 500.0, 700.0, 1000.0], 16);
/// How much higher than the character the rim is, at the least and at the most.
const HIGH: (f64, f64) = (80.0, 1000.0);
/// How many metres on the level one metre up is worth.
const UP: f64 = 2.0;
/// How near to where a climb failed it is not tried again.
const FAILED: f64 = 200.0;

/// The place on the rim of the hole at `at` to climb out to, of this ground about it: one that is not far, not high, and on the way.
fn rim(at: Place, goal: Place, grounds: &[Place], failed: &[Place]) -> Option<Place> {
    let fits = |to: &&Place| (HIGH.0..HIGH.1).contains(&(to.z - at.z)) && !failed.iter().any(|old| old.flat(**to) < FAILED);
    let cost = |to: &Place| at.flat(*to) + (to.z - at.z) * UP + to.flat(goal);
    grounds.iter().filter(fits).min_by(|a, b| cost(a).total_cmp(&cost(b))).copied()
}

impl Walker {
    /// Notes that no way leads on from here, and forgets the way it was on: the next one leads about this place.
    pub fn hole(&mut self, at: Place) {
        self.anew();
        self.spoils(at, Instant::now());
    }

    /// Sets out for the rim of the hole it is in, which it then climbs up to. Whether there is one.
    pub(super) fn climb_out(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<bool, BridgeError> {
        if self.hops >= HOP.2 {
            return Ok(false);
        }
        let mut grounds = Vec::new();
        for at in about(me.at, &ABOUT.0, ABOUT.1) {
            let spot = self.land.ground(bridge, &me.body, at)?;
            grounds.extend(spot.filter(|spot| spot.stands() && !spot.water).map(|spot| Place { z: spot.z + MIDDLE, ..at }));
        }
        let failed: Vec<Place> = self.slips.iter().map(|(at, _)| *at).collect();
        let Some(out) = rim(me.at, goal, &grounds, &failed) else { return Ok(false) };
        log_debug!(LOG, "down in a hole at {:.0} {:.0} {:.0}: climbing out, {:.0} m off, {:.0} m up", me.at.x, me.at.y, me.at.z, me.at.flat(out) / 100.0, (out.z - me.at.z) / 100.0);
        self.legs.clear();
        (self.hop, self.rises, self.hops, self.kept) = (Some((out, now + HOP.1)), true, self.hops + 1, None);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_a_hole_it_climbs_where_the_rim_is_low_and_on_its_way() {
        let at = |x: f64, y: f64, z: f64| Place { x, y, z };
        let (here, goal) = (at(0.0, 0.0, 0.0), at(9000.0, 0.0, 0.0));
        let (ahead, behind, high, floor) = (at(400.0, 0.0, 250.0), at(-300.0, 0.0, 200.0), at(300.0, 0.0, 1500.0), at(300.0, 100.0, 10.0));
        assert_eq!(rim(here, goal, &[behind, high, floor, ahead], &[]), Some(ahead));
        assert_eq!(rim(here, goal, &[behind, high, floor, ahead], &[at(450.0, 50.0, 0.0)]), Some(behind), "not where it has just failed");
        assert_eq!(rim(here, goal, &[high, floor], &[]), None, "no more than it can climb, and not along the floor");
    }

    #[test]
    fn a_hole_is_kept_away_from_afterwards() {
        let (mut walker, at) = (Walker { kept: Some((Place::default(), Vec::new(), Instant::now())), ..Walker::default() }, Place { x: 50.0, y: 60.0, z: 7.0 });
        walker.hole(at);
        assert!(walker.kept.is_none() && walker.stuck == [at] && walker.spoilt.iter().any(|(old, _)| *old == at));
    }
}
