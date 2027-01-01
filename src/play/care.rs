//! Looking after what goes with the character: its Pals, which hunger as it does, its tools, which wear out, and its
//! pack, which gets too heavy. All as a player does it: with food from the pack, at a repair bench, and at a chest.

use std::time::Duration;

use serde_json::{json, Value};

use super::camp::{palbox::PARTY, Building, MENU};
use super::senses::{Bag, Me};
use super::{soon, until, Player, Step, CHEST};
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.care");

/// What hands the game what is done with the pack, as its window does.
const PACK: &str = "first:PalNetworkItemComponent";
/// By how much the load must have gone down for it to have helped, as a share of what can be carried.
const LIGHTER: f64 = 0.02;
/// The share of a full stomach under which a Pal is fed.
const HUNGRY: f64 = 0.5;
/// The window of a repair bench, by the class the game's own code has for it.
const REPAIRS: &str = "PalUIRepairItemBase";
/// How long the bench may take to open its window.
const OPENS: Duration = Duration::from_secs(3);

/// The numbers of each Pal that goes with the character.
fn pals(bridge: &Bridge, holder: &str) -> Result<Vec<String>, BridgeError> {
    /// What each of these answers to a function without arguments, when that is an object.
    fn each(bridge: &Bridge, of: &[String], function: &str) -> Result<Vec<String>, BridgeError> {
        Ok(bridge.ask(&of.iter().map(|id| Ask::call(id, function, Value::Null)).collect::<Vec<_>>())?.iter().filter_map(|v| reference(&v["return"])).collect())
    }
    let slots = bridge.ask(&(0..PARTY).map(|i| Ask::call(holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect::<Vec<_>>())?;
    let slots: Vec<String> = slots.iter().filter_map(|v| reference(&v["return"])).collect();
    each(bridge, &each(bridge, &slots, "GetHandle")?, "TryGetIndividualParameter")
}

/// The hungriest of the Pals that go with the character, by its numbers, none while all have eaten; and the first of them.
pub fn hungry(bridge: &Bridge, holder: &str) -> Result<(Option<String>, Option<String>), BridgeError> {
    let pals = pals(bridge, holder)?;
    let food = bridge.ask(&pals.iter().map(|id| Ask::get(id, &["SaveParameter.FullStomach", "SaveParameter.MaxFullStomach"])).collect::<Vec<_>>())?;
    let full = food.iter().map(|v| v[0].float() / v[1].float().max(1.0));
    let first = pals.first().cloned();
    Ok((pals.into_iter().zip(full).filter(|(_, full)| *full < HUNGRY).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(id, _)| id), first))
}

/// A number for a request that is like no other before it.
fn request() -> Value {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    json!({ "A": now.as_secs() as i32, "B": now.subsec_nanos() as i32, "C": std::process::id() as i32, "D": 1 })
}

impl Player {
    /// The places in the pack, and how many of each, as the game's requests want them.
    fn places(&self, all: &[(String, i64)]) -> Result<Vec<Value>, BridgeError> {
        let ids = self.bridge.ask(&all.iter().map(|(slot, _)| Ask::call(slot, "GetSlotId", Value::Null)).collect::<Vec<_>>())?;
        Ok(ids.iter().zip(all).filter(|(v, _)| !v["return"].is_null()).map(|(v, (_, n))| json!({ "SlotId": v["return"], "Num": n })).collect())
    }

    /// Looks at what it has newly learnt to make and to build, as opening the menus and passing over each does: until then the game has
    /// a "new" flashing at the bottom of the screen.
    pub(super) fn look_at_new(&mut self) -> Result<(), BridgeError> {
        let told = self.bridge.get("first:PalPlayerCharacter", &["PlayerState.LocalRecordData", "PlayerState.TechnologyData"])?;
        let (Some(record), Some(technology)) = (reference(&told[0]), reference(&told[1])) else { return Ok(()) };
        let marks = self.bridge.get(&record, &["Local_NewUnlockedBuilds", "Local_NewUnlockedTechs"])?;
        let new = |marks: &Value| -> Vec<String> { marks.list().iter().filter(|v| v[1].int_or(1) == 0 || v[1] == json!(false)).map(|v| v[0].s().to_string()).collect() };
        // (Those it has not learnt yet are in the list as well.)
        let (builds, techs) = (new(&marks[0]), new(&marks[1]).into_iter().filter(|name| self.lore.known.contains(name)).collect::<Vec<_>>());
        if builds.is_empty() && techs.is_empty() || self.near.0.iter().any(|o| o.fights) {
            return Ok(());
        }
        log_info!(LOG, "looking at what is new: to build {}; learnt {}", builds.join(", "), techs.join(", "));
        let builds = builds.iter().map(|name| Ask::call(&technology, "CheckNewUnlockedFlag_Radial", json!({ "BuildName": name })));
        let techs = techs.iter().map(|name| Ask::call(&technology, "RemoveNewUnlockedFlag", json!({ "technologyName": name })));
        self.bridge.ask(&builds.chain(techs).collect::<Vec<_>>())?;
        // (The flashing ends as the build menu opens with nothing new in it.)
        for opens in [true, false] {
            self.bridge.input(&[Input::Tap("B")])?;
            soon(700, || Ok(self.bridge.shown(MENU)?.is_some() == opens))?;
        }
        self.close()
    }

    /// Throws away what the character has too much of, as dragging it to the bin in the pack does.
    pub(super) fn shed(&mut self, me: &Me, all: &[(String, i64)]) -> Result<Step, BridgeError> {
        for place in self.places(all)? {
            self.bridge.call(PACK, "RequestDispose_ToServer", json!({ "RequestId": request(), "SlotInfo": place }))?;
        }
        soon(400, || Ok(Me::look(&self.bridge)?.is_none_or(|now| now.load < me.load - LIGHTER)))?;
        let now = Me::look(&self.bridge)?.map_or(me.load, |now| now.load);
        log_info!(LOG, "threw away what was too much: the load is {:.0}%, it was {:.0}%", now * 100.0, me.load * 100.0);
        if now > me.load - LIGHTER {
            self.tried("Shed", 2, "that is all there is to throw away");
        }
        Ok(Step::Acted)
    }

    /// Puts what the character has too much of into a chest.
    pub(super) fn store(&mut self, me: &Me, chest: &Building, all: &[(String, i64)]) -> Result<Step, BridgeError> {
        if !self.at_it(me, chest)? {
            return Ok(Step::Acted);
        }
        let room = |player: &Player| Ok::<_, BridgeError>(Bag::look(&player.bridge, me)?.free.unwrap_or(0));
        let had = room(self)?;
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        soon(900, || Ok(self.bridge.shown(CHEST)?.is_some()))?;
        let concrete = reference(&self.bridge.get(&chest.id, &["MapObjectModel.ConcreteModel"])?[0]).unwrap_or_default();
        let module = reference(&self.bridge.call(&concrete, "GetItemContainerModule", Value::Null)?["return"]).unwrap_or_default();
        let container = reference(&self.bridge.call(&module, "GetContainer", Value::Null)?["return"]).unwrap_or_default();
        let mut told = self.bridge.get(&container, &["ID", "ItemSlotArray"])?;
        let (to, places) = (told[0].take(), told[1].list().iter().filter_map(reference).collect::<Vec<_>>());
        // (The game moves all of it or nothing: what is one too many for the places in there keeps all the rest out as well.)
        let filled = self.bridge.ask(&places.iter().map(|id| Ask::get(id, &["StackCount"])).collect::<Vec<_>>())?;
        let fits = filled.iter().filter(|count| count[0].int() == 0).count();
        let all = &all[..all.len().min(fits)];
        if !all.is_empty() {
            self.bridge.call(PACK, "RequestMoveToContainer_ToServer", json!({ "RequestId": request(), "ToContainerId": to, "Froms": self.places(all)? }))?;
        }
        if !all.is_empty() {
            soon(600, || Ok(room(self)? > had))?;
        }
        self.close()?;
        let (now, free) = (Me::look(&self.bridge)?.map_or(me.load, |now| now.load), room(self)?);
        log_info!(LOG, "put things into the chest: the load is {:.0}%, it was {:.0}%; {free} places are free, {had} were", now * 100.0, me.load * 100.0);
        // (What is light takes up a place as well.)
        if now > me.load - LIGHTER && free <= had {
            self.put_aside(&chest.id, "the chest takes no more");
        }
        self.weighed = None;
        Ok(Step::Acted)
    }

    /// Gives a Pal something to eat, as choosing it in the pack and then the Pal does.
    pub(super) fn feed(&mut self, slot: &str, pal: &str) -> Result<Step, BridgeError> {
        let told = self.bridge.get(pal, &["IndividualId", "SaveParameter.CharacterID", "SaveParameter.FullStomach"])?;
        self.bridge.call(slot, "RequestUseToCharacter", json!({ "TargetCharacterID": told[0], "UseNum": 1 }))?;
        let full = || Ok::<_, BridgeError>(self.bridge.get(pal, &["SaveParameter.FullStomach"])?[0].float());
        soon(300, || Ok(full()? > told[2].float()))?;
        let now = full()?;
        log_info!(LOG, "fed the {}: {:.0} before, {now:.0} now", told[1].s(), told[2].float());
        self.camp.1 = None;
        if now > told[2].float() {
            self.tries.remove("Feed");
        } else {
            self.tried("Feed", 3, "it does not eat");
        }
        Ok(Step::Waited)
    }

    /// Uses up an item, as choosing it in the pack does: on the character, or on a Pal (its numbers).
    pub(super) fn use_up(&mut self, me: &Me, slot: &str, item: &str, pal: Option<&str>) -> Result<Step, BridgeError> {
        let who = self.bridge.get(pal.unwrap_or(&me.parameter), &["IndividualId"])?[0].take();
        let count = |player: &Player| Ok::<_, BridgeError>(Bag::look(&player.bridge, me)?.count(item));
        let before = count(self)?;
        self.bridge.call(slot, "RequestUseToCharacter", json!({ "TargetCharacterID": who, "UseNum": 1 }))?;
        soon(400, || Ok(count(self)? < before))?;
        let left = count(self)?;
        log_info!(LOG, "used a {item}: {left} left of {before}");
        if left < before {
            self.tries.remove(item);
        } else {
            self.tried(item, 2, "it cannot be used");
        }
        self.weighed = None;
        Ok(Step::Acted)
    }

    /// Has everything worn that the character carries repaired at a repair bench.
    pub(super) fn repair(&mut self, me: &Me, bench: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, bench)? {
            return Ok(Step::Acted);
        }
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let Some(window) = until(OPENS, || self.bridge.shown(REPAIRS))? else {
            self.close()?;
            self.tried("Repair", 3, "the repair bench does not open");
            return Ok(Step::Acted);
        };
        let worn = until(Duration::from_millis(500), || {
            let worn = self.bridge.call(&window, "CollectRepairableSlot", Value::Null)?["OutRepairableSlots"].take();
            Ok((!worn.list().is_empty()).then_some(worn))
        })?;
        let worn = worn.unwrap_or_default();
        // (Each by itself: for one of them there may be no cloth, and the rest need not wait for that.)
        let (mut done, mut lacks) = (0, Vec::new());
        for slot in worn.list() {
            let one = json!({ "TargetItemSlotArray": [slot] });
            let told = self.bridge.call(&window, "CollectRepairInfo", one.clone())?;
            if told["OutCanRepair"].flag() {
                self.bridge.call(&window, "RequestRepair", one.clone())?;
                done += 1;
                // (Each takes from the same cloth: what the next one may have is known once this one is done.)
                soon(500, || Ok(!self.bridge.call(&window, "CollectRepairInfo", one.clone())?["OutCanRepair"].flag()))?;
            } else {
                lacks.extend(told["OutRequiredMaterials"].list().iter().map(|need| (need["StaticItemId"].s().to_string(), need["Num"].int())));
            }
        }
        log_info!(LOG, "repaired {done} of {} things{}", worn.list().len(), if lacks.is_empty() { String::new() } else { format!("; the others take {lacks:?}") });
        if lacks.is_empty() {
            self.tries.remove("Repair");
        }
        self.lacks = lacks;
        self.tried("Repair", 4, "it is not all repaired");
        self.close()?;
        Ok(Step::Acted)
    }
}
