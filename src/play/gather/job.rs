//! Getting one thing after another: which is nearest by the way that leads to it, going there, and taking, opening or
//! striking it. Something is taken as soon as the game offers it, a few steps off and with the eyes ahead; what gives
//! nothing is left as soon as that shows.

use std::time::{Duration, Instant};

use super::{about, beside, face, holds, kind, still, whole, Find, How};
use crate::base::{JsonExt, FASTER};
use crate::bridge::model::Place;
use crate::bridge::{BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;
use crate::play::goals;
use crate::play::senses::Me;
use crate::play::walk::{self, Progress};
use crate::play::wilds::prizes::COLLECTED;
use crate::play::{beat, spot, Player, Step, CLEAR, EYES, HURT, LEAVE, TOOLS};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.gather");

/// How far the character looks for things to gather, a little at first and further when there is nothing; the last is
/// the whole world.
const REACHES: [f64; 5] = [2500.0, 6000.0, 15000.0, 40000.0, 2.0e6];
/// Of how many things, the nearest as the crow flies, the ways are compared.
const COMPARED: usize = 8;
/// How far to the side it looks on a long walk for what is worth turning aside for, and how often.
const BESIDES: (f64, Duration) = (3500.0, Duration::from_millis(2000));
/// How much longer a walk may get for something by the way: for what counts for the achievements, for a chest or an egg, and
/// for what lies about everywhere.
const DETOURS: [(&[&str], f64); 3] = [(&["Relic", "Note", "Statue", "Cage"], 6000.0), (&["Chest", "Chest2", "Chest4", "Chest6", "Egg", "Gift", "PalSphere"], 2500.0), (&[], 700.0)];
/// How near something is gone to straight, without a way to it.
const BESIDE: f64 = 300.0;
/// How long one find may take from beginning to end, besides the time to walk there.
const PATIENCE: Duration = Duration::from_secs(45);
/// How near the character goes to what it takes or opens, and to what it strikes.
const NEAR: (f64, f64) = (60.0, 150.0);
/// How near the face of a rock is when blows are sure to reach it, how near when they still do, and from how near on it is run up to
/// straight: the walker would look for a way around it.
const FACE: (f64, f64, f64) = (160.0, 190.0, 600.0);
/// From how near its middle a rock is struck at whose face is not to be seen, and for how long one close by is come no nearer to before
/// it is left.
const HIDDEN: (f64, Duration) = (350.0, Duration::from_secs(6));
/// How near something must be for not coming any nearer to mean that the character is up against it.
const AGAINST: f64 = 700.0;
/// How much nearer it must have come not to be up against it, and in what time.
const CLOSER: (f64, Duration) = (25.0, Duration::from_millis(600));
/// From how far off blows that never told were struck too early, held up by something on the way; and how often it walks on then, each time
/// slower to believe that it is there.
const EARLY: (f64, u32) = (300.0, 2);
/// How long the game is given to offer what the character stands at.
const OFFER: Duration = Duration::from_millis(1200 / FASTER);
/// How long a press takes to get something at the most, and holding the key to open something.
const GIVES: (Duration, Duration) = (Duration::from_millis(1100 / FASTER), Duration::from_millis(4200));
/// How long blows may come to nothing before the button is pressed anew, and after that the character shifts its feet; and how often
/// that is tried. (A blow takes two thirds of a second.)
const VAIN: (Duration, u32) = (Duration::from_millis(1300 / FASTER), 4);
/// How far it may have moved, and how long ago it was at a thing, to go on striking it from where it stands.
const STAYS: (f64, Duration) = (120.0, Duration::from_secs(6));
/// How long it strikes before what matters most is weighed again (there may be enough of it).
const ROUND: Duration = Duration::from_secs(4);
/// How far down and up it looks at what it strikes, in degrees; and how far down when that lies well below it (looking ahead its blows
/// go over it).
const LOOK: (f64, f64, f64) = (-12.0, 15.0, -45.0);
/// How soon something is given up for it to be tried again before long, and how long that is.
const SOON: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(45));
/// What a mission may have the character go to, and nothing else meanwhile.
const STATUE: &str = "Statue";
/// The class of the statues, by a part of its name.
const FAST: &str = "FastTravelPoint";
/// How far above the foot of something the character stands when it has got on top of it (its own middle is some 90 up).
const ATOP: f64 = 150.0;
/// How often something may be taken in passing.
const PASSING: Duration = Duration::from_millis(700);
/// The load over which it does not turn aside for what adds to it.
const LOADED: f64 = 0.7;
/// The load, as a share of what can be carried, over which nothing is taken in passing, and over which nothing heavy is: what of that is
/// too much is only thrown away again.
const FULL: (f64, f64) = (0.7, 0.6);
/// The load over which it thinks again before it goes on to the next rock, and over which it strikes no more at the one it is at: what
/// breaks off comes to the pack by itself, and one big rock gives more than can be carried.
const LOADS: f64 = 0.8;
/// What is heavy, by parts of the classes' names: it lies about everywhere.
const HEAVY: [&str; 2] = ["Log", "Stone"];

/// Something being gathered.
#[derive(Debug)]
pub struct Job {
    /// what
    pub find: Find,
    /// since when
    since: Instant,
    /// how near the character has come, and when
    nearest: (f64, Instant),
    /// since when it is at it
    at: Option<Instant>,
    /// what it carried and how much was left of the thing when a blow last told, and when that was
    told: Option<(f64, Option<f64>, Instant)>,
    /// how often it shifted its feet
    shifts: u32,
    /// whether a blow ever told
    hit: bool,
    /// how often it struck at it before it was there
    early: u32,
    /// whether it runs up to it straight
    straight: bool,
}

/// How much longer a walk may get for what gives this.
fn detour(gives: &str) -> f64 {
    DETOURS.iter().find(|(what, _)| what.is_empty() || what.contains(&gives)).map_or(0.0, |(_, most)| *most)
}

impl Job {
    /// Begins with something.
    fn new(find: Find) -> Job {
        let now = Instant::now();
        Job { find, since: now, nearest: (f64::MAX, now), at: None, told: None, shifts: 0, hit: false, early: 0, straight: false }
    }

    /// Whether the character has come as near as it gets: within `near`, or up against the thing.
    fn arrived(&mut self, me: &Me, near: f64) -> bool {
        let (far, now) = (me.at.flat(self.find.at), Instant::now());
        if far < self.nearest.0 - CLOSER.0 {
            self.nearest = (far, now);
        }
        far <= near || far < AGAINST && !me.climbing && now - self.nearest.1 > CLOSER.1 * (1 + 3 * self.early)
    }

    /// Whether the character has come near enough to a rock for its blows to reach it, with its `face` so far off: of one hidden
    /// behind something its middle tells.
    fn at_rock(&mut self, me: &Me, face: Option<f64>) -> bool {
        let up = self.arrived(me, NEAR.1);
        match face {
            Some(far) => far <= FACE.0 || up && far <= FACE.1,
            None => up && me.at.flat(self.find.at) < HIDDEN.0,
        }
    }
}

impl Player {
    /// Picks the thing that gives one of what is wanted to which the shortest way leads.
    pub(in crate::play) fn look_for(&mut self, me: &Me, wanted: &[&str]) -> Result<Step, BridgeError> {
        let now = Instant::now();
        self.left.retain(|_, until| *until > now);
        // (Still at the one it was striking it goes on with that: to compare it with all others would take longer than a blow does, and
        // walked up to anew it would only step around it.)
        if let Some((find, at, since)) = self.struck_at.take() {
            if wanted.contains(&find.gives) && me.at.far(at) < STAYS.0 && since.elapsed() < STAYS.1 && still(&self.bridge, &find)? {
                self.job = Some(Job { at: Some(now), ..Job::new(find) });
                return Ok(Step::Acted);
            }
        }
        // (Getting well it keeps further from everybody, and goes past nobody for it.)
        let (strong, clearance) = (self.shunned(me), if self.ails() { walk::SHUN } else { CLEAR });
        // (What lies much higher or lower is a detour as long as several times that height.)
        let cost = |f: &Find| me.at.flat(f.at) + 3.0 * (me.at.z - f.at.z).abs();
        let (mut best, mut within): (Option<(f64, Find)>, f64) = (None, 0.0);
        // (What is shut off, and the one of those a way leads to past somebody too strong that keeps the furthest from them.)
        let (mut shut, mut guarded): (Vec<Find>, Option<(f64, f64, Find)>) = (Vec::new(), None);
        // (Each question takes as long as the game does to draw a picture: what is near is asked for once, and not anew for each reach.)
        let near = about(&self.bridge, me.at, super::LOADED, wanted)?;
        for reach in REACHES {
            let mut finds = if reach > super::LOADED { about(&self.bridge, me.at, reach, wanted)? } else { near.iter().filter(|f| me.at.far(f.at) < reach).cloned().collect() };
            finds.retain(|f| wanted.contains(&f.gives) && me.at.far(f.at) >= within && !self.left.contains_key(&spot(f.at)) && !strong.iter().any(|at| f.at.far(*at) < clearance));
            finds.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
            finds.truncate(COMPARED);
            let ways = walk::ways(&self.bridge, me, &finds.iter().map(|f| f.at).collect::<Vec<_>>())?;
            for (find, way) in finds.into_iter().zip(ways) {
                let clear = strong.iter().map(|at| walk::passes(me.at, &way.corners, find.at, *at)).fold(f64::MAX, f64::min);
                if me.at.far(find.at) > BESIDE && !walk::leads(me, find.at, &way) {
                    self.left.insert(spot(find.at), now + LEAVE);
                    shut.push(find);
                } else if clear < clearance {
                    if guarded.as_ref().is_none_or(|(most, ..)| clear > *most) {
                        guarded = Some((clear, way.length, find));
                    }
                } else if best.as_ref().is_none_or(|(length, _)| way.length < *length) {
                    best = Some((way.length, find));
                }
            }
            // (Anything further off has a way at least as long as this reach.)
            if best.as_ref().is_some_and(|(length, _)| *length <= reach) {
                break;
            }
            within = reach;
        }
        let Some((length, find)) = best.or(guarded.filter(|_| !self.ails()).map(|(_, length, find)| (length, find))) else {
            // (No way to anything in the world: it is the character that is cut off, and the things are as good as they were.
            // It makes for the nearest, which takes it to where there are ways again.)
            log_debug!(LOG, "no way leads to any of {}", wanted.join(", "));
            shut.iter().for_each(|find| _ = self.left.remove(&spot(find.at)));
            self.job = shut.into_iter().next().map(Job::new);
            // (Hungry it does not stand there until some grow: it gets them elsewhere.)
            if self.job.is_none() && wanted.contains(&"Berries") {
                self.put_aside(goals::FOOD, "nothing to eat grows about here");
                self.weighed = None;
            }
            return Ok(if self.job.is_some() { Step::Acted } else { Step::Waited });
        };
        log_debug!(LOG, "for {}: {:.0} m away, {:.0} m to walk, chosen in {} ms", find.gives, me.at.far(find.at) / 100.0, length / 100.0, now.elapsed().as_millis());
        self.job = Some(Job::new(find));
        Ok(Step::Acted)
    }

    /// On a long walk `to` somewhere: turns aside for one of what is `wanted`, when there is one close by and it makes the walk
    /// no longer than it is worth.
    pub(in crate::play) fn turn_aside(&mut self, me: &Me, to: Place, wanted: &[&str]) -> Result<bool, BridgeError> {
        // (Nor when it is hurt: then it makes its way on and gets well.)
        if self.looked.is_some_and(|at| at.elapsed() < BESIDES.1) || me.climbing || me.health < HURT {
            return Ok(false);
        }
        let now = Instant::now();
        self.looked = Some(now);
        self.left.retain(|_, until| *until > now);
        let strong = self.shunned(me);
        let mut finds = beside(&self.bridge, me.at, BESIDES.0)?;
        let longer = |f: &Find, way: f64| way + f.at.flat(to) - me.at.flat(to);
        // (Loaded as it is it goes only for what weighs nothing.)
        finds.retain(|f| me.load < LOADED || DETOURS[0].0.contains(&f.gives));
        finds.retain(|f| wanted.contains(&f.gives) && longer(f, me.at.far(f.at)) < detour(f.gives) && !self.left.contains_key(&spot(f.at)) && !strong.iter().any(|at| f.at.far(*at) < CLEAR));
        finds.sort_by(|a, b| me.at.far(a.at).total_cmp(&me.at.far(b.at)));
        finds.truncate(COMPARED);
        let ways = walk::ways(&self.bridge, me, &finds.iter().map(|f| f.at).collect::<Vec<_>>())?;
        let best = finds.into_iter().zip(ways).filter(|(f, way)| longer(f, way.length) < detour(f.gives) && (way.whole || me.at.far(f.at) < BESIDE)).min_by(|a, b| a.1.length.total_cmp(&b.1.length));
        let Some((find, way)) = best else { return Ok(false) };
        log_debug!(LOG, "aside for {}: {:.0} m to walk", find.gives, way.length / 100.0);
        self.job = Some(Job::new(find));
        Ok(true)
    }

    /// Begins with the effigy or the note that lies at a place. Whether there is one that it did not leave before.
    pub(in crate::play) fn take_up(&mut self, at: Place) -> Result<bool, BridgeError> {
        let all = beside(&self.bridge, at, BESIDE)?;
        let find = all.into_iter().filter(|f| COLLECTED.contains(&f.gives) && !self.left.contains_key(&spot(f.at))).min_by(|a, b| at.far(a.at).total_cmp(&at.far(b.at)));
        self.job = find.map(Job::new);
        Ok(self.job.is_some())
    }

    /// Ends the gathering of one thing: it was got, or it is left alone for a while, longer each time.
    fn end(&mut self, got: bool, why: &str) -> Result<Step, BridgeError> {
        if let Some(job) = self.job.take() {
            log_debug!(LOG, "{} {} after {:.0} s: {why}", if got { "got" } else { "left" }, job.find.gives, job.since.elapsed().as_secs_f64());
            let vain = self.vain.entry(spot(job.find.at)).or_insert(0);
            *vain = if got { 0 } else { *vain + 1 };
            // (After a rock comes the next one, without weighing all there is to do in between.)
            // (But for as long as it can still run with what it has on its back.)
            self.more = got && job.find.how == How::Strike && self.load < LOADS;
            // (Which are left to be taken is looked up every now and then only: it would go on to this one.)
            if got && COLLECTED.contains(&job.find.gives) {
                self.prizes.retain(|one| one.at.far(job.find.at) > BESIDE);
                self.weighed = None;
            }
            let statue = job.find.gives == STATUE;
            // (Given up at once it may only have been out of sight of a way: just after the world has loaded there are none.)
            let long = if !got && job.since.elapsed() < SOON.0 { SOON.1 } else { LEAVE * 4_u32.pow((*vain).saturating_sub(1).min(4)) };
            self.left.insert(spot(job.find.at), Instant::now() + long);
            if statue && got {
                self.tries.remove(STATUE);
                (self.camp.1, self.roads.1) = (None, None);
            } else if statue {
                self.tried(STATUE, 3, "none can be got to");
                if let Some(until) = self.aside.get_mut(STATUE) {
                    *until = Instant::now() + SOON.1;
                }
            }
        }
        Ok(Step::Acted)
    }

    /// Takes what the game offers in passing, without stopping for it.
    pub(in crate::play) fn pass(&mut self, me: &Me) -> Result<(), BridgeError> {
        let Some(offered) =
            me.offered.as_ref().filter(|(_, what)| me.load < if HEAVY.iter().any(|heavy| what.contains(heavy)) { FULL.1 } else { FULL.0 } && self.passed.is_none_or(|at| at.elapsed() > PASSING))
        else {
            return Ok(());
        };
        let own = self.job.as_ref().is_some_and(|job| job.find.id == offered.0);
        let taken = || Ok::<bool, BridgeError>(offered.1.contains(FAST) && self.bridge.get(&offered.0, &["bUnlocked"])?[0].flag());
        // (A statue it has unlocked opens the map of the world instead.)
        if !own && matches!(kind(&offered.1), Some((_, How::Take))) && !taken()? {
            self.passed = Some(Instant::now());
            log_debug!(LOG, "taking a {} in passing", offered.1);
            self.bridge.input(&[Input::Tap("F")])?;
        }
        Ok(())
    }

    /// Goes on with what is being gathered.
    pub(in crate::play) fn go_on(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let Some(job) = &mut self.job else { return Ok(Step::Waited) };
        if job.since.elapsed() > PATIENCE + Duration::from_secs_f64(me.at.flat(job.find.at) / 200.0) && job.told.is_none() {
            return self.end(false, "it takes too long");
        }
        let strike = job.find.how == How::Strike;
        let (goal, near) = (job.find.at, if strike { NEAR.1 } else { NEAR.0 });
        let offered = !strike && me.offered.as_ref().is_some_and(|(id, _)| *id == job.find.id);
        let rock = strike && !job.find.id.contains('#');
        let face = if rock && job.at.is_none() && me.at.flat(goal) < AGAINST + FACE.2 { face(&self.bridge, me, &job.find)? } else { None };
        let there = offered || job.at.is_some() || if rock { job.at_rock(me, face) } else { job.arrived(me, near) };
        if !there {
            if rock && me.at.flat(goal) < AGAINST && job.nearest.1.elapsed() > HIDDEN.1 {
                return self.end(false, "it comes no nearer to it");
            }
            if face.is_some_and(|far| far < FACE.2) && job.early == 0 && !me.climbing && !me.falling {
                if !std::mem::replace(&mut job.straight, true) {
                    self.walker.stop(&self.bridge)?;
                }
                self.bridge.input(&[Input::Look([me.at.yaw(goal), LOOK.0]), Input::Hold("W", 250)])?;
                return Ok(Step::Acted);
            }
            job.straight = false;
            return match self.walker.to(&self.bridge, me, goal, if rock { HIDDEN.0 * 0.6 } else { near * 0.8 })? {
                Progress::Stuck => self.end(false, "it cannot be got to"),
                Progress::Walking | Progress::There => Ok(Step::Acted),
            };
        }
        if job.at.is_none() {
            job.at = Some(Instant::now());
            self.walker.stop(&self.bridge)?;
        }
        match (strike, offered) {
            (true, _) => self.strike_at(me),
            (false, true) => self.take(),
            (false, false) => self.find_hold(me),
        }
    }

    /// Takes or opens what the game offers.
    fn take(&mut self) -> Result<Step, BridgeError> {
        let Some(job) = &self.job else { return Ok(Step::Waited) };
        let find = job.find.clone();
        // (Most chests open at a touch of the key: held down, it would do nothing but hold the character up.)
        let held = if find.how == How::Open { holds(&self.bridge, &find)? } else { 0.0 };
        let (input, most) = if held > 0.0 { (Input::Hold("F", (held * 1000.0) as u64 + 1200), GIVES.1) } else { (Input::Tap("F"), GIVES.0) };
        self.bridge.input(&[input])?;
        let since = Instant::now();
        while since.elapsed() < most {
            beat(if held > 0.0 { 70 } else { 30 });
            if !still(&self.bridge, &find)? {
                log_debug!(LOG, "{} {} ms after the key", if held > 0.0 { "open" } else { "had" }, since.elapsed().as_millis());
                self.bridge.input(&[Input::Stop])?;
                return self.end(true, "it is taken");
            }
        }
        self.end(false, "it does not give")
    }

    /// At something the game does not offer: a step to one side and another, then it is left.
    fn find_hold(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let Some(job) = &mut self.job else { return Ok(Step::Waited) };
        if job.at.is_some_and(|at| at.elapsed() > OFFER) {
            if !still(&self.bridge, &job.find.clone())? {
                return self.end(true, "it is gone");
            }
            return self.end(false, "it is not offered");
        }
        job.shifts += 1;
        let key = ["W", "A", "D", "S"][job.shifts as usize % 4];
        let yaw = me.at.yaw(job.find.at);
        self.bridge.input(&[Input::Look([yaw, LOOK.0]), Input::Hold(key, 150)])?;
        beat(120);
        Ok(Step::Acted)
    }

    /// Strikes at something until it breaks, as long as the blows tell: the pack gets heavier, or less of it is left.
    fn strike_at(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let Some(job) = &self.job else { return Ok(Step::Waited) };
        let (find, now) = (job.find.clone(), Instant::now());
        if !still(&self.bridge, &find)? {
            return self.end(true, "it is gone");
        }
        if me.load >= LOADS {
            let hit = job.hit;
            self.bridge.input(&[Input::Release("LeftMouseButton")])?;
            return self.end(hit, "there is no carrying more of it");
        }
        let left = whole(&self.bridge, &find)?;
        if job.told.is_none() {
            let tool = if find.gives == "Wood" { TOOLS.0 } else { TOOLS.1 };
            let other = if tool == TOOLS.0 { TOOLS.1 } else { TOOLS.0 };
            if !self.wield(tool)? && !self.wield(other)? {
                return self.end(false, "there is no tool for it that is whole");
            }
        }
        let Some(job) = &mut self.job else { return Ok(Step::Waited) };
        let (load, before, since) = *job.told.get_or_insert((me.load, left, Instant::now()));
        let down = if me.at.z - find.at.z > ATOP { LOOK.2 } else { LOOK.0 };
        let look = Input::Look([me.at.yaw(find.at), me.at.pitch(find.at, EYES).clamp(down, LOOK.1)]);
        if me.load > load || left < before {
            if !job.hit {
                log_debug!(LOG, "the first blow told {} ms after it was there, {:.0} cm from its middle", job.at.map_or(0, |at| at.elapsed().as_millis()), me.at.flat(find.at));
            }
            (job.told, job.shifts, job.hit) = (Some((me.load, left, now)), 0, true);
        } else if since.elapsed() > VAIN.0 {
            if job.shifts > 0 && !job.hit && job.early < EARLY.1 && me.at.flat(find.at) > EARLY.0 {
                log_debug!(LOG, "still {:.0} cm from it: on to it", me.at.flat(find.at));
                (job.at, job.told, job.shifts, job.early, job.nearest) = (None, None, 0, job.early + 1, (f64::MAX, now));
                self.bridge.input(&[Input::Release("LeftMouseButton")])?;
                return Ok(Step::Acted);
            }
            if job.shifts >= VAIN.1 {
                log_debug!(LOG, "{:.0} cm from it, {:.0} cm up, {:?} of it left", me.at.flat(find.at), find.at.z - me.at.z, left);
                return self.end(false, "the blows tell nothing");
            }
            // (The game wants the button pressed anew after the character ate or was held up: held on, it does nothing any more.)
            let shifts = job.shifts;
            (job.told, job.shifts) = (Some((me.load, left, now)), shifts + 1);
            self.bridge.input(&[look.clone(), Input::Release("LeftMouseButton")])?;
            beat(80);
            if shifts == 0 {
                self.bridge.input(&[look, Input::Hold("LeftMouseButton", 1500)])?;
                return Ok(Step::Acted);
            }
            // (Then up closer, from one side and from the other. Standing on top of it, back down first.)
            let key = if me.at.z - find.at.z > ATOP && shifts == 1 { "S" } else { ["W", "A", "D"][(shifts as usize - 1) % 3] };
            self.bridge.input(&[look, Input::Hold(key, 350), Input::Hold("W", if key == "S" { 0 } else { 200 })])?;
            beat(300);
            return Ok(Step::Acted);
        }
        // (The blows go on while it is weighed again what matters most, so that no time is lost over it.)
        // (Not while they tell nothing: begun anew, the count of blows in vain would be too, and there would be no end to them.)
        self.bridge.input(&[look, Input::Hold("LeftMouseButton", 1500)])?;
        if job.shifts == 0 && since.elapsed() < VAIN.0 && job.at.is_some_and(|at| at.elapsed() > ROUND) {
            self.struck_at = self.job.take().map(|job| (job.find, me.at, now));
            return Ok(Step::Acted);
        }
        beat(120);
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_gets_longer_only_for_what_is_worth_it() {
        assert!(detour("Relic") > detour("Chest") && detour("Chest") > detour("Berries") && detour("Berries") > 0.0);
    }

    #[test]
    fn up_against_something_big_is_near_enough() {
        let find = Find { id: "1.1.1".into(), at: Place { x: 1000.0, y: 0.0, z: 0.0 }, gives: "Stone", how: How::Strike };
        let mut job = Job::new(find);
        let me = |x: f64| Me { at: Place { x, y: 0.0, z: 0.0 }, ..Me::default() };
        assert!(!job.arrived(&me(0.0), NEAR.1), "far off");
        assert!(job.arrived(&me(900.0), NEAR.1), "at it");
        job.nearest = (400.0, Instant::now());
        assert!(!job.arrived(&me(610.0), NEAR.1), "only just come this near");
        job.nearest.1 = Instant::now().checked_sub(CLOSER.1 * 2).unwrap();
        assert!(job.arrived(&me(610.0), NEAR.1), "it comes no nearer: this is a big rock");
        job.early = 1;
        assert!(!job.arrived(&me(610.0), NEAR.1), "after blows at nothing it is slower to believe that");
        job.nearest = (900.0, Instant::now().checked_sub(CLOSER.1 * 2).unwrap());
        assert!(!job.arrived(&me(110.0), NEAR.1), "held up far from it is not at it");
    }

    #[test]
    fn a_rock_is_struck_as_soon_as_its_face_is_within_reach() {
        let find = Find { id: "1.1.1".into(), at: Place { x: 1000.0, y: 0.0, z: 0.0 }, gives: "CopperOre", how: How::Strike };
        let me = |x: f64| Me { at: Place { x, y: 0.0, z: 0.0 }, ..Me::default() };
        let held_up = |x: f64| Job { nearest: (1000.0 - x, Instant::now().checked_sub(CLOSER.1 * 2).unwrap()), ..Job::new(find.clone()) };
        assert!(Job::new(find.clone()).at_rock(&me(560.0), Some(155.0)), "its middle is four metres off: that is a big one");
        assert!(!Job::new(find.clone()).at_rock(&me(560.0), Some(185.0)), "a step nearer yet");
        assert!(held_up(560.0).at_rock(&me(560.0), Some(185.0)), "unless it gets no nearer");
        assert!(!held_up(508.0).at_rock(&me(508.0), Some(300.0)), "not at the air in front of it");
        assert!(!held_up(508.0).at_rock(&me(508.0), None) && held_up(700.0).at_rock(&me(700.0), None), "behind something only close by");
    }
}
