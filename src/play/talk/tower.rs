//! The towers of the land: how it goes into one, and the fight with the boss in there. Whoever holds the key at the door is put on a
//! list, and let in a while later; walking off takes them off it again. Inside nobody can run away, and the time is limited.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Widget};
use crate::bridge::{Ask, BridgeError, Input};
use crate::logging::Logger;
use crate::play::camp::{self, palbox};
use crate::play::senses::{Bag, Me, Other};
use crate::play::{menus, pals, pause, walk, Player, Step};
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
/// What is pressed on the way in, the first that is shown: how hard the fight is to be, and that it is really meant.
const PRESSES: [&str; 5] = ["Normal", "Enter", "Challenge", "Start", "Yes"];
/// How the names of the kinds begin that are bosses in a tower.
const BOSS: &str = "GYM_";
/// The health under which it leaves the boss to its Pal and keeps away, until it has so much again.
const KEEPS: (f64, f64) = (0.35, 0.6);
/// How far it keeps away then, and how long it runs one way.
const AWAY: (f64, u64) = (1500.0, 450);
/// From how near it strikes at the boss.
const NEAR: f64 = 700.0;
/// What makes it well again at once, by how the names of the items begin.
const HEALS: &str = "Potion";
/// How long it takes at the least from one look at its Pals to the next.
const LOOKS: Duration = Duration::from_secs(3);

/// How it stands in the fight with the boss of a tower.
#[derive(Debug, Default)]
pub(in crate::play) struct Duel {
    /// whether it keeps away from the boss, until it is better
    spares: bool,
    /// where it was when it last ran on
    kept: Option<Place>,
    /// whether it runs around the boss the other way
    other: bool,
}

/// What of the way in is shown now that can be pressed.
fn press(ui: &[Widget]) -> Option<&'static str> {
    PRESSES.into_iter().find(|text| ui.iter().any(|w| w.text.trim() == *text))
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
                pause(700);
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
            pause(250);
        }
        Ok(listed)
    }

    /// The boss of the tower it is in.
    pub(in crate::play) fn boss(&self) -> Option<Other> {
        self.near.0.iter().chain(&self.afar).find(|o| o.kind.starts_with(BOSS) && !o.owned && o.health > 0.0).cloned()
    }

    /// Fights the boss of a tower: with its Pals, one after the other, and with its own blows as long as it is well enough.
    pub(in crate::play) fn brave(&mut self, me: &Me, boss: &Other) -> Result<Step, BridgeError> {
        if self.foe.as_deref() != Some(boss.id.as_str()) {
            log_info!(LOG, "fighting the {} of level {} with {:.0} health", boss.kind, boss.level, boss.health);
            (self.foe, self.job, self.goal) = (Some(boss.id.clone()), None, None);
        }
        self.next_out(me, boss)?;
        self.aside.remove(&boss.id);
        self.duel.spares = me.health < if self.duel.spares { KEEPS.1 } else { KEEPS.0 };
        if !self.duel.spares {
            let far = me.at.flat(boss.at);
            if far > NEAR {
                let mut inputs = vec![Input::Look([me.at.yaw(boss.at), 0.0])];
                inputs.extend(walk::steer(me.at.yaw(boss.at), 400));
                inputs.push(Input::Hold("LeftShift", 400));
                self.bridge.input(&inputs)?;
                pause(150);
                return Ok(Step::Acted);
            }
            return self.strike_at_boss(me, boss);
        }
        if let Some((slot, item)) =
            Bag::look(&self.bridge, me)?.slots.iter().find(|s| s.count > 0 && s.item.starts_with(HEALS) && !self.aside.contains_key(&s.item)).map(|s| (s.id.clone(), s.item.clone()))
        {
            return self.use_up(me, &slot, &item, None);
        }
        // (Held up by a wall it turns the other way.)
        if self.duel.kept.replace(me.at).is_some_and(|last| last.flat(me.at) < 60.0) {
            self.duel.other = !self.duel.other;
        }
        let yaw = aside(me.at, boss.at, self.duel.other);
        let mut inputs = vec![Input::Look([yaw, 0.0])];
        inputs.extend(walk::steer(yaw, AWAY.1));
        inputs.push(Input::Hold("LeftShift", AWAY.1));
        self.bridge.input(&inputs)?;
        pause(AWAY.1 / 2);
        Ok(Step::Acted)
    }

    /// Sends out the strongest of its Pals that can still fight, when none is out.
    fn next_out(&mut self, me: &Me, boss: &Other) -> Result<(), BridgeError> {
        if self.sent.is_some_and(|at| at.elapsed() < LOOKS) {
            return Ok(());
        }
        self.sent = Some(Instant::now());
        let Some(holder) = camp::party(&self.bridge)? else { return Ok(()) };
        if reference(&self.bridge.call(&holder, "TryGetSpawnedOtomo", Value::Null)?["return"]).is_some() {
            return Ok(());
        }
        let places: Vec<Ask> = (0..palbox::PARTY).map(|i| Ask::call(&holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect();
        let slots: Vec<String> = self.bridge.ask(&places)?.iter().map(|v| reference(&v["return"]).unwrap_or_default()).collect();
        let own = palbox::those(&self.bridge, slots.iter().filter(|slot| !slot.is_empty()).cloned().collect())?;
        let Some(pal) = own.iter().filter(|pal| !pal.out).max_by_key(|pal| pal.level) else { return Ok(()) };
        let Some(place) = slots.iter().position(|slot| *slot == pal.slot).map(|i| i as i64) else { return Ok(()) };
        for _ in 0..palbox::PARTY {
            if self.bridge.call(&holder, "GetSelectedOtomoID", Value::Null)?["return"].int() == place {
                break;
            }
            self.bridge.input(&[Input::Tap("Three")])?;
            pause(250);
        }
        log_info!(LOG, "sending out the {} of level {} at the {}", pal.kind, pal.level, boss.kind);
        self.bridge.input(&[Input::Look([me.at.yaw(boss.at), 0.0]), Input::Hold("E", pals::SEND.0)])?;
        pause(pals::SEND.0 + 100);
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
        assert_eq!(press(&ui(&["FPS 59"])), None);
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
