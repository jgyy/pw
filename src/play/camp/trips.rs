//! The base's expedition station: who waits in the Palbox is sent out from there, comes back after a while, and brings what is to be had
//! nowhere else, such as what the lab needs. The game chooses who goes.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::super::senses::Me;
use super::super::talk::tower;
use super::super::walk;
use super::super::{menus, pause, soon, until, Player, Step};
use super::{Building, LOG};
use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::{log_debug, log_info};

/// The building, and what the game keeps of how it stands there.
pub const STATION: &str = "Expedition";
/// See [`STATION`].
const MODEL: &str = "PalMapObjectCharacterTeamMissionModel";
/// The window of the station, and the entries in it, one for each place that somebody can be sent to.
const WINDOW: (&str, &str) = ("WBP_PalExpedition_C", "WBP_Expedition_StageList_C");
/// What the window does when an entry is pressed, when the game is to choose who goes, and when they are to set out.
const PRESSES: [&str; 3] = [
    "BndEvt__WBP_PalExpedition_WBP_Expedition_K2Node_ComponentBoundEvent_2_OnClickedMissionPanel__DelegateSignature",
    "BndEvt__WBP_PalExpedition_WBP_Expedition_K2Node_ComponentBoundEvent_9_OnClickedAutoSelectButton__DelegateSignature",
    "BndEvt__WBP_PalExpedition_WBP_Expedition_K2Node_ComponentBoundEvent_14_OnClickedStartMissionButton__DelegateSignature",
];
/// The places on the deck of a station that it is used from, as it stands itself: so far ahead and aside, and how high the deck is. (The
/// front of it, where no roof is over it: the rest it would take for a cave. From the ground below, on a slope, it is not offered.)
const DECK: ([(f64, f64); 4], f64) = ([(1000.0, 0.0), (1000.0, 200.0), (1000.0, -200.0), (700.0, 0.0)], 112.0);
/// For how long the place beside it that it makes for is kept.
const KEEPS: Duration = Duration::from_secs(20);
/// How long the window takes to come up, and how long what is pressed in it takes to be done, in milliseconds.
const TAKES: (Duration, u64) = (Duration::from_secs(2), 2500);

/// How it stands at the station.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Trip {
    /// there is none, or it is not ready
    #[default]
    None,
    /// nobody is out
    Ready,
    /// some are out
    Away,
    /// they are back, and what they brought lies there
    Back,
}

impl Trip {
    /// Reads what the game calls it.
    fn read(state: &str) -> Trip {
        match state {
            "Ready" => Trip::Ready,
            "InProgress" => Trip::Away,
            "Reward" => Trip::Back,
            _ => Trip::None,
        }
    }
}

/// The places on the deck of a station at `at` that is turned by `yaw` from which it is used.
fn sides(at: Place, yaw: f64) -> Vec<Place> {
    let (sin, cos) = yaw.to_radians().sin_cos();
    DECK.0.iter().map(|(x, y)| Place { x: at.x + x * cos - y * sin, y: at.y + x * sin + y * cos, z: at.z + DECK.1 }).collect()
}

/// How it stands at the station of the base, when it has one.
pub fn look(bridge: &Bridge, buildings: &[Building]) -> Result<Trip, BridgeError> {
    if !buildings.iter().any(|one| one.what == STATION && one.done) {
        return Ok(Trip::None);
    }
    Ok(bridge.find(MODEL, &["State"], None)?.first().map_or(Trip::None, |model| Trip::read(model.value(0).s())))
}

impl Player {
    /// Sends some of those who wait in the Palbox out from the station, or takes what they brought.
    pub(in crate::play) fn expedite(&mut self, me: &Me, station: &Building) -> Result<Step, BridgeError> {
        let side = match self.station.filter(|(_, since)| since.elapsed() < KEEPS) {
            Some((side, _)) => side,
            None => self.station.insert((self.beside_it(me, station)?, Instant::now())).0,
        };
        if !self.at_side(me, station, side)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        let before = look(&bridge, std::slice::from_ref(station))?;
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let window = until(TAKES.0, || bridge.shown(WINDOW.0))?;
        let changed = |from: Trip| Ok::<_, BridgeError>(look(&bridge, std::slice::from_ref(station))? != from);
        match (window, before) {
            (Some(window), Trip::Ready) => match self.send_off(&window)? {
                Some(place) => log_info!(LOG, "an expedition to {place} has set out"),
                None => drop(self.tried(&station.id, 3, "nobody sets out from there")),
            },
            (window, _) => {
                // (What they brought is taken with the key, or asked for with a button.)
                let on = soon(TAKES.1, || {
                    let ui = bridge.ui()?;
                    if let Some(text) = tower::press(&ui) {
                        menus::press(&bridge, &ui, text)?;
                    }
                    changed(before)
                })?;
                if on {
                    log_info!(LOG, "has taken what the expedition brought");
                } else {
                    self.tell_screen(&format!("at the station ({before:?}, window {})", window.is_some()))?;
                    self.tried(&station.id, 3, "nothing comes of it at the station");
                }
            }
        }
        self.close()?;
        (self.camp.1, self.weighed) = (None, None);
        Ok(Step::Acted)
    }

    /// The place on the deck of the station to use it from: of those a way leads to, the one with the shortest.
    fn beside_it(&self, me: &Me, station: &Building) -> Result<Place, BridgeError> {
        let yaw = self.bridge.get(&station.id, &["RootComponent.RelativeRotation.Yaw"])?[0].float();
        let sides = sides(station.at, yaw);
        let ways = walk::ways(&self.bridge, me, &sides)?;
        let best = sides.iter().zip(&ways).filter(|(side, way)| walk::leads(me, **side, way)).min_by(|a, b| a.1.length.total_cmp(&b.1.length));
        let nearest = || sides.iter().min_by(|a, b| me.at.flat(**a).total_cmp(&me.at.flat(**b)));
        Ok(best.map(|(side, _)| side).or_else(nearest).copied().unwrap_or(station.at))
    }

    /// Chooses where to in the window, has the game choose who goes, and sends them off; to where, when they set out.
    fn send_off(&mut self, window: &str) -> Result<Option<String>, BridgeError> {
        let bridge = self.bridge.clone();
        // (The entries are there a moment after the window. Some only open once the boss of a tower is beaten.)
        let found = until(TAKES.0, || {
            let all = bridge.find(WINDOW.1, &["MyMissionInfo.MissionId", "MyMissionInfo.bEnableChallenge"], None)?;
            Ok(all.into_iter().find(|one| one.value(1).flag() && !["", "None"].contains(&one.value(0).s())).map(|one| (one.id.clone(), one.value(0).s().to_string())))
        })?;
        let Some((entry, place)) = found else {
            self.tell_screen("no expedition can be chosen")?;
            return Ok(None);
        };
        let told = |what: &'static str| Ok::<_, BridgeError>(bridge.find(MODEL, &[what], None)?.first().map(|model| model.value(0).s().to_string()).unwrap_or_default());
        bridge.call(window, PRESSES[0], json!({ "Widget": entry }))?;
        if !soon(TAKES.1, || Ok(told("TargetMissionId")? == place))? {
            self.tell_screen(&format!("{place} is not chosen"))?;
            return Ok(None);
        }
        bridge.call(window, PRESSES[1], Value::Null)?;
        pause(800);
        bridge.call(window, PRESSES[2], Value::Null)?;
        let off = soon(TAKES.1, || {
            let ui = bridge.ui()?;
            if let Some(text) = tower::press(&ui) {
                menus::press(&bridge, &ui, text)?;
            }
            Ok(told("State")? == "InProgress")
        })?;
        if !off {
            self.tell_screen(&format!("nobody sets out for {place}"))?;
        }
        Ok(off.then_some(place))
    }

    /// Writes down what stands on the screen, for what does not go as it should.
    pub(super) fn tell_screen(&self, what: &str) -> Result<(), BridgeError> {
        let texts: Vec<String> = self.bridge.ui()?.iter().map(|w| w.text.trim().to_string()).filter(|text| !text.is_empty()).collect();
        log_debug!(LOG, "{what}: {:?}", &texts[texts.len().saturating_sub(70)..]);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_station_is_used_from_its_deck() {
        let at = Place { x: 1000.0, y: 0.0, z: 5.0 };
        let all = sides(at, 90.0);
        assert!(all.iter().all(|side| side.y > 0.0 && side.z > at.z + 100.0), "turned by a right angle its front lies to the south, above the ground");
        assert!((all[0].x - at.x).abs() < 1e-6 && (all[0].y - 1000.0).abs() < 1e-6);
    }

    #[test]
    fn it_is_known_whether_somebody_is_out() {
        assert_eq!(["Ready", "InProgress", "Reward", "None", ""].map(Trip::read), [Trip::Ready, Trip::Away, Trip::Back, Trip::None, Trip::None]);
    }
}
