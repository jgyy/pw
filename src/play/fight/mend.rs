//! Getting well again. Out of a fight its health comes back by itself, a third of it in a minute: badly hurt it gets well away from
//! all who were after it, takes a remedy when it has one, and does what there is to do close by until it is fit for the way again.
//! Going on at once, as soon as nobody was within reach, it ran back through the same pack three times, and died of it.

use std::time::{Duration, Instant};

use super::super::goals::{self, Goal};
use super::super::senses::{Bag, Me};
use super::super::walk::Progress;
use super::super::{camp::palbox, pals, pause, Player, Step, AT_CAMP, HURT};
use crate::base::FASTER;
use crate::bridge::model::Place;
use crate::bridge::{BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.mend");

/// How full the stomach must be for health to come back at all: starving it is food that it needs, wherever that is.
const FED: f64 = 0.03;
/// Whether somebody with this health and this much in the stomach sees to getting well, `mending` already or not.
fn ill(mending: bool, health: f64, food: f64) -> bool {
    food > FED && if mending { health <= MENDS.1 } else { health < MENDS.0 }
}

/// The health under which it sees to getting well, and over which it is.
const MENDS: (f64, f64) = (HURT, 0.8);
/// For how long it puts off everything else for that at the most: in the cold, or with nothing to eat, it gets no better.
const PATIENCE: Duration = Duration::from_secs(360 / FASTER);
/// How far it gets from those who were after it before it does anything else.
const AWAY: f64 = 7000.0;
/// For how long it is kept in mind where they were, and how near to each other two of them count as one.
const MINDS: (Duration, f64) = (Duration::from_secs(5 * 60), 800.0);
/// How often it looks for a remedy in its pack, and how long one is given to work before the next.
const DOSES: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(20 / FASTER));
/// Under what share of its health a Pal is called back out of a fight, how much another has to have to go in instead, and how often that is
/// looked at.
pub(super) const TIRED: (f64, f64, Duration) = (0.3, 0.5, Duration::from_millis(2000 / FASTER));
/// What it gathers meanwhile, when it can carry it, besides what it would turn aside for anyway.
const HANDY: ([&str; 2], [&str; 3], f64) = (["Berries", "Mushroom"], ["Wood", "Stone", "Fiber"], 0.6);

/// Which of some places it is best to run to: one that is `free` to get to, as far as can be from the nearest of the `others`, and
/// rather the first of them than the last.
pub(super) fn clearest(places: &[Place], free: &[bool], others: &[Place]) -> Option<usize> {
    let off = |at: Place| others.iter().map(|other| at.flat(*other)).fold(AWAY, f64::min);
    let worth = |i: usize| off(places[i]) - 150.0 * i as f64;
    (0..places.len()).filter(|i| free.get(*i).copied().unwrap_or(false)).max_by(|a, b| worth(*a).total_cmp(&worth(*b)))
}

/// Whether the Pal that is out is to come back: when it has all but no health left, and another has enough to go in. (Who is beaten is gone
/// for ten minutes, and who was called back in time is soon as good as new.)
fn relieves(shares: &[f64], out: usize) -> bool {
    shares.get(out).is_some_and(|share| *share < TIRED.0) && shares.iter().enumerate().any(|(i, share)| i != out && *share > TIRED.1)
}

impl Player {
    /// Calls its Pal back out of a fight before it is beaten, when another can go in; whether it did. (The next is sent out at once then.)
    pub(in crate::play) fn relieve(&mut self, holder: &str) -> Result<bool, BridgeError> {
        if self.duel.looked.is_some_and(|at| at.elapsed() < TIRED.2) {
            return Ok(false);
        }
        self.duel.looked = Some(Instant::now());
        let (own, Some(out)) = self.squad(holder)? else { return Ok(false) };
        let shares = palbox::shares(&self.bridge, &own)?;
        if !relieves(&shares, out) {
            return Ok(false);
        }
        log_info!(LOG, "calling back the {} of level {} before it is beaten: {:.0}% of its health is left", own[out].kind, own[out].level, shares[out] * 100.0);
        self.bridge.input(&[Input::Hold("E", pals::SEND.0)])?;
        pause(pals::SEND.0 + 50);
        Ok(true)
    }

    /// Keeps in mind where those are who are after it.
    pub(super) fn mind(&mut self) {
        let now = Instant::now();
        self.ran.retain(|(_, seen)| seen.elapsed() < MINDS.0);
        for one in self.near.0.iter().filter(|o| o.fights && !o.owned) {
            match self.ran.iter_mut().find(|(old, _)| old.flat(one.at) < MINDS.1) {
                Some((_, seen)) => *seen = now,
                None => self.ran.push((one.at, now)),
            }
        }
    }

    /// Where those were who were after it not long ago.
    pub(super) fn minded(&self) -> impl Iterator<Item = Place> + '_ {
        self.ran.iter().filter(|(_, seen)| seen.elapsed() < MINDS.0).map(|(at, _)| *at)
    }

    /// Whether it sees to getting well before anything else now.
    pub(in crate::play) fn ails(&self) -> bool {
        self.mending.is_some_and(|since| since.elapsed() < PATIENCE)
    }

    /// Takes note of how it is: whether it has to get well first, or is fit again.
    pub(in crate::play) fn feel_ill(&mut self, me: &Me) {
        match self.mending {
            None if ill(false, me.health, me.food) => {
                log_info!(LOG, "badly hurt (health {:.0}%): getting well before anything else", me.health * 100.0);
                self.mending = Some(Instant::now());
                // (What it was about to do is weighed anew.)
                (self.goal, self.weighed, self.job) = (None, None, None);
            }
            Some(since) if !ill(true, me.health, me.food) => {
                let now = if me.food > FED { "fit again" } else { "starving, which is to be seen to first" };
                log_info!(LOG, "{now} (health {:.0}%) after {:.0} s", me.health * 100.0, since.elapsed().as_secs_f64());
                (self.mending, self.weighed) = (None, None);
            }
            _ => {}
        }
    }

    /// Gets away from where those are who were after it; nothing when it is far enough from there, or at its base.
    pub(in crate::play) fn withdraw(&mut self, me: &Me) -> Result<Option<Step>, BridgeError> {
        let from = self.minded().min_by(|a, b| me.at.flat(*a).total_cmp(&me.at.flat(*b))).filter(|from| me.at.flat(*from) < AWAY);
        let Some(from) = from.filter(|_| self.memory.camp.is_none_or(|camp| me.at.flat(camp) > AT_CAMP)) else { return Ok(None) };
        let to = match self.haven(me, from) {
            Some(to) => to,
            None => self.refuge(me, from)?,
        };
        if self.walker.to(&self.bridge, me, to, super::flight::REACHED)? != Progress::Walking {
            self.refuge = None;
        }
        Ok(Some(Step::Acted))
    }

    /// What it does while it gets well, when it had `goal` in mind: that, when it is done close by, and else gathering what is about.
    pub(in crate::play) fn spare(&self, me: &Me, goal: Goal, bag: &Bag) -> Goal {
        if !self.ails() || goal.leads().is_none_or(|to| me.at.flat(to) < AT_CAMP) {
            return goal;
        }
        let light = HANDY.1.into_iter().filter(|_| me.load < HANDY.2);
        Goal::Gather(goals::besides(bag, &self.lore).into_iter().chain(HANDY.0).chain(light).collect())
    }

    /// Takes a remedy, on the run or not, when it is badly hurt and has one.
    pub(in crate::play) fn take_remedy(&mut self, me: &Me) -> Result<(), BridgeError> {
        if me.health > MENDS.0 || self.dosed.is_some_and(|next| Instant::now() < next) {
            return Ok(());
        }
        let bag = Bag::look(&self.bridge, me)?;
        let found = bag.slots.iter().find(|slot| slot.count > 0 && slot.item.starts_with(goals::REMEDY) && !self.aside.contains_key(&slot.item));
        self.dosed = Some(Instant::now() + if found.is_some() { DOSES.1 } else { DOSES.0 });
        if let Some(slot) = found {
            self.use_up(me, &slot.id, &slot.item, None)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pal_is_called_back_before_it_is_beaten() {
        assert!(relieves(&[0.9, 0.2, 0.0], 1), "another is well");
        assert!(!relieves(&[0.9, 0.5, 0.0], 1), "it can still fight");
        assert!(!relieves(&[0.4, 0.2, 0.0], 1), "nobody else is any better off");
        assert!(!relieves(&[0.2], 1), "none is out");
    }

    #[test]
    fn it_runs_to_where_none_of_the_pack_is() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let places = [at(2500.0, 0.0), at(0.0, 2500.0), at(0.0, -2500.0)];
        let all = [true; 3];
        assert_eq!(clearest(&places, &all, &[at(-1000.0, 0.0)]), Some(0), "straight away from the only one");
        assert_eq!(clearest(&places, &all, &[at(-1000.0, 0.0), at(1500.0, 2000.0)]), Some(2), "not into the arms of another");
        assert_eq!(clearest(&places, &[false, true, false], &[at(0.0, 2500.0)]), Some(1), "by the only way there is");
        assert_eq!(clearest(&places, &[false; 3], &[]), None);
    }

    #[test]
    fn nobody_gets_well_on_an_empty_stomach() {
        assert!(ill(false, 0.2, 0.5) && ill(true, 0.6, 0.5) && !ill(false, 0.9, 0.5));
        assert!(!ill(false, 0.0, 0.0) && !ill(true, 0.2, 0.0), "it goes where there is something to eat");
    }
}
