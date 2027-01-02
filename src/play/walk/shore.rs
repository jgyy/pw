//! Out of the water: where its way leads onto land the character swims straight at the bank and jumps, until it stands on it.
//! (Left to the rules for walls it lets go for want of breath, and turned aside in the jump it falls back in.)

use std::time::{Duration, Instant};

use super::land::{self, Spot};
use super::{Walker, HOLD, PITCH};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;
use crate::play::senses::Me;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.walk");

/// How far off it feels for the bank, in steps of so much, and how many of them.
const STEPS: (f64, usize) = (50.0, 6);
/// The turns it chooses among to get out, in degrees, the best first.
const TURNS: [f64; 7] = [0.0, 25.0, -25.0, 50.0, -50.0, 75.0, -75.0];
/// How high a bank may be above the swimmer, and how much higher the ground may be a step further on (it stands before a rock
/// otherwise, and slides back).
const HIGH: (f64, f64) = (300.0, 90.0);
/// How long it tries, how often it jumps, and how long it leaves it after that.
const TRIES: (Duration, Duration, Duration) = (Duration::from_millis(3500), Duration::from_millis(600), Duration::from_secs(4));
/// How far it goes on up the bank before it turns to where its way leads.
const UP: f64 = 130.0;

/// The bank it is getting out at.
#[derive(Debug, Clone, Copy)]
pub struct Shore {
    /// where it stands once it is out
    to: Place,
    /// which way that is
    yaw: f64,
    /// since when it tries
    since: Instant,
    /// when it jumped last
    jumped: Option<Instant>,
}

/// The first of these places, one behind the other from the water on, where one can get out and stand: how many steps off.
fn bank(z: f64, ahead: &[Option<Spot>]) -> Option<usize> {
    let first = ahead.iter().position(|spot| spot.is_some_and(|s| !s.water))?;
    // (What rises out of the water steeply first is got over by the jump.)
    ahead.iter().enumerate().skip(first).find_map(|(i, spot)| {
        let (here, next) = ((*spot)?, (*ahead.get(i + 1)?)?);
        let firm = |s: &Spot| !s.water && s.slope <= land::STANDS;
        (firm(&here) && firm(&next) && here.z - z < HIGH.0 && next.z - here.z < HIGH.1).then_some(i)
    })
}

impl Walker {
    /// Gets out of the water when a bank is right before it on its way to `next`. Whether it is at that.
    pub(super) fn ashore(&mut self, bridge: &Bridge, me: &Me, next: Place, now: Instant) -> Result<bool, BridgeError> {
        let Some(mut shore) = self.shore else {
            if !me.swimming || self.swam.is_some_and(|at| now - at < TRIES.2) {
                return Ok(false);
            }
            // (A way that goes on in the water only comes by the bank.)
            // (In a cave the ground that is seen from above is the mountain's.)
            let roofed = |ground: &Spot| !self.lane.is_empty() && ground.z - next.z > HIGH.0;
            if self.land.ground(bridge, &me.body, next)?.is_none_or(|ground| ground.water || roofed(&ground)) {
                return Ok(false);
            }
            self.shore = Self::look_for_bank(bridge, me, next, now)?;
            return if self.shore.is_some() { self.ashore(bridge, me, next, now) } else { Ok(false) };
        };
        let stands = !me.swimming && !me.climbing && !me.falling;
        let (out, late) = (stands && me.at.flat(shore.to) < UP / 2.0 || stands && now - shore.since > TRIES.1 * 2, now - shore.since > if me.swimming { TRIES.0 } else { TRIES.0 * 2 });
        if out || late {
            log_debug!(LOG, "{}", if stands { "out of the water" } else { "not out of the water there" });
            self.swam = (!stands).then_some(now);
            // (What it knew of the way, the wall and the jump was from before.)
            (self.shore, self.nearest, self.planned, self.out, self.wall, self.air) = (None, None, None, None, None, None);
            return Ok(false);
        }
        // (It drifts as it turns: it aims at the place anew as long as that is before it.)
        if me.at.flat(shore.to) > STEPS.0 {
            shore.yaw = me.at.yaw(shore.to);
        }
        let mut inputs: Vec<Input> = ["A", "S", "D", "LeftShift"].map(Input::Release).to_vec();
        inputs.extend([Input::Look([shore.yaw, PITCH]), Input::Hold("W", HOLD)]);
        if me.swimming && me.at.flat(shore.to) < STEPS.0 * 5.0 && shore.jumped.is_none_or(|at| now - at > TRIES.1) {
            shore.jumped = Some(now);
            inputs.push(Input::Tap("SpaceBar"));
        }
        self.shore = Some(shore);
        bridge.input(&inputs)?;
        Ok(true)
    }

    /// Feels for a bank to get out at, straight on first and then to the sides.
    fn look_for_bank(bridge: &Bridge, me: &Me, next: Place, now: Instant) -> Result<Option<Shore>, BridgeError> {
        let on = me.at.yaw(next);
        let place = |turn: f64, step: usize| {
            let ((sin, cos), far) = ((on + turn).to_radians().sin_cos(), STEPS.0 * (step + 1) as f64);
            Place { x: me.at.x + cos * far, y: me.at.y + sin * far, z: me.at.z }
        };
        let lines: Vec<_> = TURNS.iter().flat_map(|turn| (0..STEPS.1).map(move |step| (*turn, step))).map(|(turn, step)| land::line(&me.body, place(turn, step))).collect();
        let met: Vec<Option<Spot>> = bridge.ask(&lines)?.iter().map(land::spot).collect();
        let found = TURNS.iter().zip(met.chunks(STEPS.1)).find_map(|(turn, ahead)| bank(me.at.z, ahead).map(|step| (*turn, step, ahead[step])));
        let Some((turn, step, Some(spot))) = found else { return Ok(None) };
        log_debug!(LOG, "to the bank: {:.0} m off, {:.0} cm up, {turn:.0} degrees aside", STEPS.0 * (step + 1) as f64 / 100.0, spot.z - me.at.z);
        Ok(Some(Shore { to: place(turn, step), yaw: on + turn, since: now, jumped: None }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_out_where_it_can_stand_and_go_on() {
        let land = |z: f64, slope: f64| Some(Spot { z, slope, water: false });
        let water = Some(Spot { z: -2103.0, slope: 0.0, water: true });
        // (The shore of the bay, as it was measured.)
        assert_eq!(bank(-2133.0, &[water, water, land(-2064.0, 1.4), land(-1973.0, 0.16), land(-1958.0, 0.1), land(-1950.0, 0.1)]), Some(3));
        assert_eq!(bank(-2133.0, &[water; 6]), None, "on the open water");
        assert_eq!(bank(-2133.0, &[water, land(-1500.0, 0.1), land(-1500.0, 0.1), None, None, None]), None, "a cliff");
        assert_eq!(bank(-2133.0, &[water, land(-2000.0, 0.1), land(-1700.0, 0.1), land(-1690.0, 2.0), None, None]), None, "a ledge before a rock");
    }
}
