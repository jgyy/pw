//! Getting away from whom it cannot beat, and telling who that is: those far above its level, predators, whoever blows himself up, and
//! more of them at a time than it has the health for.

use std::time::{Duration, Instant};

use super::super::goals::Goal;
use super::super::senses::{Me, Other};
use super::super::walk::{self, Progress};
use super::super::{pals, spot, Player, Step, GANG, HURT, HURTS, LEAVE, STRONGER};
use super::mend::clearest;
use crate::base::FASTER;
use crate::bridge::model::Place;
use crate::bridge::{BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.play");

/// How near somebody too strong who fights may come (most leave alone who leaves them alone: those are only walked around).
const WIDE: f64 = 1800.0;
/// How far it gets away from one that is too strong for it, and for how long it goes on with that after it last saw that one fight: some
/// strike from 25 m off, and who stops as soon as they are out of reach is caught up with again.
const FAR: (f64, Duration) = (4400.0, Duration::from_millis(6000 / FASTER));
/// For how long it lets go of the one it was after where it had to run.
const RAN: Duration = Duration::from_secs(40);
/// Where it looks for a place to run to: how far aside of straight away, in degrees, and how far off; and for how long it
/// keeps to one.
const AWAY: ([f64; 7], f64, Duration) = ([0.0, 35.0, -35.0, 70.0, -70.0, 110.0, -110.0], 2500.0, Duration::from_secs(4));
/// How near one that fights is at the character itself.
const AT_ONE: f64 = 600.0;
/// How much further off than the nearest the one may be that it is fighting already, in centimetres, for it to go on with that one.
const STICKS: f64 = 700.0;
/// How long one that blows itself up takes to, and how near it is worth rolling away from then, and how soon before.
const FUSE: (Duration, f64, Duration) = (Duration::from_millis(5000 / FASTER), 900.0, Duration::from_millis(450 / FASTER));
/// How near that place it has run far enough.
pub(super) const REACHED: f64 = 250.0;
/// For how long the hardest blow it had is kept in mind: as long as a fight lasts.
const SORE: Duration = Duration::from_secs(20);

impl Player {
    /// Tells what it was at when it lost a good part of its health since the last look: whoever did it need not be who it fights.
    /// And keeps in mind the most that it lost at once in this fight.
    pub(in crate::play) fn feel_hurt(&mut self, me: &Me) -> f64 {
        self.load = me.load;
        let lost = self.health.replace(me.health).unwrap_or(0.0) - me.health;
        self.sore = self.sore.filter(|(_, at)| at.elapsed() < SORE);
        if lost < HURTS {
            return self.sore.map_or(0.0, |(most, _)| most);
        }
        self.sore = Some((self.sore.map_or(lost, |(most, _)| most.max(lost)), Instant::now()));
        let how = [(me.swimming, "swimming"), (me.climbing, "climbing"), (me.falling, "in the air"), (self.fleeing, "running away")];
        let how: Vec<&str> = how.iter().filter(|(is, _)| *is).map(|(_, how)| *how).collect();
        let near: Vec<String> = self.near.0.iter().filter(|o| o.fights && !o.owned).map(|o| format!("{} of level {} {:.0} m off", o.kind, o.level, me.at.far(o.at) / 100.0)).collect();
        log_debug!(LOG, "lost {:.0}% of its health, {:.0}% left, breath {:.0}%: {how:?}; {near:?} fight", lost * 100.0, me.health * 100.0, me.stamina * 100.0);
        self.sore.map_or(0.0, |(most, _)| most)
    }

    /// Who is fought off now. (One that it could not get at, and left aside, only once it is at the character itself. Whoever
    /// fights and is not fought off is run from: there is nothing between the two.)
    pub(in crate::play) fn fought(&self, me: &Me) -> Option<&Other> {
        let left = |o: &Other| self.aside.contains_key(&o.id) && self.foe.as_ref() != Some(&o.id) && me.at.far(o.at) > AT_ONE && !self.hunts(me, &o.id);
        let all = self.reckoned(me);
        let foe = pals::foe(&all, me, me.level + STRONGER, self.counts(me))?;
        // (Whom it has begun with it goes on with, as long as that one is about as near: of two that fight it now the one and now the
        // other is the nearer, and it would run to and fro between them and bring down neither.)
        let begun = all.iter().find(|o| self.foe.as_deref() == Some(o.id.as_str()) && o.fights && !o.owned && !left(o)).filter(|o| o.health > 0.0 && me.at.far(o.at) < me.at.far(foe.at) + STICKS);
        let foe = begun.unwrap_or(foe);
        self.near.0.iter().find(|o| o.id == foe.id).filter(|o| !left(o))
    }

    /// How near somebody who fights is to be reckoned with: those who are on their way as well, and on the run all who are still after it.
    /// (Counting only who is there already it would begin with the first of a pack, run as the next comes, and turn round again.)
    /// Badly hurt it gets as far from them as from those too strong for it: they come after it, and the next blow may be the last.
    fn counts(&self, me: &Me) -> f64 {
        match self.fleeing {
            true if me.health < HURT => FAR.0,
            true => WIDE * 1.5,
            false => WIDE,
        }
    }

    /// The nearest of those too strong for the character, and the predators that it is no match for.
    fn strong<'a>(&'a self, me: &'a Me) -> impl Iterator<Item = &'a Other> {
        let most = me.level + STRONGER;
        self.near.0.iter().filter(move |o| !o.owned && (o.level > most || o.predator() && !pals::takes_on(std::slice::from_ref(*o), me, o)))
    }

    /// Where nothing is to be got: by those too strong for the character, by those that blow themselves up, and where a gang
    /// is (one of them alone only when it is not well).
    pub(in crate::play) fn shunned(&self, me: &Me) -> Vec<Place> {
        let gangs = self.gangs.iter().filter(|(at, _)| me.health < pals::FIT || self.gangs.iter().any(|(other, _)| other != at && other.far(*at) < GANG.0));
        // (Those who leave others alone do nothing, however strong: a scholar, or an owl. But a boss does, once one of its kind is hit.)
        let strong = self.strong(me).filter(|o| o.fights || o.chief() || o.armed() || o.predator() || !o.person && self.hunters.attacks(&o.kind));
        // (Nor does it go back to those it has just run from.)
        let ran = self.minded().filter(|_| !self.fleeing);
        strong.map(|o| o.at).chain(ran).chain(self.bombs.iter().copied()).chain(gangs.map(|(at, _)| *at)).collect()
    }

    /// Where danger is: somebody too strong too near, or, when hurt, whoever is fighting near by and is not fought off.
    pub(in crate::play) fn danger(&self, me: &Me) -> Option<Place> {
        // (Once running it gets well away, or it would turn back at the edge of the danger again and again.)
        let wide = self.counts(me);
        // (People who do not fight do nothing: the guards of a village, or somebody a mission leads to.)
        // (Nor do the Pals that only graze, however strong.)
        let strong = self.strong(me).find(|o| (o.fights || o.predator()) && me.at.far(o.at) < if self.fleeing { FAR.0 } else { wide });
        // (One that blows itself up has to be got away from before it is there.)
        if let Some(bomb) = self.near.0.iter().find(|o| o.bomb() && (o.fights || o.lit) && me.at.far(o.at) < wide) {
            return Some(bomb.at);
        }
        // (And it is away only when nobody is after it any more for a good way about.)
        let reach = if self.fleeing { wide } else { pals::ATTACK };
        let stands = pals::stands(&self.reckoned(me), me, wide);
        let fights = |o: &&Other| !stands && o.fights && !o.owned && me.at.far(o.at) < if o.armed() { wide } else { reach };
        let fights = strong.or_else(|| self.near.0.iter().find(fights).filter(|_| self.fought(me).is_none())).map(|o| o.at);
        // (One that is at somebody else for a moment, such as its own Pal, is at the character again the next.)
        // (Of others it gets away as well before it stops, unless it is a match for them by then.)
        let after = |(at, seen, strong): &(Place, Instant, bool)| self.fleeing && seen.elapsed() < FAR.1 && me.at.far(*at) < if *strong { FAR.0 } else { wide } && (*strong || !stands);
        fights.or(self.threat.filter(after).map(|(at, ..)| at))
    }

    /// Runs away from a place.
    pub(in crate::play) fn flee(&mut self, me: &Me, from: Place) -> Result<Step, BridgeError> {
        if !self.fleeing {
            let who = self.near.0.iter().find(|o| o.at == from).map(|o| format!("a {} of level {}{}", o.kind, o.level, if o.fights { " that fights" } else { "" }));
            log_info!(LOG, "{} {:.0} m away: running (health {:.0}%)", who.unwrap_or_default(), me.at.far(from) / 100.0, me.health * 100.0);
        }
        self.mind();
        self.take_remedy(me)?;
        let strong = self.strong(me).any(|o| o.at == from);
        if self.near.0.iter().any(|o| o.at == from) {
            self.threat = Some((from, Instant::now(), strong));
        }
        // (What it was after there it lets go of, or it would turn round for that as soon as it is out of their reach.)
        if let Some(Goal::Catch(pal)) = self.goal.clone().filter(|_| !self.fleeing) {
            self.put_aside_for(&pal.id, "it has to run from those about it", RAN);
        }
        // (Nor does it go after another of their kind for a while, once they got the better of it.)
        let kind = self.near.0.iter().find(|o| o.at == from && !o.person && !self.fleeing && me.health < HURT).map(|o| o.kind.clone());
        if let Some(kind) = kind.filter(|kind| !self.given_up(kind)) {
            self.put_aside(&pals::hunt(&kind), "they got the better of it");
        }
        if let Some(job) = self.job.take() {
            self.left.insert(spot(job.find.at), Instant::now() + LEAVE);
        }
        // (Its own Pal keeps them busy meanwhile.)
        if let Some(foe) = self.near.0.iter().find(|o| o.at == from && o.fights).cloned() {
            self.send_out(me, &foe)?;
        }
        let to = match self.haven(me, from).filter(|_| self.fleeing) {
            Some(to) => to,
            None => self.refuge(me, from)?,
        };
        self.walker.dash = true;
        let gets = self.walker.to(&self.bridge, me, to, REACHED);
        self.walker.dash = false;
        if gets? != Progress::Walking {
            self.refuge = None;
        }
        // (A blast does nothing to somebody who is just rolling.)
        let goes_off = |o: &&Other| me.at.far(o.at) < FUSE.1 && self.fuses.get(&o.id).is_some_and(|since| since.elapsed() + FUSE.2 > FUSE.0);
        if self.near.0.iter().any(|o| goes_off(&o)) && self.rolled.is_none_or(|at| at.elapsed() > FUSE.2) {
            log_debug!(LOG, "one is about to blow itself up: rolling away");
            self.bridge.input(&[Input::Tap("LeftControl")])?;
            self.rolled = Some(Instant::now());
        }
        Ok(Step::Acted)
    }

    /// The place it runs to already, as long as that is still a good one.
    pub(super) fn haven(&self, me: &Me, from: Place) -> Option<Place> {
        let keeps = |(to, until): &(Place, Instant)| Instant::now() < *until && me.at.flat(*to) > REACHED && from.flat(*to) > me.at.flat(*to) * 0.8;
        self.refuge.filter(keeps).map(|(to, _)| to)
    }

    /// Where it runs to from a danger: as straight away from it as a way leads, and not to where others of them are. It keeps to that
    /// for a while, or it would turn this way and that.
    pub(super) fn refuge(&mut self, me: &Me, from: Place) -> Result<Place, BridgeError> {
        let far = me.at.flat(from).max(1.0);
        let (x, y) = ((me.at.x - from.x) / far, (me.at.y - from.y) / far);
        let places = AWAY.0.iter().map(|turn| {
            let (sin, cos) = turn.to_radians().sin_cos();
            Place { x: me.at.x + (x * cos - y * sin) * AWAY.1, y: me.at.y + (x * sin + y * cos) * AWAY.1, z: me.at.z }
        });
        let places: Vec<Place> = places.collect();
        let ways = walk::ways(&self.bridge, me, &places)?;
        let free: Vec<bool> = ways.iter().map(|way| way.whole && way.length < AWAY.1 * 1.6).collect();
        let others: Vec<Place> = self.near.0.iter().filter(|o| o.fights && !o.owned).map(|o| o.at).chain(self.minded()).chain([from]).collect();
        let found = clearest(&places, &free, &others).and_then(|i| ways[i].corners.last().copied());
        let to = found.unwrap_or(places[0]);
        self.refuge = Some((to, Instant::now() + AWAY.2));
        Ok(to)
    }
}
