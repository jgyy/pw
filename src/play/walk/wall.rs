//! Up a wall: whether it is worth it, and how it is climbed or let go of.

use std::time::{Duration, Instant};

use super::air::BRINK;
use super::{above, worth, Progress, Walker, Wall, BREATHS, HOLD, LOG, PITCH, WALLED, WET};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_debug;
use crate::play::senses::Me;

/// How high the rim of a ledge is at the most that it gets over on its way down.
const RIM: f64 = 180.0;

/// How near a climb must have failed, and how lately, to count; how much dearer each makes the next, and how dear it gets at most.
const SLIPS: (f64, Duration, f64, f64) = (20_000.0, Duration::from_secs(240), 3.0, 10.0);

/// How many times as dear as usual a climb is for one at `at`: each that failed thereabouts a short while ago makes the next one
/// dearer, such that it soon goes about a cliff instead of trying it here and there.
pub fn dearer(slips: &[(Place, Instant)], at: Place, now: Instant) -> f64 {
    let lately = slips.iter().filter(|(place, since)| place.flat(at) < SLIPS.0 && now.saturating_duration_since(*since) < SLIPS.1);
    (1.0 + lately.count() as f64 * SLIPS.2).min(SLIPS.3)
}

impl Walker {
    /// Climbs the wall it has hold of, when that is [`worth`] it and as long as it gets higher; lets go of it otherwise.
    pub(super) fn climb(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<Progress, BridgeError> {
        let mut wall = if let Some(wall) = self.wall {
            wall
        } else {
            let hops = self.hop.map(|(to, _)| to);
            let must = self.wet.is_some_and(|at| now - at < WET.0) || hops.is_some_and(|to| to.z > me.at.z + 50.0);
            let (up, to) = (above(bridge, me)?, hops.unwrap_or(goal));
            // (On its way down a ledge it gets over the rim of it, but climbs no rock that stands in between: there it finds no way.)
            let sinks = hops.filter(|to| !self.rises && !must && me.at.z - to.z > BRINK.0 && up.is_none_or(|up| up > RIM));
            if let Some(to) = sinks {
                self.spoils(to, now);
                (self.hop, self.edge, self.planned) = (None, None, None);
                self.legs.clear();
            }
            // (What it takes hold of at the edge, before it has begun to fall, is a rail or a low wall: let go of it would fall back.)
            let rail = sinks.is_none() && !self.rises && self.edge.is_some_and(|(_, from, _)| (me.at.z - from.z).abs() < RIM) && up.is_none_or(|up| up < RIM);
            let climbs = rail || sinks.is_none() && worth(up, me.stamina, must, to.z - me.at.z);
            // (With more breath it would be worth it: it gets that first.)
            self.waits = up.filter(|_| !climbs && hops.is_some() && worth(up, 0.95, must, to.z - me.at.z)).map(|up| (up / BREATHS + 0.15).min(0.95));
            let (does, high) = (if climbs { "climbing" } else { "letting go of" }, up.map_or("unknown".to_string(), |up| format!("{:.0} m", up / 100.0)));
            log_debug!(LOG, "{does} a wall: ground above {high}, breath {:.0}%, the goal {:.0} m up", me.stamina * 100.0, (to.z - me.at.z) / 100.0);
            Wall { foot: me.at, top: (me.at.z, now), yaw: me.view[0], climbs }
        };
        if me.at.z > wall.top.0 + 15.0 {
            wall.top = (me.at.z, now);
        }
        if wall.climbs && now - wall.top.1 > WET.1 {
            log_debug!(LOG, "no higher up the wall than {:.0} m", (wall.top.0 - wall.foot.z) / 100.0);
            wall.climbs = false;
        }
        self.wall = Some(wall);
        let others = ["A", "S", "D", "LeftShift"].map(Input::Release);
        let inputs = if wall.climbs { vec![Input::Look([wall.yaw, PITCH]), Input::Hold("W", HOLD)] } else { vec![Input::Release("W"), Input::Tap("SpaceBar")] };
        bridge.input(&others.into_iter().chain(inputs).collect::<Vec<_>>())?;
        Ok(Progress::Walking)
    }

    /// Whether it let go of a wall here a moment ago: a jump would only take hold of it again.
    pub(super) fn walled(&mut self, at: Place, now: Instant) -> bool {
        self.walls.retain(|(_, since)| now - *since < WALLED.1);
        self.walls.iter().any(|(foot, _)| foot.far(at) < WALLED.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_climb_that_failed_close_by_makes_the_next_one_dearer() {
        let (now, at) = (Instant::now(), Place::default());
        let far = Place { x: SLIPS.0 * 2.0, ..at };
        assert_eq!(dearer(&[], at, now), 1.0);
        assert_eq!(dearer(&[(at, now), (far, now)], at, now), 1.0 + SLIPS.2);
        assert_eq!(dearer(&[(at, now); 9], at, now), SLIPS.3);
        assert_eq!(dearer(&[(at, now)], at, now + SLIPS.1), 1.0, "it is forgotten in time");
    }
}
