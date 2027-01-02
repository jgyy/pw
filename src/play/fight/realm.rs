//! The sealed realms: some of the bosses out in the land are not to be seen at their place, for that is only the door to where they are.
//! It goes in by it as a player does, fights the boss or catches it, and comes out again by the way out.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::senses::{Me, Other};
use super::super::talk::tower;
use super::super::walk::Progress;
use super::super::wilds::chiefs::BOSS;
use super::super::{beat, menus, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.realm");

/// What the door of one is, and the way out of it; each with what of its name the game tells when it is offered.
const DOOR: (&str, &str) = ("PalDungeonFixedEntrance", "DungeonFixedEntrance");
/// See [`DOOR`]; and what of the way out is used, which is some steps off from where that is said to be.
const EXIT: (&str, &str, &str) = ("PalDungeonExit", "DungeonExit", "BP_InteractableBox");
/// How near the place of a boss its door is.
const AT: f64 = 1500.0;
/// How the game tells that the boss is in there.
const THERE: &str = "Spawned";
/// How deep below the land the realms are, and how far off in there the way out is at the most.
pub(in crate::play) const DEEP: (f64, f64) = (-15_000.0, 60_000.0);
/// How near a door it goes, how long it looks for it to be offered, how long it waits to be let through, and how far off it is then.
const PASSES: (f64, Duration, Duration, f64) = (220.0, Duration::from_secs(4), Duration::from_secs(20), 10_000.0);
/// How often it tries a door before it leaves that for a while.
const TRIES: u32 = 5;
/// How far to one side of a door it goes when that was not offered to it where it stood.
const ASIDE: f64 = 200.0;
/// How long it looks out for the boss in there before it goes, when there was none to be seen.
const SEEKS: Duration = Duration::from_secs(12);

/// A realm that the character is in.
#[derive(Debug, Clone, PartialEq)]
pub(in crate::play) struct Realm {
    /// the way out
    pub out: Place,
    /// its boss, as long as that is there
    pub boss: Option<Other>,
}

/// The door of a realm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Gate {
    /// where it is
    pub at: Place,
    /// whether the boss is in there
    pub alive: bool,
}

/// Where a door is gone to that did not open so many times: to the door itself, and then to one side of it after the other.
fn side(door: Place, failed: u32) -> Place {
    if failed == 0 {
        return door;
    }
    let (sin, cos) = (f64::from(failed - 1) * 90.0).to_radians().sin_cos();
    Place { x: door.x + cos * ASIDE, y: door.y + sin * ASIDE, z: door.z }
}

impl Player {
    /// The realm the character is in, if it is in one.
    pub(in crate::play) fn realm(&mut self, me: &Me) -> Result<Option<Realm>, BridgeError> {
        if me.at.z > DEEP.0 {
            self.sealed = None;
            return Ok(None);
        }
        let exits = match self.bridge.find(EXIT.0, &["RootComponent.RelativeLocation", EXIT.2], Some([me.at.x, me.at.y, me.at.z, DEEP.1])) {
            Err(BridgeError::Refused(_)) => Vec::new(),
            other => other?,
        };
        let all = exits.iter().filter_map(|exit| Some((Place::read(exit.value(0))?, reference(exit.value(1)))));
        let Some((root, used)) = all.min_by(|a, b| a.0.far(me.at).total_cmp(&b.0.far(me.at))) else { return Ok(None) };
        let used = used.map(|used| self.bridge.call(&used, "K2_GetComponentLocation", Value::Null)).transpose()?;
        let out = used.and_then(|told| Place::read(&told["return"])).map_or(root, |used| Place { z: root.z, ..used });
        let boss = self.near.0.iter().chain(&self.afar).find(|o| !o.owned && o.health > 0.0 && o.kind.to_lowercase().starts_with(&BOSS.to_lowercase())).cloned();
        let (since, seen) = self.sealed.unwrap_or((Instant::now(), false));
        self.sealed = Some((since, seen || boss.is_some()));
        Ok(Some(Realm { out, boss }))
    }

    /// The door of the realm at the place of a boss, when it is in one.
    pub(super) fn gate(&self, place: Place) -> Result<Option<Gate>, BridgeError> {
        let doors = match self.bridge.find(DOOR.0, &["RootComponent.RelativeLocation", "StageModel"], Some([place.x, place.y, place.z, AT])) {
            Err(BridgeError::Refused(_)) => Vec::new(),
            other => other?,
        };
        let Some((at, stage)) = doors.first().and_then(|door| Some((Place::read(door.value(0))?, reference(door.value(1))?))) else { return Ok(None) };
        let Some(model) = reference(&self.bridge.get(&stage, &["InstanceModel"])?[0]) else { return Ok(Some(Gate { at, alive: true })) };
        let state = self.bridge.get(&model, &["BossState"])?;
        Ok(Some(Gate { at, alive: state[0].s() == THERE }))
    }

    /// Goes into the realm of a boss.
    pub(super) fn go_in(&mut self, me: &Me, name: &str, gate: &Gate) -> Result<Step, BridgeError> {
        let door = side(gate.at, self.tries.get(name).copied().unwrap_or(0));
        if self.walker.to(&self.bridge, me, door, PASSES.0)? == Progress::Walking {
            return Ok(Step::Acted);
        }
        if self.go_through(me, gate.at, door, DOOR.1)? {
            log_info!(LOG, "in the realm of the {name}");
            (self.course, self.weighed, self.tries) = (Default::default(), None, Default::default());
        } else {
            self.close()?;
            self.tried(name, TRIES, "its door does not open");
        }
        Ok(Step::Acted)
    }

    /// Goes out of the realm it is in, once there is nobody left to fight.
    pub(in crate::play) fn go_out(&mut self, me: &Me, out: Place) -> Result<Step, BridgeError> {
        // (The boss comes out a moment after somebody has come in.)
        if self.sealed.is_some_and(|(since, seen)| !seen && since.elapsed() < SEEKS) {
            self.weighed = None;
            return Ok(Step::Waited);
        }
        let failed = self.tries.get(EXIT.0).copied().unwrap_or(0);
        let door = side(out, failed % 5);
        if self.walker.to(&self.bridge, me, door, PASSES.0)? == Progress::Walking {
            return Ok(Step::Acted);
        }
        self.tries.insert(EXIT.0.to_string(), failed + 1);
        if self.go_through(me, out, door, EXIT.1)? {
            log_info!(LOG, "out of the realm");
            (self.course, self.weighed, self.tries) = (Default::default(), None, Default::default());
        } else {
            self.close()?;
        }
        Ok(Step::Acted)
    }

    /// Goes through the door `at` a place once it is offered beside it at `stand`, and presses what has to be pressed; whether it is
    /// elsewhere then.
    fn go_through(&mut self, me: &Me, at: Place, stand: Place, what: &str) -> Result<bool, BridgeError> {
        let (since, mut offered) = (Instant::now(), false);
        while !offered && since.elapsed() < PASSES.1 {
            let Some(now) = Me::look(&self.bridge)? else { return Ok(false) };
            if now.down {
                return Ok(false);
            }
            offered = now.offered.is_some_and(|(_, who)| who.contains(what));
            // (Right at it, it looks where the door is; further off, where it has to stand.)
            let off = now.at.flat(stand);
            let mut inputs = vec![Input::Look([now.at.yaw(if off > 60.0 { stand } else { at }), 0.0])];
            if !offered && off > 60.0 {
                inputs.push(Input::Hold("W", 150));
            }
            self.bridge.input(&inputs)?;
            beat(80);
        }
        if !offered {
            log_debug!(LOG, "the door is not offered {:.0} cm off", me.at.flat(at));
            return Ok(false);
        }
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let since = Instant::now();
        while since.elapsed() < PASSES.2 {
            let ui = self.bridge.ui()?;
            if let Some(text) = tower::press(&ui) {
                log_debug!(LOG, "at the door: {text}");
                menus::press(&self.bridge, &ui, text)?;
                beat(600);
                continue;
            }
            if Me::look(&self.bridge)?.is_some_and(|now| now.at.far(me.at) > PASSES.3) {
                return Ok(true);
            }
            beat(200);
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_that_is_not_offered_is_gone_to_from_all_sides() {
        let door = Place { x: 100.0, y: 200.0, z: 300.0 };
        assert_eq!(side(door, 0), door);
        let all: Vec<Place> = (1..5).map(|failed| side(door, failed)).collect();
        assert!(all.iter().all(|at| (at.flat(door) - ASIDE).abs() < 1.0));
        assert!(all[0].flat(all[2]) > ASIDE * 1.9, "the other side");
    }
}
