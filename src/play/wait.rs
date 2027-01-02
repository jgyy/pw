//! Waiting: for a moment, or for something to happen, and then no longer than that takes. And what it does when it finds that it has
//! stood about for too long with somewhere to go: whatever keeps it there, something else is done then.

use std::time::{Duration, Instant};

use super::goals::course::key;
use super::goals::Goal;
use super::senses::Me;
use super::Player;
use crate::base::FASTER;
use crate::bridge::model::Place;
use crate::bridge::{BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.wait");

/// How long it is between two looks at what is waited for, in milliseconds. (An answer takes until the game's next frame as it is.)
const LOOKS: u64 = 15;
/// How far it has to get for it not to be standing still, how long it may stand when it has somewhere to go, and after how long without a
/// look at it that is counted anew: it was busy with something else then.
const STANDS: (f64, Duration, Duration) = (150.0, Duration::from_secs(20), Duration::from_secs(10));
/// The same for running about on one spot, as at the foot of a cliff that it gets up and slides down again.
const MILLS: (f64, Duration, Duration) = (2000.0, Duration::from_secs(30), STANDS.2);
/// From how near a building what is done there is being done, and standing is no standing about.
const BESIDE: f64 = 800.0;
/// The ways it goes a few steps to get off a spot, one after the other, and for how long, in milliseconds.
const STEPS: ([&str; 4], u64) = (["S", "A", "D", "W"], 600);

/// A place, since when it has been there, and when that was last looked at.
type Since = Option<(Place, Instant, Instant)>;

/// Since when it has been where it is.
#[derive(Debug, Default)]
pub struct Still {
    /// where it stands
    at: Since,
    /// about where it runs
    about: Since,
    /// what it was after when it last ran about on one spot
    over: Option<String>,
    /// how often it got itself off a spot
    times: usize,
}

impl Still {
    /// Takes in where it is `now`; whether it has stood there for too long.
    fn stands(&mut self, at: Place, now: Instant) -> bool {
        stays(&mut self.at, at, now, STANDS)
    }

    /// The same; whether it has run about there for too long.
    fn mills(&mut self, at: Place, now: Instant) -> bool {
        stays(&mut self.about, at, now, MILLS)
    }

    /// Begins to count anew.
    fn moves(&mut self) {
        (self.at, self.about) = (None, None);
    }
}

/// Takes in where it is `now`; whether it has got no further than so `far` from there for too `long`. (After a `gap` it is counted anew.)
fn stays(been: &mut Since, at: Place, now: Instant, (far, long, gap): (f64, Duration, Duration)) -> bool {
    let same = been.filter(|(old, _, last)| old.far(at) < far && now - *last < gap);
    let (old, since) = same.map_or((at, now), |(old, since, _)| (old, since));
    *been = Some((old, since, now));
    now - since > long
}

/// Waits a moment, less when the bot is told to stop.
pub fn pause(milliseconds: u64) {
    crate::base::sleep(Duration::from_millis(milliseconds)).ok();
}

/// Waits a moment by the game's own clock: for what goes on in its world, not in its menus.
pub fn beat(milliseconds: u64) {
    pause(milliseconds / FASTER);
}

/// Asks until there is an answer, for at most `most`.
pub fn until<T>(most: Duration, mut answer: impl FnMut() -> Result<Option<T>, BridgeError>) -> Result<Option<T>, BridgeError> {
    let since = Instant::now();
    loop {
        if let Some(found) = answer()? {
            return Ok(Some(found));
        }
        if since.elapsed() >= most || crate::base::stopped() {
            return Ok(None);
        }
        pause(LOOKS);
    }
}

/// Waits until something is so, for at most so many milliseconds; whether it is.
pub fn soon(most: u64, mut is: impl FnMut() -> Result<bool, BridgeError>) -> Result<bool, BridgeError> {
    Ok(until(Duration::from_millis(most), || Ok(is()?.then_some(())))?.is_some())
}

/// Whether somebody who is `at` this place with this to do is on their way somewhere, and has no business standing about: what is done at
/// a building is done only once they are beside that.
fn walks(goal: &Goal, at: Place) -> bool {
    match goal {
        Goal::Go(..) | Goal::Seek(..) | Goal::Visit(..) | Goal::Collect(..) | Goal::Boss(..) | Goal::Home(_) | Goal::Fetch(_) | Goal::Leave(_) => true,
        // (With nothing in hand of what it is to gather, it has found nothing to go to.)
        Goal::Gather(_) => true,
        goal => goal.at().is_some_and(|building| building.at.flat(at) > BESIDE),
    }
}

impl Player {
    /// Looks whether it stands about though it has somewhere to go; then it leaves that aside, takes a few steps, and has everything
    /// weighed anew. Whether it did.
    pub(super) fn stir(&mut self, me: &Me) -> Result<bool, BridgeError> {
        let busy = self.job.is_some() || self.thrown.is_some() || self.near.0.iter().any(|one| one.fights);
        let Some(goal) = self.goal.clone().filter(|goal| walks(goal, me.at) && !busy) else {
            self.still.moves();
            return Ok(false);
        };
        let (stands, mills) = (self.still.stands(me.at, Instant::now()), self.still.mills(me.at, Instant::now()));
        if mills && !stands {
            return self.mill(me, &goal);
        }
        if !stands {
            return Ok(false);
        }
        log_info!(LOG, "it has stood still for {} s at {:.0} {:.0} {:.0} with this to do: {goal}", STANDS.1.as_secs(), me.at.x, me.at.y, me.at.z);
        self.close()?;
        let way = STEPS.0[self.still.times % STEPS.0.len()];
        self.bridge.input(&[Input::Stop, Input::Hold(way, STEPS.1), Input::Tap("Space")])?;
        beat(STEPS.1);
        self.still.moves();
        self.still.times += 1;
        (self.walker, self.goal, self.weighed) = (self.walker.reset(), None, None);
        if let Some(key) = key(&goal) {
            self.put_aside(&key, "it stood still over it");
        }
        self.course.clear();
        Ok(true)
    }

    /// Has done nothing for too long but run about on one spot: from now on its ways lead about that, and what it was after is left aside.
    /// (Where somebody waits for it, or it has to get home, it tries once more by another way first.)
    fn mill(&mut self, me: &Me, goal: &Goal) -> Result<bool, BridgeError> {
        log_info!(LOG, "it has run about on one spot for {} s at {:.0} {:.0} {:.0} with this to do: {goal}", MILLS.1.as_secs(), me.at.x, me.at.y, me.at.z);
        self.still.moves();
        self.walker.hole(me.at);
        let (key, before) = (key(goal), self.still.over.take());
        let waits = matches!(goal, Goal::Go(..) | Goal::Boss(..) | Goal::Home(_) | Goal::Store(..) | Goal::Fetch(_));
        match key {
            Some(key) if !waits || before.as_ref() == Some(&key) => self.put_aside(&key, "it got no further on the way there"),
            key => self.still.over = key,
        }
        (self.goal, self.weighed) = (None, None);
        self.course.clear();
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::play::Building;

    #[test]
    fn it_is_noticed_that_it_stands_still() {
        let (at, start) = (|x: f64| Place { x, y: 0.0, z: 0.0 }, Instant::now());
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        let mut still = Still::default();
        assert!((0..=20).all(|s| !still.stands(at(s as f64), after(s))), "not at once");
        assert!(still.stands(at(21.0), after(21)), "a few centimetres are no way");
        assert!(!still.stands(at(400.0), after(22)), "it went on");
        assert!(!still.stands(at(400.0), after(60)), "it was busy with something else meanwhile");
    }

    #[test]
    fn it_is_noticed_that_it_runs_about_on_one_spot() {
        let (at, start) = (|x: f64| Place { x, y: 0.0, z: 0.0 }, Instant::now());
        let after = |seconds: u64| start + Duration::from_secs(seconds);
        let mut still = Still::default();
        assert!((0..=30).all(|s| !still.mills(at(if s % 2 == 0 { 0.0 } else { 900.0 }), after(s))), "not at once");
        assert!(still.mills(at(900.0), after(31)) && !still.stands(at(900.0), after(31)), "up and down, and no further");
        let mut still = Still::default();
        assert!((0..=60).all(|s| !still.mills(at(s as f64 * 300.0), after(s))), "it gets on");
    }

    #[test]
    fn who_has_something_to_do_elsewhere_has_no_business_standing_about() {
        let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
        let chest = Building { at: at(5000.0), ..Building::default() };
        assert!(walks(&Goal::Store(chest.clone(), Vec::new()), at(0.0)), "far from the chest");
        assert!(!walks(&Goal::Store(chest.clone(), Vec::new()), at(4700.0)) && !walks(&Goal::Work(chest), at(5100.0)), "at work beside it");
        assert!(walks(&Goal::Boss(String::new(), at(1.0)), at(0.0)) && !walks(&Goal::Grow, at(0.0)));
    }

    #[test]
    fn it_goes_on_as_soon_as_it_has_happened() {
        let (since, mut looks) = (Instant::now(), 0);
        let happened = soon(5000, || {
            looks += 1;
            Ok(looks == 3)
        });
        assert!(happened.unwrap() && looks == 3 && since.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn it_gives_up_on_what_does_not_happen() {
        let since = Instant::now();
        assert!(!soon(60, || Ok(false)).unwrap());
        assert!(since.elapsed() >= Duration::from_millis(60));
        assert!(soon(60, || Err(BridgeError::Refused("gone".into()))).is_err(), "and at once when the game does not know it");
    }
}
