//! What it fights with. The hardest blow is for those who fight, and a gentler one for a Pal that is to be caught alive. And those that
//! fly out of reach are shot at: a blow struck at them from the ground goes through the air under them, however often it is struck. As long
//! as there is nothing that shoots, they are for the Pal that goes along, whose own attacks fly, and for a sphere once they are weak.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::senses::{self, Me, Other};
use super::super::walk::{turn, Progress};
use super::super::{beat, pals::FLIES_AT, pals::TELLS, Player, Step};
use super::aim::{aim, speed, LIFT};
use super::dodge;
use crate::base::{JsonExt, FASTER};
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.pals");

/// What it does not strike with, by parts of the classes' names: what shoots.
const SHOOTS: [&str; 5] = ["Bow", "Gun", "Rifle", "Launcher", "Grenade"];
/// What it shoots with, by the same; the gun with a hook is none.
const BOWS: &str = "Bowgun";
/// How often it is looked at what there is to strike with.
const ARMS: Duration = Duration::from_secs(10);
/// How much health a blow takes at the most for each point of a weapon's damage, and the share of a Pal's health that one may take when
/// that is to be caught.
const HITS: (f64, f64) = (2.4, 0.6);
/// How much health a bolt takes of a boss at the most for each point of its damage: by far less than of others.
const BOSS: f64 = 0.5;
/// How high over the middle of the character the lowest of somebody is that no blow reaches: an arm and a spear over its head.
const REACH: f64 = 230.0;
/// How near one it stays for its own Pal to be at it, and for how many looks before it is left alone.
const STAYS: (f64, u32) = (900.0, 150);
/// From how far off it shoots, and how near somebody on the ground is for there to be no time for that any more.
const RANGE: (f64, f64) = (2200.0, 900.0);
/// How long it aims at the most, and how near the middle of somebody's body the crosshair is then, in degrees.
const AIMS: (Duration, f64) = (Duration::from_millis(3600 / FASTER), 1.5);
/// How fast a bolt flies, in centimetres a second, and how long it takes to leave.
const BOLT: (f64, f64) = (9000.0, 0.05);
/// How long it may take for it to be seen that a bolt has hit.
const LANDS: Duration = Duration::from_millis(900 / FASTER);
/// How many bolts are shot past one before it is left alone.
const PAST: u32 = 6;

/// Whether the lowest of somebody is over the reach of somebody else, by where that is, and flies there. (Who leaps is higher up for a
/// moment as well: but all of them is, and they come down again.)
fn beyond(at: Place, its: Place, low: f64) -> bool {
    low > FLIES_AT.0 && its.z + low - at.z > REACH
}

/// What to strike with, of these weapons and their damage: the hardest; or for one that is to be spared with so much health left, the
/// hardest of those that leave it a good part of that, and the gentlest when none does.
fn fitting(all: &[(String, i64)], spare: Option<f64>) -> Option<&(String, i64)> {
    let leaves = |damage: i64| spare.is_none_or(|health| damage as f64 * HITS.0 < health * HITS.1);
    all.iter().filter(|(_, damage)| leaves(*damage)).max_by_key(|(_, damage)| *damage).or_else(|| all.iter().min_by_key(|(_, damage)| *damage))
}

/// Whether a bolt of this damage might take too much of the health that somebody has left who is to be caught.
fn kills(damage: i64, pal: &Other) -> bool {
    damage as f64 * if pal.chief() { BOSS } else { HITS.0 } >= pal.health * HITS.1
}

impl Player {
    /// What it has in its belt that is not broken, and the damage of each: what strikes, or what shoots.
    fn weapons(&self, shoots: bool) -> Result<Vec<(String, i64)>, BridgeError> {
        let all = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.spawnedWeaponsArray"])?;
        let of = |v: &&Value| if shoots { v["class"].s().contains(BOWS) } else { !SHOOTS.iter().any(|part| v["class"].s().contains(part)) };
        let all: Vec<String> = all[0].list().iter().filter(of).filter_map(reference).collect();
        let told = self.bridge.ask(&all.iter().flat_map(|id| ["GetDurability", "GetWeaponBaseDamage"].map(|what| Ask::call(id, what, Value::Null))).collect::<Vec<_>>())?;
        let whole = all.iter().zip(told.chunks(2)).filter(|(_, v)| v[0]["return"].as_f64().is_none_or(|left| left > 0.0));
        Ok(whole.map(|(id, v)| (id.clone(), v[1]["return"].int())).collect())
    }

    /// Takes in hand what strikes the hardest, or what suits one that is to be caught with so much health left.
    pub(in crate::play) fn arm(&mut self, spare: Option<f64>) -> Result<(), BridgeError> {
        let all = self.weapons(false)?;
        let Some((id, damage)) = fitting(&all, spare) else { return Ok(()) };
        let of = |damage: &i64| TELLS.0 * *damage as f64;
        let hardest = all.iter().map(|(_, damage)| damage).max().map_or(0.0, of);
        let gentlest = all.iter().map(|(_, damage)| *damage as f64 * HITS.0).fold(f64::MAX, f64::min);
        if self.hand.0 != of(damage) {
            // (What the other one did tells nothing of this one.)
            self.struck.1 = 0.0;
            log_debug!(
                LOG,
                "strikes with what does {damage}, of {:?}{}",
                all.iter().map(|(_, damage)| *damage).collect::<Vec<_>>(),
                spare.map_or(String::new(), |health| format!(": {health:.0} left of one to be caught"))
            );
        }
        (self.arms, self.hand) = ((hardest, Some(Instant::now())), (of(damage), gentlest));
        self.hold(std::slice::from_ref(id))?;
        Ok(())
    }

    /// Whether another blow of what it has in hand may take too much of the health that a Pal has left which is to be caught, and it has
    /// something gentler.
    pub(in crate::play) fn too_hard(&self, health: f64) -> bool {
        let hits = self.hand.0 / TELLS.0 * HITS.0;
        hits > self.hand.1 + 1.0 && hits >= health * HITS.1
    }

    /// Looks every now and then what it has to strike with: what it takes on depends on that.
    pub(in crate::play) fn look_at_arms(&mut self) -> Result<(), BridgeError> {
        if self.arms.1.is_none_or(|at| at.elapsed() > ARMS) {
            let before = self.arms.0;
            self.arms = (self.weapons(false)?.iter().map(|(_, damage)| TELLS.0 * *damage as f64).fold(0.0, f64::max), Some(Instant::now()));
            if self.arms.0 != before {
                log_debug!(LOG, "a second of its blows takes {:.0} points", self.arms.0);
            }
        }
        Ok(())
    }

    /// What it shoots with, and its damage, when there is something to shoot with that; but for one that is to be caught, and that a bolt
    /// would all but kill.
    pub(in crate::play) fn bow(&self, pal: &Other) -> Result<Option<(String, i64)>, BridgeError> {
        let Some((bow, damage)) = self.weapons(true)?.into_iter().next() else { return Ok(None) };
        let caught = self.foe.as_deref() != Some(pal.id.as_str()) && self.prized(pal);
        if caught && kills(damage, pal) {
            return Ok(None);
        }
        let told = self.bridge.ask(&["GetRemainBulletCount", "IsExistBulletInPlayerInventory"].map(|what| Ask::call(&bow, what, Value::Null)))?;
        Ok((told[0]["return"].int() > 0 || told[1]["return"].flag()).then_some((bow, damage)))
    }

    /// Shoots at somebody on the ground once before it runs up to them, when nothing stands between.
    pub(in crate::play) fn open_fire(&mut self, me: &Me, pal: &Other) -> Result<Option<Step>, BridgeError> {
        let (far, what) = (me.at.far(pal.at), format!("{} shot", pal.id));
        if !(RANGE.1..RANGE.0).contains(&far) || me.swimming || me.climbing || me.falling || self.tries.contains_key(&what) || !self.clear_to(me, pal.at)? {
            return Ok(None);
        }
        self.tries.insert(what, 1);
        let Some((bow, _)) = self.bow(pal)? else { return Ok(None) };
        self.shoot(me, pal, &bow).map(Some)
    }

    /// What is done about a Pal that flies too high for a blow; nothing when one reaches it.
    pub(in crate::play) fn out_of_reach(&mut self, me: &Me, pal: &Other) -> Result<Option<Step>, BridgeError> {
        let body = self.body(pal)?;
        let Some((its, lift)) = self.lifted(&pal.id)? else { return Ok(None) };
        if !beyond(me.at, its, lift + body.low) {
            return Ok(None);
        }
        let what = format!("{} aloft", pal.id);
        let bow = self.bow(pal)?;
        if !self.tries.contains_key(&what) {
            let over = (its.z + lift + body.low - me.at.z) / 100.0;
            log_debug!(LOG, "the {} flies out of reach, {over:.1} m over the character: {}", pal.kind, if bow.is_some() { "it is shot at" } else { "that is for its own Pal" });
        }
        let steps = self.tries.entry(what.clone()).or_insert(0);
        *steps += 1;
        if *steps > STAYS.1 {
            self.tries.remove(&what);
            self.put_aside(&pal.id, "it flies too high for a blow, and nothing else beats it");
            return Ok(Some(Step::Acted));
        }
        // (It keeps about there, and looks that way: what its Pal can do together with it goes where it looks.)
        if me.at.flat(its) > if bow.is_some() { RANGE.0 * 0.8 } else { STAYS.0 } {
            if self.walker.to(&self.bridge, me, its, STAYS.0 * 0.8)? == Progress::Stuck {
                self.put_aside(&pal.id, "it cannot be got to");
            }
            return Ok(Some(Step::Acted));
        }
        if let Some((bow, _)) = bow {
            return self.shoot(me, pal, &bow).map(Some);
        }
        // (One that is to be caught, and that a bolt would kill, is weak enough for a sphere.)
        if let Some((.., most, chance)) = self.odds.clone().filter(|(id, .., most, _)| *id == pal.id && pal.health < most * HITS.1) {
            return self.throw(me, pal, (chance, most), false).map(Some);
        }
        self.send_out(me, pal)?;
        if !self.out {
            self.put_aside(&pal.id, "it flies too high for a blow");
            return Ok(Some(Step::Acted));
        }
        self.walker.stop(&self.bridge)?;
        self.bridge.input(&[Input::Look([me.at.yaw(its), me.at.pitch(Place { z: its.z + lift + body.middle, ..its }, super::super::EYES)])])?;
        Ok(Some(Step::Waited))
    }

    /// Aims at the middle of somebody's body, where that will be when the bolt gets there, and shoots once. (When a boss begins with
    /// something that is meant for the character, it rolls out of the way instead.)
    pub(in crate::play) fn shoot(&mut self, me: &Me, pal: &Other, bow: &str) -> Result<Step, BridgeError> {
        self.walker.stop(&self.bridge)?;
        let body = self.body(pal)?;
        if !self.hold(&[bow.to_string()])? {
            return Ok(Step::Acted);
        }
        let life = format!("{}.SaveParameter.Hp.Value", senses::PARAMETER);
        let shooter = reference(&self.bridge.get("first:PalPlayerCharacter", &["ShooterComponent"])?[0]).unwrap_or_default();
        self.bridge.input(&[Input::Hold("RightMouseButton", AIMS.0.as_millis() as u64 + 1000)])?;
        let (since, mut been, mut shot, mut loads) = (Instant::now(), Vec::new(), None::<Instant>, None::<Instant>);
        let (mut off, mut far, mut health, mut attack) = (0.0, 0.0, pal.health, None::<String>);
        while since.elapsed() < AIMS.0 || shot.is_some_and(|at| at.elapsed() < LANDS) {
            let Some(eye) = self.eye()? else { break };
            let told = self.bridge.ask(&[
                Ask::get(&pal.id, &["RootComponent.RelativeLocation", LIFT, &life, "ActionComponent.CurrentAction", "RootComponent.RelativeRotation.Yaw"]),
                Ask::get("first:PalPlayerController", &["ControlRotation.Yaw", "ControlRotation.Pitch"]),
                Ask::call(&shooter, "IsAiming", Value::Null),
                Ask::call(&shooter, "IsReloading", Value::Null),
                Ask::call(bow, "GetRemainBulletCount", Value::Null),
            ])?;
            let Some(at) = Place::read(&told[0][0]) else { break };
            health = told[0][2].float() / senses::HEALTH_UNIT;
            if health <= 0.0 || shot.is_some() && health < pal.health - 0.5 {
                break;
            }
            let action = told[0][3]["class"].s();
            let begins = attack.as_deref() != Some(action) && dodge::attacks(action);
            attack = Some(action.to_string());
            if begins && pal.boss() && dodge::worth_it(me, pal, action, eye, at, told[0][4].float(), self.rolled.map(|at| at.elapsed())) {
                let yaw = eye.yaw(at);
                self.roll(&pal.kind, action, Input::Look([yaw, 0.0]), (yaw, eye.flat(at)), since.elapsed().as_millis() % 2 == 0)?;
                self.near.1 = None;
                return Ok(Step::Acted);
            }
            let at = Place { z: at.z + told[0][1].float() + body.middle, ..at };
            been.push((since.elapsed().as_secs_f64(), at));
            let goes = speed(&mut been);
            far = eye.far(at);
            let time = far / BOLT.0 + BOLT.1;
            let to = aim(eye, Place { x: at.x + goes.x * time, y: at.y + goes.y * time, z: at.z + goes.z * time });
            off = turn(told[1][0].float(), to[0]).hypot(turn(told[1][1].float(), to[1]));
            let mut inputs = vec![Input::Look(to)];
            let (aims, reloads, loaded) = (told[2]["return"].flag(), told[3]["return"].flag(), told[4]["return"].int() > 0);
            if shot.is_none() && aims && loaded && !reloads && off < AIMS.1 {
                inputs.push(Input::Tap("LeftMouseButton"));
                shot = Some(Instant::now());
            } else if shot.is_none() && !loaded && !reloads && loads.is_none_or(|at| at.elapsed() > LANDS) {
                inputs.push(Input::Tap("R"));
                loads = Some(Instant::now());
            }
            self.bridge.input(&inputs)?;
            beat(20);
        }
        // (The next bolt is laid in while it does something else.)
        self.bridge.input(&[Input::Release("RightMouseButton"), Input::Tap("R")])?;
        let (took, hit) = (since.elapsed().as_millis(), health < pal.health - 0.5);
        log_debug!(
            LOG,
            "{} the {} {:.0} m off: {health:.0} of {:.0} left, {off:.1} degrees beside it, {took} ms",
            if hit {
                "a bolt hit"
            } else if shot.is_some() {
                "a bolt went past"
            } else {
                "no bolt was shot at"
            },
            pal.kind,
            far / 100.0,
            pal.health
        );
        if hit {
            self.tries.remove(&format!("{} bolts", pal.id));
            self.tries.remove(&format!("{} aloft", pal.id));
        } else {
            self.tried(&format!("{} bolts", pal.id), PAST, "the bolts go past it");
            if self.aside.contains_key(&format!("{} bolts", pal.id)) {
                self.put_aside(&pal.id, "the bolts go past it");
            }
        }
        self.near.1 = None;
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_flies_over_its_head_is_out_of_reach() {
        let at = |z: f64| Place { z, ..Place::default() };
        assert!(beyond(at(0.0), at(-60.0), 570.0), "a hawk eight metres up");
        assert!(!beyond(at(0.0), at(-60.0), 200.0), "a bat that floats at its head");
        assert!(!beyond(at(0.0), at(150.0), -30.0), "one that stands on a ledge");
        assert!(!beyond(at(0.0), at(440.0), -14.0), "nor one that leaps");
    }

    #[test]
    fn a_boss_to_be_caught_is_shot_at_until_it_is_weak() {
        let one = |kind: &str, health: f64| Other { kind: kind.into(), health, ..Other::default() };
        assert!(kills(280, &one("Deer", 1000.0)) && !kills(280, &one("BOSS_Deer", 1000.0)));
        assert!(kills(280, &one("BOSS_Deer", 200.0)));
    }

    #[test]
    fn a_pal_to_be_caught_is_not_killed_with_a_sword() {
        let all: Vec<(String, i64)> = [("axe", 30), ("sword", 180), ("spear", 80)].map(|(what, damage)| (what.to_string(), damage)).to_vec();
        let with = |spare: Option<f64>| fitting(&all, spare).unwrap().0.as_str();
        assert_eq!((with(None), with(Some(2000.0))), ("sword", "sword"), "somebody who fights, and a strong one");
        assert_eq!((with(Some(500.0)), with(Some(100.0))), ("spear", "axe"), "the less it has left the gentler the blow");
        assert!(fitting(&[], None).is_none());
    }
}
