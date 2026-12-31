//! The camp: what is built about the character, putting up more, and making things at a bench. All of it through the
//! menus and keys a player uses: the build menu, the bench's list of recipes, and the key held down while working.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::senses::Me;
use super::{pause, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Widget};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.camp");

/// The heart of the camp.
const PALBOX: &str = "PalBoxV2";
/// How far about a place the ground must be level for the camp, and how level.
const LEVEL: (f64, f64) = (420.0, 70.0);
/// How long a building waits for which there was no room.
const ELSEWHERE: Duration = Duration::from_secs(45);
/// The build menu's list.
const MENU: &str = "WBP_IngameMenu_Construction_Menu_C";
/// A bench's list of recipes.
const RECIPES: &str = "WBP_IngameMenu_WorkSpace_C";
/// The Palbox's list of Pals.
const BOX: &str = "WBP_BoxPalList_C";
/// What stands over the camp's missions on screen.
const MISSIONS: &str = "Current Base Missions";
/// How near a building the character is at the least to use it.
const AT_IT: f64 = 330.0;

/// How far from other buildings the character stands to put one up (it comes up some 3 m ahead).
const ROOM: f64 = 750.0;

/// What a bench is at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Making {
    /// nothing (or it is no bench)
    #[default]
    Nothing,
    /// something is waiting to be worked on
    Something,
    /// something is made and waits to be taken
    Made,
}

/// Something built, or being built.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Building {
    /// the building
    pub id: String,
    /// what it is (`Workbench`)
    pub what: String,
    /// where it stands
    pub at: Place,
    /// whether it is finished
    pub done: bool,
    /// what it is at, for a bench
    pub making: Making,
}

/// The buildings within `reach` of a place, the nearest first.
pub fn buildings(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Building>, BridgeError> {
    let model = |name: &str| format!("MapObjectModel.{name}");
    let paths = ["RootComponent.RelativeLocation".to_string(), model("BuildObjectId"), model("BuildProcess.State"), model("ConcreteModel")];
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let found = bridge.find("PalBuildObject", &paths, Some([at.x, at.y, at.z, reach]))?;
    let benches: Vec<Option<String>> = found.iter().map(|t| reference(t.value(3)).filter(|_| t.value(3)["class"].s().contains("ConvertItem"))).collect();
    let ask = |id: &String| [Ask::call(id, "GetRemainCreateNum", Value::Null), Ask::call(id, "GetProductSlot", Value::Null)];
    let told = bridge.ask(&benches.iter().flatten().flat_map(ask).collect::<Vec<_>>())?;
    let slots = bridge.ask(&told.iter().skip(1).step_by(2).map(|v| Ask::get(&reference(&v["return"]).unwrap_or_default(), &["StackCount"])).collect::<Vec<_>>())?;
    let mut making = told.chunks(2).zip(slots).map(|(bench, slot)| match (bench[0]["return"].int(), slot[0].int()) {
        (_, 1..) => Making::Made,
        (1.., _) => Making::Something,
        _ => Making::Nothing,
    });
    let mut all: Vec<Building> = found
        .iter()
        .zip(&benches)
        .filter_map(|(t, bench)| {
            let making = bench.as_ref().and_then(|_| making.next()).unwrap_or_default();
            Some(Building { id: t.id.clone(), what: t.value(1).s().to_string(), at: Place::read(t.value(0))?, done: t.value(2).s() == "Completed", making })
        })
        .collect();
    all.sort_by(|a, b| at.far(a.at).total_cmp(&at.far(b.at)));
    Ok(all)
}

/// How the camp stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camp {
    /// how many Pals go with the character
    pub party: i64,
    /// how many more Pals could work at the camp
    pub posts: i64,
    /// whether all that its next level asks for is done
    pub ready: bool,
}

/// The component that holds the Pals that go with the character.
fn party(bridge: &Bridge) -> Result<Option<String>, BridgeError> {
    let holders = bridge.find("PalOtomoHolderComponentBase", &[], None)?;
    // (A stranger's holder is no player's: the player's is on its controller.)
    let ask: Vec<Ask> = holders.iter().map(|h| Ask::call(&h.id, "IsControlledByPlayer", Value::Null)).collect();
    let told = bridge.ask(&ask)?;
    Ok(holders.into_iter().zip(told).find(|(_, v)| v["return"].flag()).map(|(h, _)| h.id))
}

/// Whether every line under the camp's missions on screen tells of so many done of as many (`Build a chest.(1/1)`).
fn missions_done(ui: &[Widget]) -> bool {
    let done = |text: &str| {
        let (left, right) = text.trim_end().strip_suffix(')')?.rsplit_once('(')?.1.split_once('/')?;
        Some(left.trim().parse::<i64>().ok()? >= right.trim().parse::<i64>().ok()?)
    };
    let mut lines = ui.iter().map(|w| w.text.as_str()).filter(|t| !t.is_empty()).skip_while(|t| *t != MISSIONS).skip(1).map_while(done).peekable();
    lines.peek().is_some() && lines.all(|d| d)
}

/// How the camp stands now.
pub fn camp(bridge: &Bridge) -> Result<Camp, BridgeError> {
    let party = match party(bridge)? {
        Some(holder) => bridge.call(&holder, "GetOtomoCount", Value::Null)?["return"].int(),
        None => 0,
    };
    let slots = match bridge.call("first:PalBaseCampWorkerDirector", "GetCharacterHandleSlots", Value::Null) {
        Ok(v) => v["OutSlots"].list().iter().filter_map(reference).collect::<Vec<_>>(),
        Err(BridgeError::Refused(_)) => Vec::new(),
        Err(e) => return Err(e),
    };
    let told = bridge.ask(&slots.iter().flat_map(|s| [Ask::call(s, "IsEmpty", Value::Null), Ask::call(s, "IsLocked", Value::Null)]).collect::<Vec<_>>())?;
    let posts = told.chunks(2).filter(|v| v[0]["return"].flag() && !v[1]["return"].flag()).count() as i64;
    Ok(Camp { party, posts, ready: missions_done(&bridge.ui()?) })
}

/// How uneven the ground is over which these heights were measured; none where some of it is not known.
fn uneven(heights: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = heights.iter().copied().collect::<Option<_>>()?;
    let (least, most) = known.iter().fold((f64::MAX, f64::MIN), |(least, most), z| (least.min(*z), most.max(*z)));
    Some(most - least)
}

/// A clearing for the camp: the nearest level place without trees and rocks that a way leads to.
fn clearing(bridge: &Bridge, me: &Me) -> Result<Option<Place>, BridgeError> {
    let around = |at: Place, far: f64, n: u32| {
        (0..n).map(move |i| {
            let (sin, cos) = (f64::from(i) * 360.0 / f64::from(n)).to_radians().sin_cos();
            Place { x: at.x + cos * far, y: at.y + sin * far, z: at.z }
        })
    };
    let spots: Vec<Place> = std::iter::once(me.at).chain([700.0, 1400.0, 2200.0, 3200.0, 4500.0].into_iter().flat_map(|far| around(me.at, far, 14))).collect();
    let heights = super::walk::ground(bridge, me, &spots.iter().flat_map(|at| std::iter::once(*at).chain(around(*at, LEVEL.0, 8))).collect::<Vec<_>>())?;
    let blocks: Vec<Place> = super::gather::about(bridge, me.at, 5200.0)?.into_iter().filter(|f| f.how == super::gather::How::Strike).map(|f| f.at).collect();
    let mut fit: Vec<Place> = Vec::new();
    for (at, heights) in spots.iter().zip(heights.chunks(9)) {
        if uneven(heights).is_some_and(|most| most < LEVEL.1) && blocks.iter().all(|b| b.flat(*at) > LEVEL.0 * 1.3) {
            fit.push(Place { z: heights[0].unwrap_or(at.z), ..*at });
        }
    }
    for at in fit {
        if me.at.far(at) < 300.0 || super::walk::reaches(bridge, me, at)? {
            return Ok(Some(at));
        }
    }
    Ok(None)
}

/// The nearest place about the camp from which a building goes up clear of the others: where the character is, if that
/// will do.
fn roomy(at: Place, camp: Place, all: &[Building]) -> Place {
    let clear = |p: &Place| all.iter().all(|b| b.at.flat(*p) > ROOM);
    let ring = (0..36).map(|i| {
        let (sin, cos) = (f64::from(i % 12) * 30.0).to_radians().sin_cos();
        let far = ROOM * f64::from(i / 12 + 2) * 0.75;
        Place { x: camp.x + cos * far, y: camp.y + sin * far, z: camp.z }
    });
    let near = at.flat(camp) < ROOM * 3.0;
    std::iter::once(at).filter(|_| near).chain(ring).filter(clear).min_by(|a, b| at.flat(*a).total_cmp(&at.flat(*b))).unwrap_or(at)
}

/// Asks until there is an answer, for at most `most`.
fn until<T>(most: Duration, mut answer: impl FnMut() -> Result<Option<T>, BridgeError>) -> Result<Option<T>, BridgeError> {
    let since = std::time::Instant::now();
    while since.elapsed() < most {
        if let Some(found) = answer()? {
            return Ok(Some(found));
        }
        pause(60);
    }
    Ok(None)
}

impl Player {
    /// Walks up to a building until the game offers to use it: whether the character is at it.
    fn at_it(&mut self, me: &Me, at: &Building) -> Result<bool, BridgeError> {
        let look = Input::Look([me.at.yaw(at.at), -20.0]);
        if me.at.flat(at.at) <= AT_IT {
            if self.bridge.shown(RECIPES)?.is_some() {
                self.close()?;
            }
            // (Of two next to each other the key goes to one: it has to be this one.)
            let offered = self.bridge.get("first:PalPlayerCharacter", &["InteractComponent.TargetInteractiveObject"])?;
            let whose = reference(&offered[0]).map(|id| self.bridge.call(&id, "GetOwner", Value::Null)).transpose().unwrap_or_default();
            if whose.is_some_and(|v| reference(&v["return"]).as_deref() == Some(at.id.as_str())) {
                self.walker.stop(&self.bridge)?;
                self.bridge.input(&[look])?;
                return Ok(true);
            }
        }
        // (Up against it at the last: what is offered depends on its shape and its side.)
        if self.walker.to(&self.bridge, me, at.at, 40.0)? != super::walk::Progress::Walking {
            self.put_aside(&at.id, "it cannot be got to");
        }
        Ok(false)
    }

    /// Works on a building until it is up, or at a bench until what it makes is made, and takes that.
    pub(super) fn work(&mut self, me: &Me, at: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, at)? {
            return Ok(Step::Acted);
        }
        if at.done && at.making == Making::Made {
            self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
            pause(500);
        } else {
            // (Held anew before it runs out, so that the work goes on without a gap.)
            self.bridge.input(&[Input::Hold("F", 1500)])?;
            pause(900);
        }
        self.tried(&at.id, 45, "nothing comes of the work");
        Ok(Step::Acted)
    }

    /// Sends the first Pal that goes with the character to work at the camp, in the Palbox's window.
    pub(super) fn station(&mut self, me: &Me, palbox: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, palbox)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let list = until(Duration::from_secs(3), || bridge.shown(BOX))?;
        let slot = match party(&bridge)? {
            Some(holder) => bridge.call(&holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": 0 }))?["return"].take(),
            None => Value::Null,
        };
        if let (Some(list), Some(slot)) = (list, reference(&slot)) {
            pause(500);
            self.bridge.call(&list, "TryMoveToBaseCamp", json!({ "MoveSlot": slot }))?;
            log_info!(LOG, "a Pal is sent to work at the camp");
            pause(700);
        }
        self.close()?;
        self.camp.1 = None;
        self.tried("Station", 3, "no Pal goes to work");
        Ok(Step::Acted)
    }

    /// Raises the camp's level, in the window its Palbox opens for it.
    pub(super) fn upgrade(&mut self, me: &Me, palbox: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, palbox)? {
            return Ok(Step::Acted);
        }
        self.bridge.input(&[Input::Stop, Input::Tap("V")])?;
        pause(1500);
        let ui = self.bridge.ui()?;
        for text in ["Upgrade", "Base Upgrade", "Level Up"] {
            if super::menus::press(&self.bridge, &ui, text)? {
                log_info!(LOG, "raising the camp's level ({text})");
                pause(1500);
                break;
            }
        }
        self.close()?;
        self.camp.1 = None;
        self.tried("Upgrade", 3, "the camp's level does not rise");
        Ok(Step::Acted)
    }

    /// Has a bench make `n` of an item.
    pub(super) fn make(&mut self, me: &Me, what: &'static str, n: i64, bench: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, bench)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        pause(250);
        let mut recipes = bridge.shown(RECIPES)?;
        if recipes.is_none() {
            self.bridge.input(&[Input::Tap("F")])?;
            recipes = until(Duration::from_secs(2), || bridge.shown(RECIPES))?;
            pause(300);
        }
        let Some(recipes) = recipes else {
            self.tried(what, 4, "the bench's recipes do not come up");
            return Ok(Step::Acted);
        };
        let model = reference(&self.bridge.get(&recipes, &["Convert Item Model"])?[0]).unwrap_or_default();
        let choice = reference(&self.bridge.get(&model, &["ProductSettingModel"])?[0]).unwrap_or_default();
        self.bridge.call(&choice, "SelectRecipe", json!({ "RecipeID": what }))?;
        self.bridge.call(&choice, "SetProductNumByInput", json!({ "InputNum": n }))?;
        let can = self.bridge.call(&model, "CanStartProduction", Value::Null)?["return"].s().to_string();
        if can == "Enable" {
            self.bridge.call(&recipes, "StartProduce", Value::Null)?;
            log_info!(LOG, "making {n} {what}");
            pause(500);
        } else {
            self.put_aside(what, &format!("the bench says {can}"));
        }
        self.close()?;
        Ok(Step::Acted)
    }

    /// Closes whatever menu is open, with the key for it.
    pub(super) fn close(&mut self) -> Result<(), BridgeError> {
        for _ in 0..4 {
            let open = self.bridge.raw(&json!([{ "find": { "class": "PalUserWidgetStackableUI", "ask": ["IsActivated"] } }]))?;
            let open = open.first().is_some_and(|all| all.list().iter().any(|w| w["ask"][0].flag() && !w["class"].s().contains("InputListener")));
            if !open && !self.placing()? {
                break;
            }
            self.bridge.input(&[Input::Tap("Escape")])?;
            pause(500);
        }
        Ok(())
    }

    /// Whether something is being placed.
    fn placing(&self) -> Result<bool, BridgeError> {
        let builder = reference(&self.bridge.get("first:PalPlayerCharacter", &["BuilderComponent"])?[0]).unwrap_or_default();
        Ok(self.bridge.call(&builder, "IsInBuildingMode", Value::Null).is_ok_and(|v| v["return"].flag()))
    }

    /// Puts up a building where there is room: goes where nothing stands too near, chooses it in the build menu, turns
    /// until it fits, and places it.
    pub(super) fn build(&mut self, me: &Me, what: &'static str, all: &[Building]) -> Result<Step, BridgeError> {
        // (The Palbox makes the camp: it takes a clearing. The rest goes up about it.)
        if what == PALBOX && self.site.is_none() {
            self.site = clearing(&self.bridge, me)?;
            log_debug!(LOG, "a clearing for the camp: {:?}", self.site.map(|at| format!("{:.0} m away", me.at.far(at) / 100.0)));
        }
        let place = self.site.filter(|_| what == PALBOX).unwrap_or_else(|| roomy(me.at, self.memory.camp.unwrap_or(me.at), all));
        if me.at.flat(place) > 150.0 {
            match self.walker.to(&self.bridge, me, place, 120.0)? {
                super::walk::Progress::Walking => return Ok(Step::Acted),
                super::walk::Progress::There => {}
                super::walk::Progress::Stuck => log_debug!(LOG, "no way to a roomy place: building here"),
            }
        }
        self.walker.stop(&self.bridge)?;
        let before = buildings(&self.bridge, me.at, 2000.0)?.len();
        let tab = self.lore.costs.get(what).map(|c| c.tab.clone()).unwrap_or_default();
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Tap("B")])?;
        let Some(menu) = until(Duration::from_secs(3), || bridge.shown(MENU))? else {
            self.close()?;
            self.tried(what, 3, "the build menu does not come up");
            return Ok(Step::Acted);
        };
        pause(500);
        self.bridge.call(&menu, "SelectCategoryByTypeA", json!({ "TypeA": tab }))?;
        pause(400);
        let entry = reference(&self.bridge.call(&menu, "GetWidgetByBuildObjectId", json!({ "BuildObjectId": what }))?["Widget"]).unwrap_or_default();
        let button = reference(&self.bridge.get(&entry, &["WBP_PalInvisibleButton"])?[0]);
        let Some(button) = button else {
            self.close()?;
            self.put_aside(what, "it is not in the build menu");
            return Ok(Step::Acted);
        };
        self.bridge.call(&button, "HandleButtonClicked", Value::Null)?;
        let builder = me.builder.clone();
        until(Duration::from_secs(2), || Ok(bridge.call(&builder, "IsInBuildingMode", Value::Null)?["return"].flag().then_some(())))?;
        let mut reasons: Vec<String> = Vec::new();
        for turn in 0..10 {
            // (By turns nearer and further.)
            self.bridge.input(&[Input::Look([36.0 * f64::from(turn), if turn % 2 == 0 { -22.0 } else { -34.0 }])])?;
            pause(450);
            let told = self.bridge.call(&builder, "IsEnableBuild", Value::Null)?["return"].s().to_string();
            if told != "Success" {
                if !reasons.contains(&told) {
                    reasons.push(told);
                }
                continue;
            }
            self.bridge.input(&[Input::Tap("LeftMouseButton")])?;
            pause(700);
            if buildings(&self.bridge, me.at, 2000.0)?.len() > before {
                log_info!(LOG, "placed a {what}");
                if what == PALBOX {
                    self.memory.camp = Some(me.at);
                    self.memory.save();
                }
                self.close()?;
                return Ok(Step::Acted);
            }
        }
        self.close()?;
        self.site = None;
        // (Somewhere else there is: it is tried again as soon as something else has led the character on.)
        self.put_aside(what, &format!("it cannot stand here: {}", reasons.join(", ")));
        self.aside.insert(what.to_string(), Instant::now() + ELSEWHERE);
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camp_s_missions_are_read_off_the_screen() {
        let screen = |texts: &[&str]| crate::bridge::model::widgets(&json!(texts.iter().map(|t| json!({"ref": "1.1.1", "kind": "text", "text": t})).collect::<Vec<_>>()));
        assert!(!missions_done(&screen(&["1/1", MISSIONS, "Build Wooden Chest.(0/1)", "Build Primitive Workbench.(1/1)", "0"])));
        assert!(missions_done(&screen(&[MISSIONS, "Build Wooden Chest.(1/1)", "Deploy a work Pal to the base.(3/2)", "0", "x (0/1)"])));
        assert!(!missions_done(&screen(&[MISSIONS, "0"])) && !missions_done(&screen(&["Build.(1/1)"])));
    }

    #[test]
    fn buildings_are_put_up_clear_of_each_other() {
        let camp = Place::default();
        let at = |x: f64, y: f64| Building { at: Place { x, y, z: 0.0 }, ..Building::default() };
        assert_eq!(roomy(camp, camp, &[]), camp);
        let all = [at(300.0, 0.0), at(0.0, 300.0)];
        let place = roomy(camp, camp, &all);
        assert!(all.iter().all(|b| b.at.flat(place) > ROOM) && place.flat(camp) < ROOM * 2.0, "{place:?}");
        let away = Place { x: 9000.0, y: 0.0, z: 0.0 };
        assert!(roomy(away, camp, &all).flat(camp) < ROOM * 3.1, "it goes up at the camp");
    }

    #[test]
    fn a_clearing_is_level_and_known_all_over() {
        assert_eq!(uneven(&[Some(10.0), Some(60.0), Some(25.0)]), Some(50.0));
        assert_eq!(uneven(&[Some(10.0), None]), None);
    }
}
