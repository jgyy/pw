//! The way to a goal: by the game's navigation where that knows one, and over the land where it does not, stretch by stretch.

use std::time::{Duration, Instant};

use super::{How, Leg, CELL, LEAP, SPOILT};
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError};
use crate::log_debug;
use crate::play::senses::Me;
use crate::play::walk::near::{way, Feeler};
use crate::play::walk::{
    below, keeps_off, passes, stages, straight, turn, wall, Walker, Way, AHEAD, ASTRAY, BLIND, BREATHS, DETOUR, HARD, HOP, LOG, ROUND, ROUTES, SAVES, SHUN, SOARS, STAGE, STRAIGHT, STRAIGHTLY, STRETCH,
};
use crate::play::wilds::lairs::ROAMS;

/// How near to where the walk before led a goal is the same one, and for how long the way there is still good.
const SAME: (f64, Duration) = (300.0, Duration::from_secs(90));

/// Down to how deep a ledge is one it walks down, when there is a way, and how near where it should land that leads.
const STEPS: (f64, f64) = (260.0, 110.0);

/// How near somebody to keep away from must be for the way to be looked for anew because of them.
const AHEAD_OF_IT: f64 = 15_000.0;

/// How many steps straight on it finds barred, one after the other, before it goes through what stands there or tries its luck.
const BALKS: u32 = 8;

/// From how deep a drop on it glides down, and the breath it wants for that, and for a flight from a draught of air: gliding takes it,
/// and without any the glider folds up in the air.
const GLIDES: (f64, f64, f64) = (LEAP.1, 0.6, 0.9);

/// The breath to have before going `up` so far (or down) in this way, when it takes any.
fn breath(how: How, up: f64) -> Option<f64> {
    match how {
        How::Climb => Some((up.max(0.0) / BREATHS + 0.15).min(0.95)),
        How::Drop => (-up > GLIDES.0).then_some(GLIDES.1),
        How::Fly => Some(GLIDES.2),
        How::Walk | How::Swim => None,
    }
}

/// From how many places about it a way over land is looked for when there is none from where it stands, how far they are from each
/// other and from there, and how far off it looks for them.
const BESIDE: (usize, f64, [f64; 4]) = (3, 900.0, [1000.0, 2000.0, 4500.0, 9000.0]);

/// How many places of a way over land it has passed; none when it has got off that way altogether.
pub(in crate::play::walk) fn passed(at: Place, legs: &[Leg]) -> Option<usize> {
    let on = legs.iter().take_while(|leg| !leg.how.leaps()).enumerate().map(|(i, leg)| (i, at.far(leg.at)));
    match on.min_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((i, far)) if far < ASTRAY.1 => Some(i + 1),
        Some((_, far)) if far > ASTRAY.0 => None,
        // (Where a stretch of it ends it is some metres off, and turns to the next one there: what lies behind the nearest place is
        // behind the character as well, or it would go back for it; and so is that place when it is nearer to the next than that is.)
        Some((i, far)) if far < STAGE.0 * 1.2 => {
            let beyond = legs.get(i + 1).is_some_and(|next| !next.how.leaps() && at.far(next.at) < legs[i].at.far(next.at));
            Some(i + usize::from(beyond))
        }
        // (Well off it, as after a fall, it goes on from the nearest place as well, and not back to where that stretch began.)
        Some((i, _)) => Some(i),
        None if legs.first().is_some_and(|leg| at.flat(leg.at) > ASTRAY.0) => None,
        None => Some(0),
    }
}

/// The places along a way from `at` by these corners, none further from the next than so much.
fn paced(at: Place, corners: &[Place], most: f64) -> Vec<Place> {
    let starts = std::iter::once(&at).chain(corners);
    let between = |(a, b): (&Place, &Place)| {
        let (a, b, n) = (*a, *b, (a.flat(*b) / most).ceil().max(1.0) as u32);
        (1..=n).map(move |i| f64::from(i) / f64::from(n)).map(move |part| Place { x: a.x + (b.x - a.x) * part, y: a.y + (b.y - a.y) * part, z: a.z + (b.z - a.z) * part })
    };
    starts.zip(corners).flat_map(between).collect()
}

impl Walker {
    /// The way over land from some ground about the character that the navigation has a way to, and that way first. Under a ledge, or
    /// among buildings, the land as it is seen from above has none from where it stands.
    fn beside_there(&mut self, bridge: &Bridge, me: &Me, goal: Place, bad: (&[(Place, f64)], f64)) -> Result<Vec<Leg>, BridgeError> {
        let (_, start) = straight(bridge, me, &[])?;
        let mut about: Vec<(f64, Way, Place)> = stages(bridge, me, start, &BESIDE.2)?
            .into_iter()
            .filter_map(|way| Some((way.length * DETOUR, *way.corners.last()?, way)))
            .map(|(far, end, way)| (far + end.flat(goal), way, end))
            .collect();
        about.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut tried: Vec<Place> = vec![me.at];
        for (_, way, end) in about {
            if tried.len() > BESIDE.0 {
                break;
            }
            if tried.iter().any(|at| at.flat(end) < BESIDE.1) {
                continue;
            }
            tried.push(end);
            let legs = self.land.way(bridge, &me.body, (end, goal), bad, me.glides)?;
            if !legs.is_empty() {
                log_debug!(LOG, "no way over land from here, but from {:.0} m off", me.at.flat(end) / 100.0);
                // (There it goes by the navigation, and not straight on.)
                self.round = true;
                return Ok(paced(me.at, &way.corners, BESIDE.1).into_iter().map(|at| Leg { at, how: How::Walk }).chain(legs).collect());
            }
        }
        Ok(Vec::new())
    }

    /// The way to `goal`, or to the next stage on the way there.
    pub(in crate::play::walk) fn plan(&mut self, bridge: &Bridge, me: &Me, goal: Place) -> Result<Way, BridgeError> {
        if let Some(stage) = self.stage {
            let way = straight(bridge, me, &[stage])?.0.pop().unwrap_or_default();
            // (Found anew it may be another one, which leads back and round: then it is not the place to go to any more.)
            if way.whole && way.length < me.at.far(stage) * ROUND.0 + ROUND.1 {
                return Ok(Way { whole: false, known: false, ..way });
            }
        }
        self.stage = None;
        let way = straight(bridge, me, &[goal])?.0.pop().unwrap_or_default();
        // (Not past people who shoot, unless it is among them already or they stand where it is going.)
        let past = |at: &Place| at.flat(me.at) > SHUN && at.flat(goal) > SHUN && passes(me.at, &way.corners, goal, *at) < SHUN;
        let lair = |at: &Place| Self::round_it(me.at, goal, *at) && passes(me.at, &way.corners, goal, *at) < ROAMS;
        if way.whole && !self.shun.iter().any(past) && !self.lairs.iter().any(lair) || me.at.far(goal) <= STRAIGHT {
            self.legs.clear();
            return Ok(way);
        }
        Ok(self.overland(bridge, me, goal)?.unwrap_or(way))
    }

    /// Whether a way can lead around a lair: when it is not in there already, and has nothing to do there.
    fn round_it(at: Place, goal: Place, lair: Place) -> bool {
        lair.flat(at) > ROAMS && lair.flat(goal) > ROAMS
    }

    /// Whether the next part of its way over land leads past somebody to keep away from who was not there when it was found. (One that
    /// was there then, it leads past because there is no other.)
    fn leads_to_shunned(&self, at: Place, goal: Place) -> bool {
        let new = |one: &&Place| one.flat(at) < AHEAD_OF_IT && one.flat(goal) > SHUN && !self.avoids.iter().any(|old| old.flat(**one) < SHUN / 2.0);
        self.shun.iter().filter(new).any(|one| self.legs.iter().any(|leg| leg.at.flat(*one) < SHUN))
    }

    /// Strikes off what it has passed of its way over land, and all of it when it has got off it.
    fn pass(&mut self, at: Place) {
        match passed(at, &self.legs) {
            Some(n) => drop(self.legs.drain(..n)),
            None => self.legs.clear(),
        }
    }

    /// The next stretch of the way over land: by the navigation as far as it knows a way, straight on where it knows none;
    /// up a wall or down a ledge it goes as it hops. None when there is no such way.
    fn overland(&mut self, bridge: &Bridge, me: &Me, goal: Place) -> Result<Option<Way>, BridgeError> {
        self.pass(me.at);
        // (Found before those it has to keep away from were there, the way may lead right through them.)
        if self.leads_to_shunned(me.at, goal) {
            log_debug!(LOG, "the way it was on leads past somebody to keep away from: looking for another");
            self.legs.clear();
        }
        // (Fallen below its way it goes on from where it is now, rather than up again.)
        if self.legs.first().is_some_and(|leg| leg.how != How::Climb && below(me.at, leg.at)) {
            log_debug!(LOG, "fallen below its way: looking for another from here");
            self.legs.clear();
        }
        // (After something by the way it goes on by the way it was on: to find it again takes up to some seconds.)
        if let Some((_, legs, _)) = self.kept.take_if(|(to, _, since)| self.legs.is_empty() && to.far(goal) < SAME.0 && since.elapsed() < SAME.1) {
            self.legs = legs;
            self.pass(me.at);
            if self.leads_to_shunned(me.at, goal) {
                self.legs.clear();
            }
            log_debug!(LOG, "on by the way it was on: {} places of it are left", self.legs.len());
        }
        // (From afar the cliffs are not there yet, and the way may lead right up against them.)
        if !self.legs.is_empty() && self.land.changed(bridge, &me.body, me.at, &self.legs)? {
            log_debug!(LOG, "the ground ahead is another than it was from afar: looking for the way anew");
            self.legs.clear();
            (self.routes, self.kept) = (self.routes.saturating_sub(1), None);
        }
        if self.legs.is_empty() {
            if f64::from(self.routes) > f64::from(ROUTES.0) + me.at.far(goal) / ROUTES.1 {
                return Ok(None);
            }
            self.routes += 1;
            let spoilt: Vec<(Place, f64)> = keeps_off(&self.spoilt)
                .into_iter()
                .chain(self.shun.iter().map(|at| (*at, SHUN)))
                .chain(self.hard.iter().map(|(at, times)| (*at, SPOILT.0 * (*times as f64 / 2.0).clamp(1.0, HARD))))
                .chain(self.lairs.iter().filter(|at| Self::round_it(me.at, goal, **at)).map(|at| (*at, ROAMS)))
                .collect();
            self.avoids.clone_from(&self.shun);
            let dear = wall::dearer(&self.slips, me.at, Instant::now());
            self.legs = self.land.way(bridge, &me.body, (me.at, goal), (&spoilt, dear), me.glides)?;
            if self.legs.is_empty() {
                self.legs = self.beside_there(bridge, me, goal, (&spoilt, dear))?;
            }
            if self.legs.is_empty() {
                log_debug!(LOG, "no way over land from here, {:.0} m from the goal", me.at.flat(goal) / 100.0);
                return Ok(None);
            }
            let far = |how: How| -> f64 {
                let starts = std::iter::once(me.at).chain(self.legs.iter().map(|leg| leg.at));
                starts.zip(&self.legs).filter(|(_, leg)| leg.how == how).map(|(from, leg)| if how.leaps() && how != How::Fly { (leg.at.z - from.z).abs() } else { from.far(leg.at) }).sum::<f64>()
                    / 100.0
            };
            let end = self.legs.last().map_or(0.0, |leg| leg.at.flat(goal)) / 100.0;
            log_debug!(
                LOG,
                "over land: {:.0} m on foot, {:.0} m swimming, {:.0} m up walls, {:.0} m down ledges, {:.0} m through the air, to {end:.0} m from the goal",
                far(How::Walk),
                far(How::Swim),
                far(How::Climb),
                far(How::Drop),
                far(How::Fly)
            );
            // (Found from where it stands, nothing of it lies behind: struck off as far as one is that it comes back to, its first steps
            // would be taken slantwise over what they lead about.)
            while self.legs.first().is_some_and(|leg| !leg.how.leaps() && me.at.flat(leg.at) < CELL / 2.0) {
                self.legs.remove(0);
            }
        }
        let Some(first) = self.legs.first().copied() else { return Ok(None) };
        let leap = self.legs.iter().position(|leg| leg.how.leaps());
        // (It gets its breath back on the way to a wall or a deep drop, rather than right before it.)
        self.saves = leap.filter(|i| me.at.flat(if *i > 0 { self.legs[*i - 1].at } else { me.at }) < SAVES).and_then(|i| {
            let from = if i > 0 { self.legs[i - 1].at.z } else { me.at.z };
            breath(self.legs[i].how, self.legs[i].at.z - from)
        });
        if first.how.leaps() && !me.swimming && !self.dash && self.saves.is_some_and(|need| me.stamina < need) {
            self.rests = true;
            return Ok(Some(Way::default()));
        }
        let now = Instant::now();
        let draughts = if first.how == How::Fly { self.land.draughts(bridge)? } else { Vec::new() };
        if let Some(draught) = draughts.into_iter().min_by(|a, b| me.at.far(a.at).total_cmp(&me.at.far(b.at))) {
            log_debug!(LOG, "up on a draught of air {:.0} m off: to land {:.0} m off, {:.0} m up", me.at.flat(draught.at) / 100.0, me.at.flat(first.at) / 100.0, (first.at.z - me.at.z) / 100.0);
            self.legs.remove(0);
            (self.hop, self.rises, self.draught) = (Some((first.at, now + SOARS.3)), false, Some(draught));
            return Ok(Some(Way::default()));
        }
        if first.how.leaps() {
            let down = first.how == How::Drop;
            let feeler = Feeler { bridge, body: &me.body };
            // (A step or two down it simply walks, about what stands in between.)
            if down && me.at.z - first.at.z < STEPS.0 {
                let lane = way(bridge, &me.body, me.at, first.at, STEPS.1)?;
                if lane.last().is_some_and(|end| end.flat(first.at) < STEPS.1 * 1.5) {
                    self.legs.remove(0);
                    (self.lane, self.laned, self.rests) = (lane, None, true);
                    return Ok(Some(Way::default()));
                }
            }
            // (The lie of the land is known in steps of three metres only: where exactly the edge is, and which way it is straight over
            // it, is felt out. Run at aslant it would be run along.)
            let to = if down { feeler.edge(me.at, first.at)? } else { None };
            log_debug!(
                LOG,
                "{}: {:.0} m off, {:.0} m up{}",
                if down { "down a ledge" } else { "up a wall" },
                me.at.flat(first.at) / 100.0,
                (first.at.z - me.at.z) / 100.0,
                to.map_or(String::new(), |to| format!("; over the edge {:.0} m off, {:.0} degrees aside", me.at.flat(to) / 100.0, turn(me.at.yaw(first.at), me.at.yaw(to))))
            );
            self.legs.remove(0);
            (self.hop, self.rises) = (Some((to.unwrap_or(first.at), now + HOP.1)), !down);
            return Ok(Some(Way::default()));
        }
        let (mut ahead, mut last, mut stretch) = (0.0, me.at, Vec::new());
        for leg in &self.legs[..leap.unwrap_or(self.legs.len())] {
            ahead += last.far(leg.at);
            last = leg.at;
            if ahead > STRETCH && !stretch.is_empty() {
                break;
            }
            stretch.push((leg.at, ahead));
        }
        let n = stretch.len();
        let mut some = vec![n - 1, n * 3 / 4, n / 2, n / 4, 0];
        some.dedup();
        let (ways, _) = straight(bridge, me, &some.iter().map(|i| stretch[*i].0).collect::<Vec<_>>())?;
        // (The furthest place it gets to without going back or round, first; then straight over ground the navigation has no such
        // way across; and a long way round only when nothing else is left.)
        let leads = |(i, way): &(&usize, Way), more: (f64, f64)| way.whole && way.length < stretch[**i].1 * more.0 + more.1;
        let near = |i: &usize| stretch[*i].1 < AHEAD && leap != Some(*i + 1);
        let mut ways: Vec<(&usize, Way)> = some.iter().zip(ways).collect();
        let found = ways.iter().position(|one| leads(one, STRAIGHTLY) && !near(one.0));
        let blind = found.is_none() && !self.round;
        self.round = false;
        let found = found.or_else(|| ways.iter().position(|one| !blind && leads(one, ROUND)));
        if let Some((i, way)) = found.map(|at| ways.swap_remove(at)) {
            if !leads(&(i, way.clone()), STRAIGHTLY) {
                log_debug!(LOG, "a way round: {:.0} m to get {:.0} m on", way.length / 100.0, stretch[*i].1 / 100.0);
            }
            (self.stage, self.nearest, self.balks) = (Some(stretch[*i].0), None, 0);
            log_debug!(LOG, "on by {} corners, {:.0} m, to {:.0} m off at {:.0} {:.0}", way.corners.len(), way.length / 100.0, me.at.flat(stretch[*i].0) / 100.0, stretch[*i].0.x, stretch[*i].0.y);
            self.near = if leap == Some(i + 1) { STAGE.1 } else { STAGE.0 };
            return Ok(Some(Way { whole: false, known: false, ..way }));
        }
        let mut i = stretch.iter().rposition(|(_, ahead)| *ahead < BLIND.0).unwrap_or(0);
        // (Where the navigation knows no way there is a reason for it, as like as not: a rock that is not seen from above, or a cliff. The
        // way is felt out first, and leads about what stands there, rather than the character up against it.)
        if !me.swimming && self.legs[..=i].iter().all(|leg| leg.how == How::Walk) {
            let feeler = Feeler { bridge, body: &me.body };
            let met = feeler.met(me.at, &stretch[..=i].iter().map(|(at, _)| *at).collect::<Vec<_>>())?;
            let (free, first) = (met.iter().rposition(Option::is_none), stretch[0].0);
            if let (None, Some(rock)) = (free, met.first().copied().flatten()) {
                self.land.bar(me.at, first, rock);
                if self.balks < BALKS {
                    (self.balks, self.routes, self.kept) = (self.balks + 1, self.routes.saturating_sub(1), None);
                    self.legs.clear();
                    return self.overland(bridge, me, goal);
                }
                log_debug!(LOG, "barred {BALKS} times straight on, the last time {:.0} m off on the way to {:.0} {:.0}", me.at.flat(rock) / 100.0, first.x, first.y);
                let lane = way(bridge, &me.body, me.at, first, STEPS.1)?;
                if lane.last().is_some_and(|end| end.flat(first) < STEPS.1 * 1.5) {
                    self.legs.remove(0);
                    (self.lane, self.laned, self.rests, self.balks) = (lane, None, true, 0);
                    return Ok(Some(Way::default()));
                }
                // (Barred all round it is down in a hole: seen from above that is level ground, and it would be led into it again and again.)
                self.spoils(me.at, now);
                if self.climb_out(bridge, me, goal, now)? {
                    self.balks = 0;
                    return Ok(Some(Way::default()));
                }
            }
            if self.balks > 0 {
                log_debug!(LOG, "about what stands in the way, found at the {}. time", self.balks + 1);
            }
            i = free.unwrap_or(i);
        }
        self.balks = 0;
        let to = stretch[i].0;
        self.legs.drain(..=i);
        (self.hop, self.rises) = (Some((to, now + Duration::from_secs_f64(me.at.flat(to) / 250.0 + 1.5))), false);
        log_debug!(LOG, "straight on, {:.0} m, to {:.0} {:.0}", me.at.flat(to) / 100.0, to.x, to.y);
        Ok(Some(Way::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_by_corners_is_told_pace_by_pace() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let all = paced(at(0.0, 0.0), &[at(2000.0, 0.0), at(2000.0, 500.0)], 900.0);
        assert_eq!(all.len(), 4);
        assert!(all.windows(2).all(|two| two[0].flat(two[1]) <= 900.0) && all[2] == at(2000.0, 0.0) && all[3] == at(2000.0, 500.0));
        assert!(paced(at(0.0, 0.0), &[], 900.0).is_empty());
    }

    #[test]
    fn it_has_the_breath_for_the_glider_before_it_leaps() {
        assert_eq!((breath(How::Walk, 0.0), breath(How::Drop, -500.0)), (None, None), "down a low ledge it takes none");
        assert!(breath(How::Drop, -2500.0) >= Some(0.5) && breath(How::Fly, 800.0) >= Some(0.8));
        assert!(breath(How::Climb, 400.0) < breath(How::Climb, 700.0));
    }
}
