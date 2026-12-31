//! Catching Pals: getting near one, aiming at it from the camera as the game does, and throwing a sphere.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::senses::{self, Me, Other};
use super::walk::Progress;
use super::{pause, Player, Step, EYES, TOOLS};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.pals");

/// How near a Pal the character throws from.
const THROW: f64 = 650.0;
/// How many levels above its own a Pal may be to be caught.
const ABOVE: i64 = 1;
/// How far Pals are gone after.
const REACH: f64 = 4000.0;
/// The share of its health under which a Pal is weak enough for a sphere.
const WEAK: f64 = 0.35;
/// The level up to which a Pal is caught as it is: a blow would kill it.
const FRAIL: i64 = 2;
/// The health the character needs to begin with a Pal (it breaks off when hurt, as it does with anybody).
pub(super) const FIT: f64 = 0.75;
/// How near it strikes from.
const ARM: f64 = 190.0;
/// How many steps (blows, and steps after it) it takes at the most to weaken one.
const BLOWS: u32 = 220;
/// What it strikes with, by a part of its class's name.
const BAT: &str = "Bat";
/// How long the key is held to aim before the sphere is let go.
const AIM: Duration = Duration::from_millis(900);
/// How long a sphere may take to close on a Pal, or to let it out again.
const HOLDS: Duration = Duration::from_secs(12);
/// How long a sphere may take to strike.
const STRIKES: Duration = Duration::from_millis(1800);
/// The Pals about that could be caught, the nearest first.
pub fn catchable(near: &[Other], me: &Me) -> Vec<Other> {
    near.iter().filter(|o| !o.person && !o.owned && o.level <= me.level + ABOVE && me.at.far(o.at) < REACH && (me.at.z - o.at.z).abs() < 800.0).cloned().collect()
}

/// Where to look from `eye` (yaw and pitch) for the crosshair to be on the middle of what stands at `at`. (The game
/// throws at what the crosshair is on, and a sphere falls but a hand's breadth on its way: aimed any higher it flies
/// over the small ones.)
fn aim(eye: Place, at: Place) -> [f64; 2] {
    [eye.yaw(at), eye.pitch(at, 0.0)]
}

impl Player {
    /// Goes after a Pal, strikes it until it is weak (a sphere bounces off a strong one more often than not), and throws
    /// a sphere at it.
    pub(super) fn catch(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        let most = self.bridge.call(&pal.parameter, "GetMaxHP", Value::Null)?["return"].float();
        let fight = format!("{} fight", pal.id);
        if pal.level > FRAIL && pal.health > most * WEAK && !self.aside.contains_key(&fight) {
            self.tried(&fight, BLOWS, "it does not get weak");
            return self.strike(me, pal);
        }
        if me.at.far(pal.at) > THROW {
            // (Each step takes about a tenth of a second.)
            let steps = self.tries.entry(format!("{} afar", pal.id)).or_insert(0);
            *steps += 1;
            if *steps > 350 || self.walker.to(&self.bridge, me, pal.at, THROW * 0.8)? == Progress::Stuck {
                self.tries.remove(&format!("{} afar", pal.id));
                self.put_aside(&pal.id, "it cannot be got to");
            }
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        let before = self.spheres(me)?;
        let caught = self.caught()?;
        self.take_sphere(me)?;
        let since = Instant::now();
        self.bridge.input(&[Input::Hold("Q", AIM.as_millis() as u64)])?;
        while since.elapsed() < AIM {
            if let (Some(eye), Some(at)) = (self.eye()?, self.place_of(&pal.id)?) {
                self.bridge.input(&[Input::Look(aim(eye, at))])?;
            }
            pause(40);
        }
        // (While the sphere shakes the Pal is told to be on its way into it; then it is counted, or free again.)
        let (since, mut held) = (Instant::now(), false);
        while since.elapsed() < if held { HOLDS } else { STRIKES } {
            pause(150);
            if self.caught()? > caught {
                *self.memory.caught.entry(pal.kind.clone()).or_insert(0) += 1;
                self.memory.save();
                log_info!(LOG, "caught a {} of level {}", pal.kind, pal.level);
                return Ok(Step::Acted);
            }
            let parameter = reference(&self.bridge.get(&pal.id, &["CharacterParameterComponent"])?[0]).unwrap_or_default();
            let holding = self.bridge.call(&parameter, "GetIsCapturedProcessing", Value::Null).is_ok_and(|v| v["return"].flag());
            if held && !holding && !parameter.is_empty() {
                log_info!(LOG, "the {} broke out", pal.kind);
                return Ok(Step::Acted);
            }
            held |= holding;
        }
        log_info!(LOG, "the sphere did not hold the {} ({:.0}% of its health left, {} spheres of {before})", pal.kind, pal.health / most.max(1.0) * 100.0, self.spheres(me)?);
        self.tried(&pal.id, 6, "no sphere holds it");
        Ok(Step::Acted)
    }

    /// Strikes a Pal once, or goes up to it.
    fn strike(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        if me.at.far(pal.at) > ARM {
            if self.walker.to(&self.bridge, me, pal.at, ARM * 0.7)? == Progress::Stuck {
                self.put_aside(&pal.id, "it cannot be got to");
            }
            return Ok(Step::Acted);
        }
        if !self.wield(BAT)? {
            self.wield(TOOLS.0)?;
        }
        self.bridge.input(&[Input::Look([me.at.yaw(pal.at), me.at.pitch(pal.at, EYES).clamp(-50.0, 20.0)]), Input::Hold("LeftMouseButton", 700)])?;
        pause(450);
        Ok(Step::Acted)
    }

    /// How many Pals were caught in this world.
    fn caught(&self) -> Result<i64, BridgeError> {
        let record = self.bridge.call("first:PalPlayerState", "GetRecordData", Value::Null)?;
        let record = reference(&record["return"]).unwrap_or_default();
        Ok(self.bridge.call(&record, "GetTotalPalCaptureCount", Value::Null)?["return"].int())
    }

    /// Chooses a kind of sphere there is one of, with the key that changes it.
    fn take_sphere(&mut self, me: &Me) -> Result<(), BridgeError> {
        let bag = senses::Bag::look(&self.bridge, me)?;
        for _ in 0..6 {
            let chosen = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.NowEquipBallItemID"])?;
            if bag.count(chosen[0].s()) > 0 {
                break;
            }
            self.bridge.input(&[Input::Tap("Two")])?;
            pause(300);
        }
        Ok(())
    }

    /// How many spheres are left.
    fn spheres(&self, me: &Me) -> Result<i64, BridgeError> {
        Ok(senses::Bag::look(&self.bridge, me)?.spheres())
    }

    /// Where the camera is.
    fn eye(&self) -> Result<Option<Place>, BridgeError> {
        let Some(camera) = reference(&self.bridge.get("first:PalPlayerController", &["PlayerCameraManager"])?[0]) else { return Ok(None) };
        Ok(Place::read(&self.bridge.call(&camera, "GetCameraLocation", Value::Null)?["return"]))
    }

    /// Where something is now; none when it is gone.
    fn place_of(&self, id: &str) -> Result<Option<Place>, BridgeError> {
        Ok(Place::read(&self.bridge.get(id, &["RootComponent.RelativeLocation"])?[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crosshair_is_on_the_pal() {
        let eye = Place { x: 0.0, y: 0.0, z: 100.0 };
        let [yaw, pitch] = aim(eye, Place { x: 0.0, y: 100.0, z: 0.0 });
        assert!((yaw - 90.0).abs() < 1e-6 && (pitch + 45.0).abs() < 1e-6);
    }

    #[test]
    fn only_wild_pals_not_too_strong_are_caught() {
        let me = Me { level: 2, ..Me::default() };
        let pal = |level, person, owned, x| Other { level, person, owned, at: Place { x, y: 0.0, z: 0.0 }, ..Other::default() };
        let near = [pal(2, false, false, 100.0), pal(9, false, false, 100.0), pal(1, true, false, 100.0), pal(1, false, true, 100.0), pal(1, false, false, 9000.0)];
        assert_eq!(catchable(&near, &me), near[..1]);
    }
}
