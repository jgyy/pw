//! Travelling by the game's own means: from a statue it has unlocked the character goes to any other, or to its camp, in a
//! few seconds, by the map that opens there; and from its camp to any statue, by the map it can open anywhere. What a walk costs is reckoned with that in mind, and a long one begins with the
//! shorter walk to the nearest statue when that pays.
//!
//! Nothing is moved by the bot itself: it stands at the statue or in the camp, presses the key, chooses the place on the map and agrees, as
//! a player does, and the game takes the character there.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::senses::Me;
use super::walk::Progress;
use super::{menus, pause, soon, until, Goal, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Widget};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.roads");

/// The class of the statues, and a part of its name that only they have.
const STATUES: (&str, &str) = ("PalLevelObjectUnlockableFastTravelPoint", "FastTravelPoint");
/// The map, and on it the statues and the camps.
const MAP: (&str, &str, &str) = ("WBP_Map_Base_C", "WBP_Map_IconFTTower_C", "WBP_Map_IconCamp_C");
/// What a trip costs, as centimetres of way: the map, the question and the loading take as long as that walk.
const TRIP: f64 = 6000.0;
/// What share of the walk a trip has to save at the least, and how long a walk is before one is thought of. (The walk is reckoned as
/// the crow flies, and is longer than that on foot: a trip saves more than it seems to.)
const PAYS: (f64, f64) = (0.12, 15_000.0);
/// How far from the middle of its camp the map still takes it anywhere (57 m off it does not).
const CAMPS: f64 = 2500.0;
/// The keys that open the map: at a statue, and in the camp; and how long it is given to open before the key is pressed again.
const KEYS: (&str, &str, Duration) = ("F", "M", Duration::from_millis(900));
/// How near a statue it gives up walking and turns about it until the game offers it.
const AT_IT: f64 = 130.0;
/// How often the statues are looked at.
const LOOKS: Duration = Duration::from_secs(20);
/// How long the map, the question on it, and the trip itself may take.
const TAKES: (Duration, Duration) = (Duration::from_secs(4), Duration::from_secs(45));
/// How far it was taken when it has travelled.
const TAKEN: f64 = 3000.0;
/// What is left aside when travelling does not work.
const TRAVEL: &str = "Travel";
/// How much further off than the best one the statue may be that it is on its way to, for it to go on to that.
const KEEPS: f64 = 1500.0;

/// A place that can be travelled to.
#[derive(Debug, Clone, PartialEq)]
pub struct Stop {
    /// the statue's name in the game; none for the camp
    pub id: Option<String>,
    /// where it is
    pub at: Place,
}

impl Stop {
    /// How far it is on foot from `at` to where one travels from here: the whole camp will do, and of a statue only its foot.
    fn off(&self, at: Place) -> f64 {
        (at.flat(self.at) - if self.id.is_none() { CAMPS } else { 0.0 }).max(0.0)
    }
}

/// A trip: from which statue, and to where.
#[derive(Debug, Clone, PartialEq)]
pub struct Trip {
    /// the statue it starts at, or the camp
    pub from: Stop,
    /// where it leads
    pub to: Stop,
}

/// Where it can travel from and to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Roads {
    /// the statues it has unlocked, and the camp
    pub stops: Vec<Stop>,
}

impl Roads {
    /// The statues that are unlocked, and the camp.
    fn look(bridge: &Bridge, home: Option<Place>) -> Result<Roads, BridgeError> {
        let all = bridge.find(STATUES.0, &["RootComponent.RelativeLocation", "bUnlocked", "FastTravelPointID"], None)?;
        let statues = all.iter().filter(|t| t.value(1).flag()).filter_map(|t| Some(Stop { id: Some(t.value(2).s().to_string()), at: Place::read(t.value(0))? }));
        Ok(Roads { stops: statues.chain(home.map(|at| Stop { id: None, at })).collect() })
    }

    /// The best trip on the way from `at` to a place, and how far it is to go on foot then, the trip's own time counted in.
    fn best(&self, at: Place, to: Place) -> Option<(f64, Trip)> {
        let from = self.stops.iter().min_by(|a, b| a.off(at).total_cmp(&b.off(at)))?;
        let end = self.stops.iter().filter(|stop| stop.id != from.id).min_by(|a, b| a.at.flat(to).total_cmp(&b.at.flat(to)))?;
        Some((from.off(at) + TRIP + end.at.flat(to), Trip { from: from.clone(), to: end.clone() }))
    }

    /// How far it is from one place to another, in centimetres of way: on foot, or by a trip where that is shorter.
    pub fn far(&self, at: Place, to: Place) -> f64 {
        let walk = at.flat(to);
        self.trip(at, to).map_or(walk, |(way, _)| way)
    }

    /// The trip that saves a good part of the walk from one place to another, when there is one.
    pub fn trip(&self, at: Place, to: Place) -> Option<(f64, Trip)> {
        let walk = at.flat(to);
        self.best(at, to).filter(|(way, _)| walk > PAYS.1 && *way < walk * (1.0 - PAYS.0))
    }
}

/// The icons on the map that is open: each with its class and its reference.
fn icon<'a>(ui: &'a [Widget], class: &str) -> Vec<&'a Widget> {
    ui.iter().filter(|w| w.class == class).collect()
}

impl Player {
    /// Looks every now and then which statues are unlocked.
    pub(super) fn look_to_roads(&mut self) -> Result<(), BridgeError> {
        if self.roads.1.is_none_or(|at| at.elapsed() > LOOKS) {
            self.roads = (Roads::look(&self.bridge, self.memory.camp)?, Some(Instant::now()));
        }
        Ok(())
    }

    /// The trip on its way to a place: the one it has set out for, as long as that is about as good as any.
    fn trip(&self, me: &Me, to: Place) -> Option<Trip> {
        if self.aside.contains_key(TRAVEL) || me.swimming && self.trip.is_none() {
            return None;
        }
        let (way, trip) = self.roads.0.trip(me.at, to)?;
        let keeps = self.trip.as_ref().filter(|old| old.to == trip.to && old.from.off(me.at) < trip.from.off(me.at) + KEEPS && self.roads.0.stops.contains(&old.from));
        log_trip(self.trip.as_ref(), keeps.unwrap_or(&trip), me.at.flat(to), way);
        Some(keeps.cloned().unwrap_or(trip))
    }

    /// Where it walks to first on its way to a place: the statue it travels from, or the place itself.
    pub(super) fn by_way_of(&self, me: &Me, to: Place) -> Place {
        self.trip(me, to).map_or(to, |trip| trip.from.at)
    }

    /// Goes on to where a goal leads by a trip, when there is one that pays: walks to the statue and travels from there. None when
    /// it is to go on foot.
    pub(super) fn travels(&mut self, me: &Me, goal: &Goal) -> Result<Option<Step>, BridgeError> {
        let to = match goal {
            Goal::Build(what) if !super::camp::ANYWHERE.contains(what) => self.memory.camp,
            goal => goal.leads(),
        };
        self.trip = to.and_then(|to| self.trip(me, to));
        let Some(trip) = self.trip.clone() else { return Ok(None) };
        let offered = me.offered.as_ref().is_some_and(|(_, class)| class.contains(STATUES.1)) && me.at.flat(trip.from.at) < TAKEN / 3.0;
        let camp = trip.from.id.is_none();
        if !(if camp { trip.from.off(me.at) <= 0.0 } else { offered }) {
            match self.walker.to(&self.bridge, me, trip.from.at, if camp { CAMPS * 0.9 } else { AT_IT })? {
                // (It is in the camp, and travels at the next step.)
                Progress::There if camp => {}
                Progress::Walking => {}
                Progress::There => {
                    // (It is offered from some sides of it only, with the eyes on it.)
                    let side = ["W", "A", "D"][self.tries.get(TRAVEL).copied().unwrap_or(0) as usize % 3];
                    self.bridge.input(&[Input::Look([me.at.yaw(trip.from.at), -5.0]), Input::Hold(side, 200)])?;
                    soon(300, || Ok(Me::look(&self.bridge)?.and_then(|now| now.offered).is_some_and(|(_, class)| class.contains(STATUES.1))))?;
                    self.tried(TRAVEL, 12, "the statue is not offered");
                }
                Progress::Stuck => {
                    self.put_aside(TRAVEL, "no way leads to the statue");
                }
            }
            return Ok(Some(Step::Acted));
        }
        self.walker.stop(&self.bridge)?;
        if self.ride(me, &trip)? {
            self.tries.remove(TRAVEL);
            self.trip = None;
        } else {
            self.close()?;
            self.tried(TRAVEL, 3, "the game does not take it there");
        }
        Ok(Some(Step::Acted))
    }

    /// At a statue, or in the camp: opens the map there, chooses the place, agrees, and waits until it is there. Whether it is.
    fn ride(&self, me: &Me, trip: &Trip) -> Result<bool, BridgeError> {
        let key = if trip.from.id.is_none() { KEYS.1 } else { KEYS.0 };
        let mut pressed: Option<Instant> = None;
        let map = until(TAKES.0, || {
            let map = self.bridge.shown(MAP.0)?;
            // (The key is lost now and then.)
            if map.is_none() && pressed.is_none_or(|at| at.elapsed() > KEYS.2) {
                self.bridge.input(&[Input::Tap(key)])?;
                pressed = Some(Instant::now());
            }
            Ok(map)
        })?;
        let Some(map) = map else {
            log_debug!(LOG, "the map does not open there");
            return Ok(false);
        };
        // (The game says itself whether it takes the character anywhere from here. What is on the map is there a moment after it.)
        if !soon(1000, || Ok(self.bridge.get(&map, &["Can Fast Travel"])?[0].flag()))? {
            log_debug!(LOG, "nothing is travelled to from here");
            return Ok(false);
        }
        let Some(button) = until(Duration::from_millis(1500), || self.on_map(&trip.to))? else {
            log_debug!(LOG, "{:?} is not on the map", trip.to.id);
            return Ok(false);
        };
        self.bridge.call(&button, "HandleButtonClicked", Value::Null)?;
        let (since, mut agreed) = (Instant::now(), false);
        while since.elapsed() < if agreed { TAKES.1 } else { TAKES.0 } {
            pause(40);
            let ui = self.bridge.ui()?;
            if !agreed {
                agreed = menus::press(&self.bridge, &ui, "Yes")?;
                continue;
            }
            let there = Me::look(&self.bridge)?.is_some_and(|now| now.at.far(me.at) > TAKEN);
            if there && !menus::loading(&ui) {
                let name = trip.to.id.as_deref().unwrap_or("the camp");
                log_info!(LOG, "travelled to {name}, {:.0} m, in {:.0} s", me.at.flat(trip.to.at) / 100.0, since.elapsed().as_secs_f64());
                return Ok(true);
            }
            if crate::base::stopped() {
                return Ok(false);
            }
        }
        log_debug!(LOG, "{}", if agreed { "the character was not taken there" } else { "the map does not ask whether to travel" });
        Ok(false)
    }

    /// The button of a place on the map that is open.
    fn on_map(&self, stop: &Stop) -> Result<Option<String>, BridgeError> {
        let ui = self.bridge.ui()?;
        let icons = icon(&ui, if stop.id.is_some() { MAP.1 } else { MAP.2 });
        let paths: &[&str] = if stop.id.is_some() { &["IsEnabled", "WBP_PalCommonButton", "Fast Travel Point ID"] } else { &["IsEnabled", "WBP_PalCommonButton"] };
        let told = self.bridge.ask(&icons.iter().map(|w| Ask::get(&w.id, paths)).collect::<Vec<_>>())?;
        let here = |v: &&Value| v[0].flag() && stop.id.as_ref().is_none_or(|id| v[2].s() == id);
        Ok(told.iter().find(here).and_then(|v| reference(&v[1])))
    }
}

/// Tells of a trip that is new.
fn log_trip(old: Option<&Trip>, trip: &Trip, walk: f64, way: f64) {
    if old.is_none_or(|old| old.to != trip.to) {
        let name = |stop: &Stop| stop.id.clone().unwrap_or("the camp".into());
        log_debug!(LOG, "from {} to {}: {:.0} m instead of {:.0}", name(&trip.from), name(&trip.to), way / 100.0, walk / 100.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A statue so far east, or the camp.
    fn stop(id: &str, x: f64) -> Stop {
        Stop { id: (!id.is_empty()).then(|| id.to_string()), at: Place { x, y: 0.0, z: 0.0 } }
    }

    #[test]
    fn it_travels_only_where_that_saves_a_good_part_of_the_walk() {
        let roads = Roads { stops: vec![stop("a", 1000.0), stop("b", 80_000.0), stop("", 50_000.0)] };
        let to = |x: f64| Place { x, y: 0.0, z: 0.0 };
        let trip = |x: f64| roads.trip(Place::default(), to(x)).map(|(way, trip)| (way, trip.to.id));
        assert_eq!(trip(82_000.0), Some((9000.0, Some("b".into()))));
        assert_eq!(trip(49_000.0), Some((8000.0, None)), "to the camp");
        assert_eq!(trip(12_000.0), None, "that is soon walked");
        assert_eq!(trip(30_000.0), None, "nothing is near where it leads");
        assert_eq!((roads.far(Place::default(), to(82_000.0)), roads.far(Place::default(), to(12_000.0))), (9000.0, 12_000.0));
    }

    #[test]
    fn a_trip_starts_at_a_statue_or_anywhere_in_the_camp() {
        let roads = Roads { stops: vec![stop("a", 60_000.0), stop("", 0.0)] };
        let from = |x: f64| roads.trip(Place { x, y: 0.0, z: 0.0 }, Place { x: 60_000.0, y: 0.0, z: 0.0 }).map(|(way, trip)| (way, trip.from.id, trip.to.id));
        assert_eq!(from(2000.0), Some((TRIP, None, Some("a".into()))), "with no step at all");
        assert_eq!(from(-4000.0), Some((TRIP + 1500.0, None, Some("a".into()))), "only to where the camp begins");
        assert_eq!(Roads::default().trip(Place::default(), Place { x: 60_000.0, y: 0.0, z: 0.0 }), None);
        let one = Roads { stops: vec![stop("a", 0.0)] };
        assert_eq!(one.trip(Place::default(), Place { x: 60_000.0, y: 0.0, z: 0.0 }), None, "there is nowhere else to travel to");
    }
}
