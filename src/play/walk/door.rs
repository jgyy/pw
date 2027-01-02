//! The way into a building, and out of one: felt out from the goal to the open, for its door may be on the side that is away from
//! the character, and there is much less ground within walls than outside them.

use std::time::Instant;

use super::land::Cell;
use super::near::{corners, place, spread, Feeler, Stand, BODY};
use super::{Next, Walker, KEYS, LOG};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_debug;
use crate::play::senses::Me;

/// How near the goal the character is when it looks for the way in to it, and how far from there the open is.
const WITHIN: (f64, f64) = (4500.0, 2600.0);
/// How long a step is that is felt out, how far from where it began, and how many places are looked at at the most, so many at a time.
const SPREADS: (f64, f64, (usize, usize)) = (50.0, 6000.0, (5000, 96));
/// How many steps about the goal one may stand (on the very spot there may be somebody, or something), and how far below it.
const ROOM: (i32, f64) = (3, 400.0);
/// How near the way in the character is on it, as far along the ground as up, and how near its first place that leads.
const ON_IT: (f64, f64) = (130.0, 100.0);
/// How often it goes in by it before that is given up, and how far apart two goals are that are not the same.
const TIMES: (u32, f64) = (5, 300.0);

/// A way in to a goal.
#[derive(Debug, Clone, Default)]
pub(super) struct Door {
    /// where it leads
    goal: Place,
    /// its places, from the open to the goal; none where no way was found
    way: Vec<Place>,
    /// how often it was taken
    taken: u32,
}

impl Door {
    /// What is left of the way in for somebody at `at` who is on it.
    fn rest(&self, at: Place) -> Option<&[Place]> {
        let first = self.way.first()?;
        if at.flat(*first) < ON_IT.0 {
            return Some(&self.way[1..]);
        }
        // (The last stretch of those it is on: it is furthest in there.)
        let on = |two: &[Place]| two[0].passes(two[1], at) < ON_IT.0 && two.iter().any(|end| (at.z - end.z).abs() < ON_IT.0);
        self.way.windows(2).rposition(on).map(|i| &self.way[i + 1..])
    }
}

impl Walker {
    /// Where it goes for a goal that there is a way in to: to where that begins, until it is on it; and from there by it.
    pub(super) fn by_the_door(&mut self, me: &Me, goal: Place, near: f64) -> Next {
        let Some(door) = self.door.as_mut().filter(|door| door.goal.far(goal) < TIMES.1 && !door.way.is_empty()) else { return Next::On };
        if me.at.flat(goal) <= near || door.taken >= TIMES.0 || !self.lane.is_empty() && self.goal.is_some_and(|old| old.far(goal) < TIMES.1) {
            return Next::On;
        }
        let gate = Next::Foot(door.way[0], ON_IT.1);
        if me.climbing || me.falling || me.gliding || me.swimming {
            return gate;
        }
        let Some(rest) = door.rest(me.at).map(<[Place]>::to_vec) else { return gate };
        if rest.is_empty() {
            return Next::On;
        }
        door.taken += 1;
        log_debug!(LOG, "in by the door: {} corners to the goal", rest.len());
        self.anew();
        (self.goal, self.lane) = (Some(goal), rest);
        Next::On
    }

    /// Looks for a way in to the goal when that is near, or out to the open when it is far off; whether there is one.
    pub(super) fn look_for_door(&mut self, bridge: &Bridge, me: &Me, now: Instant) -> Result<bool, BridgeError> {
        let Some(goal) = self.goal.filter(|_| !me.swimming && !me.falling) else { return Ok(false) };
        let feeler = Feeler { bridge, body: &me.body };
        let (step, started) = (SPREADS.0, Instant::now());
        if me.at.flat(goal) > WITHIN.0 {
            let (way, out) =
                spread(me.at, &[((0, 0), me.at.z)], SPREADS, (|at| place(me.at, step, at, 0.0).flat(goal), |at, _| place(me.at, step, at, 0.0).flat(me.at) > WITHIN.1, |_, _| None), |moves| {
                    feeler.feel(me.at, step, moves, (false, BODY.0))
                })?;
            if !out {
                return Ok(false);
            }
            let way = feeler.pulled(me.at, corners(me.at, step, &way), BODY.0)?;
            log_debug!(LOG, "out to the open: {} corners, found in {} ms", way.len(), started.elapsed().as_millis());
            self.anew();
            (self.goal, self.lane, self.moved) = (Some(goal), way, Some((me.at, now)));
            return Ok(true);
        }
        if self.door.as_ref().is_some_and(|door| door.goal.far(goal) < TIMES.1) {
            return Ok(false);
        }
        bridge.input(&KEYS.into_iter().chain(["LeftShift"]).map(Input::Release).collect::<Vec<_>>())?;
        let mut way = Vec::new();
        for ring in 0..=ROOM.0 {
            let cells: Vec<Cell> = (-ring..=ring).flat_map(|x| (-ring..=ring).map(move |y| (x, y))).filter(|(x, y)| x.abs().max(y.abs()) == ring).collect();
            let highs = feeler.stands(&cells.iter().map(|at| place(goal, step, *at, goal.z)).collect::<Vec<_>>(), ROOM.1)?;
            let starts: Vec<Stand> = cells.into_iter().zip(highs).filter_map(|(at, high)| Some((at, high?))).collect();
            // (Two steps from the goal may be on the other side of its wall already.)
            let seen = feeler.seen(&starts.iter().map(|(at, _)| place(goal, step, *at, goal.z)).collect::<Vec<_>>(), goal)?;
            let starts: Vec<Stand> = starts.into_iter().zip(seen).filter(|(_, seen)| *seen).map(|(start, _)| start).collect();
            let far = |at: Cell| place(goal, step, at, 0.0).flat(me.at);
            let ends = |at: Cell, z: f64| place(goal, step, at, 0.0).flat(goal) > WITHIN.1 || far(at) < ON_IT.1 && (z - me.at.z).abs() < ON_IT.0;
            let (found, out) = spread(goal, &starts, SPREADS, (far, ends, |_, _| None), |moves| feeler.feel(goal, step, moves, (true, BODY.0)))?;
            if out {
                // (Found from within, it is gone the other way.)
                let all: Vec<Stand> = found.into_iter().rev().collect();
                let gate = place(goal, step, all[0].0, all[0].1);
                way = std::iter::once(gate).chain(feeler.pulled(gate, corners(goal, step, &all), BODY.0)?).collect();
                break;
            }
        }
        let long = way.windows(2).map(|two| two[0].flat(two[1])).sum::<f64>() / 100.0;
        match way.first() {
            Some(gate) => log_debug!(LOG, "a way in from {:.0} {:.0} {:.0}: {} corners, {long:.0} m, found in {} ms", gate.x, gate.y, gate.z, way.len(), started.elapsed().as_millis()),
            None => log_debug!(LOG, "no way in to {:.0} {:.0} {:.0}, looked for in {} ms", goal.x, goal.y, goal.z, started.elapsed().as_millis()),
        }
        let found = !way.is_empty();
        self.door = Some(Door { goal, way, taken: 0 });
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_in_is_found_from_within() {
        // (A room of 21 steps each way around the goal, with something on the goal itself and a door away from the character.)
        let goal = Place::default();
        let wall = |c: Cell| c.0.abs().max(c.1.abs()) == 10 && c != (-10, 3) || c == (0, 0);
        let me = Place { x: 900.0, ..goal };
        let starts: Vec<Stand> = [(1, 0), (0, 1)].map(|at| (at, 0.0)).to_vec();
        let far = |at: Cell| place(goal, 50.0, at, 0.0).flat(me);
        let ends = |at: Cell, _: f64| far(at) < 100.0;
        let (way, out) = spread(goal, &starts, (50.0, 3000.0, (5000, 96)), (far, ends, |_, _| None), |moves| Ok::<_, ()>(moves.iter().map(|(_, to)| (!wall(*to)).then_some(0.0)).collect())).unwrap();
        assert!(out && way.iter().any(|(at, _)| *at == (-10, 3)), "by the door: {way:?}");
        assert!(starts.contains(&way[0]) && way[1..].iter().all(|(at, _)| !wall(*at)));
    }

    #[test]
    fn who_is_on_the_way_in_goes_on_from_there() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let door = Door { goal: at(0.0, 0.0), way: vec![at(2000.0, 0.0), at(1000.0, 0.0), at(1000.0, 1000.0), at(100.0, 0.0)], taken: 0 };
        assert_eq!(door.rest(at(2050.0, 50.0)).map(<[Place]>::len), Some(3), "where it begins");
        assert_eq!(door.rest(at(1010.0, 500.0)).map(<[Place]>::len), Some(2), "half-way");
        assert_eq!(door.rest(at(1500.0, 900.0)), None, "not on it: first to where it begins");
        assert_eq!(door.rest(Place { z: 900.0, ..at(1010.0, 500.0) }), None, "nor on the roof over it");
        let (mut walker, me) = (Walker { door: Some(door), ..Walker::default() }, |x: f64, y: f64| Me { at: at(x, y), ..Me::default() });
        assert!(matches!(walker.by_the_door(&me(3000.0, 0.0), at(0.0, 0.0), 160.0), Next::Foot(gate, _) if gate == at(2000.0, 0.0)));
        assert!(matches!(walker.by_the_door(&me(2000.0, 0.0), at(0.0, 0.0), 160.0), Next::On) && walker.lane.len() == 3, "in by it");
        assert!(matches!(walker.by_the_door(&me(3000.0, 0.0), at(9000.0, 0.0), 160.0), Next::On), "elsewhere it is of no use");
    }
}
