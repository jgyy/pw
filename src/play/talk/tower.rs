//! The towers of the land: how it goes into one, and the fight with the boss in there. Whoever holds the key at the door is put on a
//! list, and let in a while later; walking off takes them off it again. Inside nobody can run away, and the time is limited.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Widget};
use crate::bridge::{BridgeError, Input};
use crate::logging::Logger;
use crate::play::camp;
use crate::play::senses::{Bag, Me, Other, TOWERS};
use crate::play::{beat, menus, pause, walk, Player, Step};
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.tower");

/// What the door of a tower is called, and how long the key is held to go in, in milliseconds.
pub(super) const DOOR: (&str, u64) = ("PalBossTower", 3000);
/// How long it waits at the door for something to come of it, and how long once it is on the list.
const WAITS: (Duration, Duration) = (Duration::from_secs(8), Duration::from_secs(90));
/// What a door says when nobody is at it.
const OPEN: &str = "Open";
/// How far it was moved when it is inside.
const INSIDE: f64 = 2500.0;
/// How near the door the tower is that it belongs to.
const AT_DOOR: f64 = 3000.0;
/// What the door offers once somebody is on its list: for that the key is held a second time.
const BEGIN: &str = "Begin Boss Battle";
/// What is pressed on the way in, the first that is shown: how hard the fight is to be, and that it is really meant.
const PRESSES: [&str; 6] = ["Normal", "Enter", "Challenge", "Start", "Yes", "Confirm"];
/// The health under which it leaves the boss to its Pal and keeps away, until it has so much again; and under which it does so even
/// when it reckons to win.
const KEEPS: (f64, f64, f64) = (0.25, 0.45, 0.1);
/// What share of the boss's health must be gone for it to be reckoned from how the fight goes who wins it, and how much more than
/// that says the character must be able to bear.
const RECKONS: (f64, f64) = (0.1, 1.15);
/// How far it keeps away then, and how long it runs one way.
const AWAY: (f64, u64) = (1500.0, 450);
/// From how near it strikes at the boss.
const NEAR: f64 = 700.0;
/// How near the boss is for it to get away from there before it shoots, from how far off it does, and after how many runs it does all the
/// same.
const SHOOTS: (f64, f64, u32) = (900.0, 2500.0, 4);
/// What makes it well again at once, by how the names of the items begin.
const HEALS: &str = "Potion";
/// How far from where it fought it is when it has been brought out of the tower, and how long that takes at the most once the boss is
/// beaten.
const OUT: (f64, Duration) = (20_000.0, Duration::from_secs(40));
/// How long it takes at the least from one look at its Pals to the next.
const LOOKS: Duration = Duration::from_secs(3);

/// What the character and the boss have cost each other so far.
#[derive(Debug, Default)]
struct Toll {
    /// what health each had when that was last looked at
    was: Option<(f64, f64)>,
    /// what the character lost, as a share of its health
    own: f64,
    /// what the boss lost, in points
    its: f64,
}

impl Toll {
    /// Takes in what health they have now. (What is healed meanwhile is no gain of the fight's.)
    fn take(&mut self, own: f64, its: f64) {
        if let Some(was) = self.was.replace((own, its)) {
            self.own += (was.0 - own).max(0.0);
            self.its += (was.1 - its).max(0.0);
        }
    }

    /// Whether the boss is beaten before the character is, when it goes on like this.
    fn wins(&self, own: f64, its: f64) -> bool {
        self.its > RECKONS.0 * (self.its + its) && own > self.own * its / self.its * RECKONS.1
    }
}

/// How it stands in the fight with the boss of a tower.
#[derive(Debug, Default)]
pub(in crate::play) struct Duel {
    /// where it stood when the boss was last there, and when that was
    stood: Option<(Place, Instant)>,
    /// what it has cost both of them
    toll: Toll,
    /// what each of its Pals is worth against this one, by the place it is in
    pub(in crate::play) worth: HashMap<String, f64>,
    /// when it was last looked at how the Pal that is out is doing
    pub(in crate::play) looked: Option<Instant>,
    /// whether it keeps away from the boss, until it is better
    spares: bool,
    /// where it was when it last ran on
    kept: Option<Place>,
    /// how many times it ran on since it last shot
    draws: u32,
    /// whether it runs around the boss the other way
    other: bool,
}

/// What of the way in is shown now that can be pressed.
pub(in crate::play) fn press(ui: &[Widget]) -> Option<&'static str> {
    PRESSES.into_iter().find(|text| ui.iter().any(|w| w.text.trim() == *text))
}

/// Whether the door waits for the key to be held once more for the fight to begin.
fn begins(ui: &[Widget]) -> bool {
    ui.iter().any(|w| w.text.contains(BEGIN))
}

/// Which way somebody at `at` runs to keep away from a boss at `boss`: straight away when it is near, else around it, one way or the
/// other.
fn aside(at: Place, boss: Place, other: bool) -> f64 {
    let around = if at.flat(boss) < AWAY.0 { 35.0 } else { 90.0 };
    boss.yaw(at) + if other { -around } else { around }
}

impl Player {
    /// Stays at the door of a tower after the key was held there, until it is let in. Whether it was.
    pub(super) fn let_in(&mut self, me: &Me) -> Result<bool, BridgeError> {
        let towers = self.bridge.find("PalBossTower", &["InstanceModel"], Some([me.at.x, me.at.y, me.at.z, AT_DOOR]))?;
        let Some(model) = towers.first().and_then(|tower| reference(tower.value(0))) else { return Ok(false) };
        let (since, mut told, mut listed) = (Instant::now(), String::new(), false);
        while since.elapsed() < if listed { WAITS.1 } else { WAITS.0 } {
            let state = self.bridge.get(&model, &["BossBattleState", "EntryPlayers"])?;
            let ui = self.bridge.ui()?;
            listed |= state[0].s() != OPEN || !state[1].list().is_empty();
            let texts: Vec<&str> = ui.iter().map(|w| w.text.trim()).filter(|text| !text.is_empty() && !text.starts_with("FPS")).collect();
            let now = format!("{} with {} on the list, {texts:?}", state[0].s(), state[1].list().len());
            if now != told {
                log_debug!(LOG, "at the door: {now}");
                told = now;
            }
            if let Some(text) = press(&ui) {
                log_info!(LOG, "going in: {text}");
                menus::press(&self.bridge, &ui, text)?;
                beat(700);
                continue;
            }
            if begins(&ui) {
                log_info!(LOG, "on the list: holding the key for the fight to begin");
                self.bridge.input(&[Input::Hold("F", DOOR.1)])?;
                pause(DOOR.1 + 300);
                continue;
            }
            let Some(now) = Me::look(&self.bridge)? else { return Ok(true) };
            if self.playing()? || now.at.far(me.at) > INSIDE {
                log_info!(LOG, "it is let into the tower");
                return Ok(true);
            }
            // (Somebody attacks it meanwhile: that comes first.)
            if now.down || now.health < me.health - 0.2 {
                return Ok(listed);
            }
            beat(250);
        }
        Ok(listed)
    }

    /// The boss of the tower it is in.
    pub(in crate::play) fn boss(&self) -> Option<Other> {
        self.near.0.iter().chain(&self.afar).find(|o| o.kind.starts_with(TOWERS) && !o.owned && o.health > 0.0).cloned()
    }

    /// Whether it is still in the tower whose boss it has beaten: it is brought out after a while, and until then no way leads anywhere.
    pub(in crate::play) fn shut_in(&mut self, me: &Me) -> bool {
        let inside = self.duel.stood.is_some_and(|(at, since)| me.at.far(at) < OUT.0 && since.elapsed() < OUT.1);
        if !inside {
            self.duel.stood = None;
        }
        inside
    }

    /// Fights the boss of a tower: with its Pals, one after the other, and with its own blows as long as it is well enough.
    pub(in crate::play) fn brave(&mut self, me: &Me, boss: &Other) -> Result<Step, BridgeError> {
        if self.foe.as_deref() != Some(boss.id.as_str()) {
            log_info!(LOG, "fighting the {} of level {} with {:.0} health", boss.kind, boss.level, boss.health);
            (self.foe, self.job, self.goal) = (Some(boss.id.clone()), None, None);
            // (There is time for that while the scene before the fight is played.)
            self.duel = Duel { worth: self.drill(&boss.kind)?, ..Duel::default() };
        }
        self.duel.stood = Some((me.at, Instant::now()));
        self.next_out(me, boss)?;
        self.aside.remove(&boss.id);
        // (What it loses while it keeps away is not the price of its blows.)
        if self.duel.spares {
            self.duel.toll.was = None;
        }
        self.duel.toll.take(me.health, boss.health);
        let wins = me.health > KEEPS.2 && self.duel.toll.wins(me.health, boss.health);
        let spares = !wins && me.health < if self.duel.spares { KEEPS.1 } else { KEEPS.0 };
        if spares != self.duel.spares {
            log_info!(LOG, "{} the {} (health {:.0}%, its {:.0})", if spares { "keeping away from" } else { "back at" }, boss.kind, me.health * 100.0, boss.health);
            self.duel.spares = spares;
        }
        if !self.duel.spares {
            let far = me.at.flat(boss.at);
            // (From afar as long as it has something to shoot: beside a boss each of its blows lands.)
            if let Some((bow, _)) = self.bow(boss)? {
                if far < SHOOTS.0 && self.duel.draws < SHOOTS.2 {
                    self.duel.draws += 1;
                    return self.keep_away(me, boss);
                }
                if far < SHOOTS.1 {
                    self.duel.draws = 0;
                    return self.shoot(me, boss, &bow);
                }
            }
            if far > NEAR {
                let mut inputs = vec![Input::Look([me.at.yaw(boss.at), 0.0])];
                inputs.extend(walk::steer(me.at.yaw(boss.at), 400));
                inputs.push(Input::Hold("LeftShift", 400));
                self.bridge.input(&inputs)?;
                beat(150);
                return Ok(Step::Acted);
            }
            return self.strike_at_boss(me, boss);
        }
        if let Some((slot, item)) =
            Bag::look(&self.bridge, me)?.slots.iter().find(|s| s.count > 0 && s.item.starts_with(HEALS) && !self.aside.contains_key(&s.item)).map(|s| (s.id.clone(), s.item.clone()))
        {
            return self.use_up(me, &slot, &item, None);
        }
        self.keep_away(me, boss)
    }

    /// Runs on a few steps, away from the boss and around it.
    fn keep_away(&mut self, me: &Me, boss: &Other) -> Result<Step, BridgeError> {
        // (Held up by a wall it turns the other way.)
        if self.duel.kept.replace(me.at).is_some_and(|last| last.flat(me.at) < 60.0) {
            self.duel.other = !self.duel.other;
        }
        let yaw = aside(me.at, boss.at, self.duel.other);
        let mut inputs = vec![Input::Look([yaw, 0.0])];
        inputs.extend(walk::steer(yaw, AWAY.1));
        inputs.push(Input::Hold("LeftShift", AWAY.1));
        self.bridge.input(&inputs)?;
        beat(AWAY.1 / 2);
        Ok(Step::Acted)
    }

    /// Sends out the one of its Pals that does the most to this boss, of those that can still fight, when none is out.
    fn next_out(&mut self, me: &Me, boss: &Other) -> Result<(), BridgeError> {
        let Some(holder) = camp::party(&self.bridge)? else { return Ok(()) };
        let relieved = self.relieve(&holder)?;
        if !relieved && self.sent.is_some_and(|at| at.elapsed() < LOOKS) {
            return Ok(());
        }
        self.sent = Some(Instant::now());
        if let Some(pal) = reference(&self.bridge.call(&holder, "TryGetSpawnedOtomo", Value::Null)?["return"]) {
            if !self.call_up(&pal, me, boss)? {
                return self.lend_a_hand(me, boss);
            }
        }
        self.call_forth(&holder, me, boss)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_thing_to_press_on_the_way_in_is_how_hard_it_is_to_be() {
        let ui = |texts: &[&str]| texts.iter().map(|text| Widget { text: text.to_string(), ..Widget::default() }).collect::<Vec<_>>();
        assert_eq!(press(&ui(&["Hard", "Enter", "Normal"])), Some("Normal"));
        assert_eq!(press(&ui(&["Waiting for others", "Yes"])), Some("Yes"));
        assert_eq!(press(&ui(&["Boss battle will begin shortly.", "Confirm", "Cancel"])), Some("Confirm"));
        assert_eq!(press(&ui(&["FPS 59"])), None);
        assert!(begins(&ui(&["[Hold] Begin Boss Battle"])) && !begins(&ui(&["Join Boss Battle"])));
    }

    #[test]
    fn it_fights_on_as_long_as_it_reckons_to_win() {
        let mut toll = Toll::default();
        toll.take(1.0, 12000.0);
        assert!(!toll.wins(1.0, 12000.0), "nothing is known yet");
        toll.take(0.7, 6000.0);
        assert!(toll.wins(0.7, 6000.0), "the other half costs as much again");
        assert!(!toll.wins(0.3, 6000.0), "by a hair is not enough");
        toll.take(0.9, 6000.0);
        assert!((toll.own - 0.3).abs() < 1e-9, "a potion does not undo what the fight costs");
    }

    #[test]
    fn hurt_it_runs_away_from_the_boss_and_not_to_it() {
        let (boss, at) = (Place::default(), Place { x: 500.0, y: 0.0, z: 0.0 });
        for other in [false, true] {
            assert!(walk::turn(aside(at, boss, other), boss.yaw(at)).abs() < 60.0);
        }
        let far = Place { x: 2500.0, y: 0.0, z: 0.0 };
        assert!((walk::turn(aside(far, boss, false), boss.yaw(far)).abs() - 90.0).abs() < 1.0, "around it, or it would end up at the wall");
    }
}
