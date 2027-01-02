//! Keeping to what it has set out for. What matters most is weighed anew every few seconds, and by what is known here and what is known
//! there it may come out the one way at one end of a walk and the other way at the other: then the character would run to and fro
//! between two places for ever. Who has turned round for something once, and come back, does not do so again. And one hunt is over before
//! the next begins.

use std::time::{Duration, Instant};

use super::{wilds, Goal, GROUNDS, PALBOX};
use crate::bridge::model::Place;

/// How long it is kept in mind what it left for what.
const MINDS: Duration = Duration::from_secs(6 * 60);
/// For how long a hunt is gone through with, whatever else there is to hunt.
const HUNTS: Duration = Duration::from_secs(3 * 60);
/// From how near on it is as good as there: what it does then is none of this.
const THERE: f64 = 5000.0;

/// What is put aside when a goal does not go well.
pub fn key(goal: &Goal) -> Option<String> {
    Some(match goal {
        Goal::Go(mission, _) => mission.to_string(),
        Goal::Boss(name, _) | Goal::Visit(name, _) | Goal::Collect(name, _) => name.clone(),
        Goal::Seek(_, place) => wilds::name(*place),
        Goal::Build(what) | Goal::Make(what, ..) | Goal::Research(_, what) => what.to_string(),
        Goal::Home(_) => "Home".into(),
        Goal::Fetch(_) => "Fetch".into(),
        Goal::Store(..) => "Store".into(),
        Goal::Station(..) => "Station".into(),
        Goal::Upgrade(_) => "Upgrade".into(),
        Goal::Repair(_) => "Repair".into(),
        Goal::Work(at) | Goal::Regain(at) | Goal::Expedite(at) | Goal::Hatch(at) => at.id.clone(),
        _ => return None,
    })
}

/// What goes by one name on the way: all that is done at the base is one walk there.
fn name(goal: &Goal, camp: Option<Place>) -> String {
    let home = |to: Place| camp.is_some_and(|camp| camp.flat(to) < GROUNDS);
    match leads(goal, camp) {
        Some(to) if home(to) => PALBOX.to_string(),
        _ => goal.to_string(),
    }
}

/// Where a goal leads; a building goes up at the camp.
fn leads(goal: &Goal, camp: Option<Place>) -> Option<Place> {
    match goal {
        Goal::Build(what) if !super::ANYWHERE.contains(what) => camp,
        // (Whoever raids the base is fought off at once.)
        Goal::Defend(_) => None,
        goal => goal.leads(),
    }
}

/// What it has set out for, and what it turned round for.
#[derive(Debug, Default)]
pub struct Course {
    /// what it is on its way to
    bound: Option<Goal>,
    /// what it left for what, by their names, and when
    turns: Vec<(String, String, Instant)>,
    /// the Pal it is after, or where it goes to look for one, and since when it is after that kind
    hunt: Option<(Goal, Instant)>,
}

/// The kind of Pal that a goal is after.
fn prey(goal: &Goal) -> Option<&str> {
    match goal {
        Goal::Seek(kind, _) => Some(kind),
        Goal::Catch(pal) => Some(&pal.kind),
        _ => None,
    }
}

impl Course {
    /// The hunt it is at, when another kind is to be looked for instead: with several asked for that live about the same place now the
    /// one and now the other came out first, and it turned round every few steps. (One that is within reach is caught on the way.)
    fn hold(&mut self, goal: Goal, far: bool, good: impl Fn(&Goal) -> bool) -> Goal {
        match (&self.hunt, prey(&goal)) {
            (Some((old, since)), Some(kind)) => {
                if matches!(goal, Goal::Seek(..)) && since.elapsed() < HUNTS && good(old) && (prey(old) != Some(kind) || matches!(old, Goal::Catch(_))) {
                    return old.clone();
                }
                let since = if prey(old) == Some(kind) { *since } else { Instant::now() };
                self.hunt = Some((goal.clone(), since));
            }
            (None, Some(_)) => self.hunt = Some((goal.clone(), Instant::now())),
            // (A bite to eat in between, or something that is picked up, does not end it; a journey to somewhere else does.)
            (_, None) if far => self.hunt = None,
            _ => {}
        }
        goal
    }

    /// What it does: the goal that was chosen, or what it has set out for, when it turned round from that for this one before. `good`
    /// tells whether something can still be done, and a goal that `presses` is not put off.
    pub fn keep(&mut self, goal: Goal, at: Place, camp: Option<Place>, good: impl Fn(&Goal) -> bool, presses: bool) -> Goal {
        let far = |goal: &Goal| leads(goal, camp).is_some_and(|to| at.flat(to) > THERE);
        self.turns.retain(|(.., when)| when.elapsed() < MINDS);
        let leads_off = far(&goal);
        let goal = self.hold(goal, leads_off, &good);
        // (What is done where it stands is done, and the way gone on with after that.)
        if !far(&goal) {
            return goal;
        }
        if let Some(bound) = &self.bound {
            let (from, to) = (name(bound, camp), name(&goal, camp));
            if from != to {
                if !presses && far(bound) && good(bound) && self.turns.iter().any(|(old, new, _)| *old == from && *new == to) {
                    self.hunt = None;
                    return bound.clone();
                }
                self.turns.push((from, to, Instant::now()));
            }
        }
        self.bound = Some(goal.clone());
        goal
    }

    /// Forgets what it turned round for: it got something done, and what it does next is another matter.
    pub fn clear(&mut self) {
        self.turns.clear();
        self.hunt = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A place so far east.
    fn east(x: f64) -> Place {
        Place { x, y: 0.0, z: 0.0 }
    }

    #[test]
    fn it_does_not_run_to_and_fro_between_two_places() {
        let (boss, fox) = (Goal::Boss("BOSS_A".into(), east(60_000.0)), Goal::Seek("CuteFox".into(), east(-60_000.0)));
        let mut course = Course::default();
        let mut keep = |goal: &Goal, good: bool| course.keep(goal.clone(), Place::default(), None, |_| good, false);
        assert_eq!(keep(&boss, true), boss);
        assert_eq!(keep(&fox, true), fox, "once it may turn round");
        assert_eq!(keep(&boss, true), boss, "and go back");
        assert_eq!(keep(&fox, true), boss, "but not for the same again");
        let other = Goal::Seek("Boar".into(), east(-60_000.0));
        assert_eq!(keep(&other, true), other, "for something else it may");
        assert_eq!(keep(&boss, true), boss);
        assert_eq!(keep(&fox, false), fox, "with the one put aside there is nothing to keep to");
    }

    #[test]
    fn one_hunt_is_over_before_the_next_begins() {
        let look = |kind: &str, x: f64| Goal::Seek(kind.into(), east(x));
        let shot = |id: &str, kind: &str| Goal::Catch(crate::play::senses::Other { id: id.into(), kind: kind.into(), at: east(2000.0), ..Default::default() });
        let mut course = Course::default();
        let mut keep = |goal: &Goal, good: bool| course.keep(goal.clone(), Place::default(), None, |_| good, false);
        let (fox, goat) = (look("CuteFox", 3000.0), look("BerryGoat", -3000.0));
        assert_eq!(keep(&fox, true), fox);
        assert_eq!(keep(&goat, true), fox, "near as both are it does not turn round");
        assert_eq!(keep(&look("CuteFox", 4000.0), true), look("CuteFox", 4000.0), "another of the same kind will do");
        assert_eq!(keep(&Goal::Grow, true), Goal::Grow, "what is done on the spot does not end it");
        assert_eq!(keep(&goat, true), look("CuteFox", 4000.0));
        let boar = shot("1", "Boar");
        assert_eq!(keep(&boar, true), boar, "one within reach is caught on the way");
        assert_eq!(keep(&fox, true), boar, "and not let go of half caught");
        assert_eq!(keep(&goat, false), goat, "with that one gone it goes on");
        assert_eq!(keep(&Goal::Go("Main_A", east(90_000.0)), true), Goal::Go("Main_A", east(90_000.0)));
        assert_eq!(keep(&fox, true), fox, "after a journey it is another matter");
    }

    #[test]
    fn what_is_at_hand_or_presses_is_done_all_the_same() {
        let (camp, go) = (Some(east(-60_000.0)), Goal::Go("Main_A", east(60_000.0)));
        let (build, home, near) = (Goal::Build("FlourMill"), Goal::Home(east(-60_000.0)), Goal::Go("Sub_B", east(900.0)));
        let mut course = Course::default();
        let mut keep = |goal: &Goal, presses: bool| course.keep(goal.clone(), Place::default(), camp, |_| true, presses);
        for goal in [&go, &build, &go] {
            assert_eq!(keep(goal, false), *goal);
        }
        assert_eq!(keep(&home, false), go, "all that is at the base is one way there");
        assert_eq!(keep(&near, false), near);
        assert_eq!(keep(&build, true), build);
        course.clear();
        assert_eq!(course.keep(go.clone(), Place::default(), camp, |_| true, false), go);
        assert_eq!(course.keep(home.clone(), Place::default(), camp, |_| true, false), home, "with something done it is free again");
    }
}
