//! The way into a building or a cave, and out of one: felt out from the goal to the open, for its door may be on the side that is away
//! from the character, and there is much less ground within walls than outside them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::land::{self, Cell, MIDDLE};
use super::near::{corners, place, spread, Feeler, Move, Stand, BODY};
use super::{air, Next, Walker, KEYS, LOG};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_debug;
use crate::play::fight::realm::DEEP;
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

/// How near a goal in a cave it is when it looks for the way in (from further off the game has no cave there yet), from how near on all of it
/// is there, and how much nearer it is before that when it looks once more.
const CAVE: (f64, f64, f64) = (25_000.0, 13_000.0, 0.6);
/// How long after that it looks for none to another.
const DELVED: Duration = Duration::from_secs(20);
/// How long a step is there, how far from where it began, and how many places are looked at at the most, so many at a time.
const DELVES: (f64, f64, (usize, usize)) = (100.0, 12_000.0, (6000, 96));
/// From how far above a step to how far below it the ground or the water is felt for, and how much higher or lower it may be there: on dry
/// ground and in the water, and from the one into the other.
const FLOOR: (f64, f64, f64, f64) = (120.0, 350.0, 88.0, 250.0);
/// How far the middle of the character is below the water it swims in.
const SWIMS: f64 = 30.0;
/// How many steps from all that is over it a place is out in the open, and how much higher than the ground there that may be that is seen
/// from above.
const OPEN: (u32, f64) = (5, 120.0);
/// How many steps in the open a place is at the least where there is none of those, and how many others within so many steps of it are as
/// well: the way in may be by a small pool, but a hole in the roof is none.
const POOL: (u32, usize, i32) = (2, 30, 4);

/// How near a corner of the way it came in by it is when it makes for that on its way out, along the ground and in height.
const BACK: (f64, f64) = (1500.0, 250.0);
/// Up to how many places that are reached tell of no cave, but of something that stands about the goal.
const SHUT: usize = 40;

/// What was found out about the places of a cave.
#[derive(Debug, Default)]
struct Cave {
    /// how high the ground or the water is at each, where there is any, whether it is water, and whether there is open sky over it
    floor: HashMap<Cell, Option<(f64, bool, bool)>>,
    /// how many steps in the open each place is that was reached
    depths: HashMap<Cell, u32>,
}

impl Cave {
    /// Notes that a place was reached from another: when there is open sky over it, it is one step more in the open than that, and by the
    /// shortest way from under the roof.
    fn opens(&mut self, from: Cell, to: Cell, sky: bool) {
        let depth = if sky { self.depths.get(&from).copied().unwrap_or(0) + 1 } else { 0 };
        let old = self.depths.entry(to).or_insert(depth);
        *old = depth.min(*old);
    }

    /// How high the character is after a step from where it is so high, on the ground or in the water; nothing where it cannot go.
    fn step(&self, ((from, z), to): &Move) -> Option<f64> {
        let (ground, wet, _) = (*self.floor.get(to)?)?;
        let was = self.floor.get(from).copied().flatten().is_some_and(|(_, wet, _)| wet);
        let high = ground + if wet { -SWIMS } else { MIDDLE };
        ((high - z).abs() < if wet == was { FLOOR.2 } else { FLOOR.3 }).then_some(high)
    }

    /// How good a place is to go in by where none is further out in the open, the best the least, for one that is so far off it.
    fn pool(&self, at: Cell, far: f64) -> Option<f64> {
        let depth = self.depths.get(&at).copied().filter(|depth| *depth >= POOL.0)?;
        let about = (-POOL.2..=POOL.2).flat_map(|x| (-POOL.2..=POOL.2).map(move |y| (at.0 + x, at.1 + y)));
        let open = about.filter(|c| self.depths.get(c).is_some_and(|depth| *depth > 0)).count();
        (open >= POOL.1).then(|| far - f64::from(depth) * 1.0e6)
    }
}

/// At which of these cells about the goal one can stand and is with it, and how high that is.
fn starts(feeler: &Feeler, goal: Place, step: f64, cells: Vec<Cell>) -> Result<Vec<Stand>, BridgeError> {
    let highs = feeler.stands(&cells.iter().map(|at| place(goal, step, *at, goal.z)).collect::<Vec<_>>(), ROOM.1)?;
    let starts: Vec<Stand> = cells.into_iter().zip(highs).filter_map(|(at, high)| Some((at, high?))).collect();
    // (Two steps from the goal may be on the other side of its wall already.)
    let seen = feeler.seen(&starts.iter().map(|(at, _)| place(goal, step, *at, goal.z)).collect::<Vec<_>>(), goal)?;
    Ok(starts.into_iter().zip(seen).filter(|(_, seen)| *seen).map(|(start, _)| start).collect())
}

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

    /// The way out for somebody at `at` who came in by it: the same one back, from where they are on it or from its nearest corner. None
    /// for who is out again, or somewhere else.
    fn back(&self, at: Place) -> Option<Vec<Place>> {
        if at.flat(*self.way.first()?) < ON_IT.0 {
            return None;
        }
        let on = self.way.windows(2).rposition(|two| two[0].passes(two[1], at) < ON_IT.0 && two.iter().any(|end| (at.z - end.z).abs() < ON_IT.0));
        let close = |place: &&Place| at.flat(**place) < BACK.0 && (at.z - place.z).abs() < BACK.1;
        let corner = || self.way.iter().filter(close).min_by(|a, b| at.flat(**a).total_cmp(&at.flat(**b))).and_then(|near| self.way.iter().position(|place| place == near));
        on.or_else(corner).map(|i| self.way[..=i].iter().rev().copied().collect())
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
        if me.climbing || me.falling || me.gliding {
            return gate;
        }
        let Some(rest) = door.rest(me.at).map(<[Place]>::to_vec) else { return gate };
        if rest.is_empty() {
            return Next::On;
        }
        door.taken += 1;
        log_debug!(LOG, "in by the door: {} corners to the goal", rest.len());
        self.inside = Some(Door { taken: 0, ..door.clone() });
        self.anew();
        (self.goal, self.lane) = (Some(goal), rest);
        Next::On
    }

    /// Out again by the way it came in, when where it goes now is not in there: from within no other is found. Whether it sets out on that.
    pub(super) fn out_by_the_door(&mut self, me: &Me, goal: Place) -> bool {
        let Some(door) = self.inside.as_mut() else { return false };
        if door.goal.flat(goal) < WITHIN.0 || !self.lane.is_empty() || me.climbing || me.falling || me.gliding {
            return false;
        }
        let Some(back) = door.back(me.at).filter(|_| door.taken < TIMES.0) else {
            self.inside = None;
            return false;
        };
        door.taken += 1;
        log_debug!(LOG, "out by the way it came in: {} corners", back.len());
        self.anew();
        (self.goal, self.lane) = (Some(goal), back);
        true
    }

    /// Looks for the way in to a goal that lies in a cave, once it is near enough for that to be there. (From above only the mountain is
    /// seen over it, and it would climb that.) Whether there is a cave, and no way into it.
    pub(super) fn look_for_cave(&mut self, bridge: &Bridge, me: &Me, goal: Place, near: f64) -> Result<bool, BridgeError> {
        let (far, now) = (me.at.flat(goal), Instant::now());
        if let Some(door) = self.door.as_ref().filter(|door| door.goal.far(goal) < TIMES.1) {
            let all = self.delved.is_some_and(|(_, off)| off < CAVE.1);
            if !door.way.is_empty() || all || self.delved.is_none_or(|(_, off)| far > CAVE.1.max(off * CAVE.2)) {
                return Ok(door.way.is_empty() && all);
            }
        } else if self.delved.is_some_and(|(at, _)| now - at < DELVED) {
            return Ok(false);
        }
        // (A sealed realm is a cave by itself: there is no open land about it to come from.)
        if me.at.z < DEEP.0 || far > CAVE.0 || far <= near && !air::over(me.at, goal, near) {
            return Ok(false);
        }
        if self.land.ground(bridge, &me.body, goal)?.is_none_or(|top| top.z - (goal.z - MIDDLE) < air::CLIFF) {
            return Ok(false);
        }
        self.delved = Some((now, far));
        bridge.input(&KEYS.into_iter().chain(["LeftShift"]).map(Input::Release).collect::<Vec<_>>())?;
        let (feeler, step) = (Feeler { bridge, body: &me.body }, DELVES.0);
        let cave = RefCell::new(Cave::default());
        let left = |at: Cell| place(goal, step, at, 0.0).flat(me.at);
        let ends = |at: Cell, _: f64| cave.borrow().depths.get(&at).is_some_and(|depth| *depth >= OPEN.0);
        let pool = |at: Cell, _: f64| cave.borrow().pool(at, left(at));
        let mut found = Vec::new();
        // (Where it is going itself stands what it goes there for: the way begins right beside that, or a little further off where there is
        // no getting away from there.)
        for ring in [1, ROOM.0] {
            let about: Vec<Cell> = (-ring..=ring).flat_map(|x| (-ring..=ring).map(move |y| (x, y))).collect();
            let starts = starts(&feeler, goal, step, about)?;
            (found, _) = spread(goal, &starts, DELVES, (left, ends, pool), |moves| {
                let mut cave = cave.borrow_mut();
                let mut new: Vec<(Cell, f64)> = Vec::new();
                for ((_, z), to) in moves.iter().filter(|(_, to)| !cave.floor.contains_key(to)) {
                    if !new.iter().any(|(at, _)| at == to) {
                        new.push((*to, *z));
                    }
                }
                let down = |(to, z): &(Cell, f64)| {
                    let at = place(goal, step, *to, *z);
                    [land::between(&me.body, Place { z: z + FLOOR.0, ..at }, Place { z: z - FLOOR.1, ..at }), land::line(&me.body, at)]
                };
                let met = if new.is_empty() { Vec::new() } else { bridge.ask(&new.iter().flat_map(down).collect::<Vec<_>>())? };
                for ((to, _), met) in new.iter().zip(met.chunks(2)) {
                    let floor = land::spot(&met[0]).filter(|s| s.water || s.slope <= land::STANDS);
                    cave.floor.insert(*to, floor.map(|s| (s.z, s.water, land::spot(&met[1]).is_some_and(|top| top.z - s.z < OPEN.1))));
                }
                let mut highs: Vec<Option<f64>> = moves.iter().map(|one| cave.step(one)).collect();
                feeler.fit(goal, step, moves, &mut highs, BODY.0)?;
                for ((from, _), to) in moves.iter().zip(&highs).filter(|(_, high)| high.is_some()).map(|(one, _)| one) {
                    let sky = cave.floor.get(to).copied().flatten().is_some_and(|(.., sky)| sky);
                    cave.opens(*from, *to, sky);
                }
                Ok::<_, BridgeError>(highs)
            })?;
            if !found.is_empty() || cave.borrow().depths.len() > SHUT {
                break;
            }
        }
        let all: Vec<Stand> = found.into_iter().rev().collect();
        let way: Vec<Place> = all.first().map(|(at, z)| std::iter::once(place(goal, step, *at, *z)).chain(corners(goal, step, &all)).collect()).unwrap_or_default();
        let (places, took) = (cave.borrow().depths.len(), now.elapsed().as_millis());
        match way.first() {
            Some(gate) => log_debug!(LOG, "a cave: the way in is from {:.0} {:.0} {:.0}, {} corners, found among {places} places in {took} ms", gate.x, gate.y, gate.z, way.len()),
            None => log_debug!(LOG, "a cave without a way in at {:.0} {:.0} {:.0}: {places} places looked at in {took} ms", goal.x, goal.y, goal.z),
        }
        let none = way.is_empty() && far < CAVE.1;
        self.door = Some(Door { goal, way, taken: 0 });
        Ok(none)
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
        // (Nor one to the door itself: where that leads would be forgotten.)
        let leads = |door: &Door| door.goal.far(goal) < TIMES.1 || door.way.first().is_some_and(|gate| gate.far(goal) < TIMES.1);
        if self.door.as_ref().is_some_and(leads) {
            return Ok(false);
        }
        bridge.input(&KEYS.into_iter().chain(["LeftShift"]).map(Input::Release).collect::<Vec<_>>())?;
        let mut way = Vec::new();
        for ring in 0..=ROOM.0 {
            let cells: Vec<Cell> = (-ring..=ring).flat_map(|x| (-ring..=ring).map(move |y| (x, y))).filter(|(x, y)| x.abs().max(y.abs()) == ring).collect();
            let starts = starts(&feeler, goal, step, cells)?;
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
    fn a_cave_is_gone_into_from_the_open_or_by_a_pool_and_not_by_a_hole_in_its_roof() {
        // (A passage three steps wide that leads on and out at its tenth step, with a hole of three steps in its roof at the third.)
        let passage = |sky: fn(i32) -> bool| {
            let mut cave = Cave::default();
            (0..20).for_each(|x| (-1..=1).for_each(|y| cave.opens((x, y), (x + 1, y), sky(x + 1))));
            cave
        };
        let cave = passage(|x| (3..6).contains(&x) || x >= 10);
        assert_eq!([2, 5, 7, 10, 14].map(|x| cave.depths[&(x, 0)]), [0, 3, 0, 1, 5]);
        assert!(cave.depths[&(14, 0)] >= OPEN.0 && cave.pool((5, 0), 100.0).is_none(), "the hole is none");
        let mut pool = Cave::default();
        (0..12).for_each(|x| (0..5).for_each(|y| pool.opens((x, y), (x, y + 1), y > 0)));
        assert!(pool.pool((6, 4), 100.0) < pool.pool((6, 3), 100.0) && pool.pool((6, 3), 100.0).is_some() && pool.pool((6, 1), 100.0).is_none());
    }

    #[test]
    fn into_a_cave_it_goes_on_foot_and_swimming() {
        let mut cave = Cave::default();
        cave.floor.extend([((0, 0), Some((0.0, false, false))), ((1, 0), Some((-100.0, true, false))), ((2, 0), Some((-100.0, true, true))), ((3, 0), Some((300.0, false, true))), ((4, 0), None)]);
        let step = |from: i32, z: f64, to: i32| cave.step(&(((from, 0), z), (to, 0)));
        assert_eq!((step(0, MIDDLE, 1), step(1, -130.0, 2), step(1, -130.0, 0)), (Some(-130.0), Some(-130.0), Some(MIDDLE)));
        assert_eq!((step(2, -130.0, 3), step(2, -130.0, 4), step(2, -130.0, 5)), (None, None, None), "not up a wall, nor where there is nothing");
    }

    #[test]
    fn out_of_a_cave_it_goes_by_the_way_it_came_in() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let door = Door { goal: at(0.0, 0.0), way: vec![at(3000.0, 0.0), at(1000.0, 0.0), at(1000.0, 1000.0), at(100.0, 0.0)], taken: 0 };
        assert_eq!(door.back(at(100.0, 0.0)), Some(vec![at(1000.0, 1000.0), at(1000.0, 0.0), at(3000.0, 0.0)]), "from its end");
        assert_eq!(door.back(at(1400.0, 900.0)).map(|way| way.len()), Some(3), "from beside it to its nearest corner");
        assert_eq!((door.back(at(3050.0, 20.0)), door.back(at(9000.0, 0.0))), (None, None), "not from where it begins, nor from elsewhere");
        let (mut walker, me) = (Walker { inside: Some(door), ..Walker::default() }, Me { at: at(100.0, 0.0), ..Me::default() });
        assert!(!walker.out_by_the_door(&me, at(900.0, 0.0)), "not for what is in there as well");
        assert!(walker.out_by_the_door(&me, at(90_000.0, 0.0)) && walker.lane.len() == 3);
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
