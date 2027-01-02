//! Looking after what goes with the character: its Pals, which hunger as it does, its tools, which wear out, and its
//! pack, which gets too heavy. All as a player does it: with food from the pack, at a repair bench, and at a chest.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::camp::{palbox::PARTY, Building, MENU};
use super::goals::{self, pack, raise::BASE};
use super::senses::{Bag, Me};
use super::{beat, soon, until, Player, Step, CHEST};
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

/// How many things a chest has to take for the walk to it, or how much lighter the character has to get by that, as a share of what it can
/// carry.
const WORTH: (usize, f64) = (4, 0.05);
/// How long what a chest held when it was looked into from afar is taken to be so.
const LOOKED: Duration = Duration::from_secs(20);
/// How many of each thing are taken back out of a chest: that much ore is a third of what it can carry.
const ARMFUL: i64 = 24;
/// For how long what a Pal was given is left to work before it gets more.
const WORKS: Duration = Duration::from_secs(40);
/// For how long a chest that was emptied is left alone.
const EMPTY: Duration = Duration::from_secs(3600);
/// How far from one chest another stands that will do as well.
const ABOUT: f64 = 8000.0;

/// Which of these items go into a chest where those `lies` already, with so many `empty` places: more of the same is put with what
/// there is, and only something else takes up a place.
fn goes_in(items: &[String], lies: &[String], mut empty: usize) -> Vec<bool> {
    let mut lies = lies.to_vec();
    let fits = |item: &String| {
        if lies.contains(item) {
            return true;
        }
        let place = empty > 0;
        if place {
            empty -= 1;
            lies.push(item.clone());
        }
        place
    };
    items.iter().map(fits).collect()
}

/// What the game shows over the world, and the light in it that flashes while there is something new to build.
const FLASH: (&str, &str) = ("WBP_PlayerUI_C", "Highlight_ConstructionMenu_Loop");
/// A place in a chest: which it is, what lies there, and how many.
type Lies = (String, String, i64);

/// The places of a chest with remedies in them, and how many there are in each.
fn remedies(places: &[Lies]) -> Vec<(String, i64)> {
    places.iter().filter(|(_, item, n)| *n > 0 && item.starts_with(goals::REMEDY)).map(|(id, _, n)| (id.clone(), *n)).collect()
}

/// The places of a chest with what it takes along to eat, and how many are taken out of each for it to `want` no more.
fn provisions(places: &[Lies], mut want: i64) -> Vec<(String, i64)> {
    let food = places.iter().filter(|(_, item, n)| *n > 0 && item.eq_ignore_ascii_case(pack::PROVISIONS.0));
    let taken = food.map(|(id, _, n)| {
        let some = (*n).min(want.max(0));
        want -= some;
        (id.clone(), some)
    });
    taken.filter(|(_, n)| *n > 0).collect()
}

/// Which places of a chest are emptied, and how much is taken of each: what things are made of, and not more of each than it can carry.
fn of_use(places: &[Lies]) -> Vec<(String, i64)> {
    let of = |item: &str| goals::materials().iter().any(|what| what.eq_ignore_ascii_case(item));
    places.iter().filter(|(_, item, n)| *n > 0 && of(item)).map(|(id, _, n)| (id.clone(), (*n).min(ARMFUL))).collect()
}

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
    /// Jumps and opens its glider at the top of that, as a mission wants to see it done once.
    pub(super) fn glide(&mut self) -> Result<Step, BridgeError> {
        let bridge = self.bridge.clone();
        let is = |how: fn(&Me) -> bool| Ok::<_, BridgeError>(Me::look(&bridge)?.is_some_and(|me| how(&me)));
        self.bridge.input(&[Input::Stop, Input::Tap("SpaceBar")])?;
        if soon(600, || is(|me| me.falling))? {
            beat(250);
            self.bridge.input(&[Input::Tap("SpaceBar")])?;
            soon(600, || is(|me| me.gliding))?;
        }
        soon(1500, || is(|me| !me.falling && !me.gliding))?;
        self.tried("Glide", 5, "the glider does not open");
        Ok(Step::Acted)
    }

    /// The places in the pack, and how many of each, as the game's requests want them.
    fn places(&self, all: &[(String, i64)]) -> Result<Vec<Value>, BridgeError> {
        let ids = self.bridge.ask(&all.iter().map(|(slot, _)| Ask::call(slot, "GetSlotId", Value::Null)).collect::<Vec<_>>())?;
        Ok(ids.iter().zip(all).filter(|(v, _)| !v["return"].is_null()).map(|(v, (_, n))| json!({ "SlotId": v["return"], "Num": n })).collect())
    }

    /// Whether the word "new" flashes at the bottom of the screen, by where the build menu is offered. (It may go on when nothing is marked
    /// as new any more: only the menu itself, opened, puts an end to it.)
    fn flashes(&self) -> Result<bool, BridgeError> {
        let Some(screen) = self.bridge.find(FLASH.0, &[FLASH.1], None)?.into_iter().next() else { return Ok(false) };
        let Some(light) = reference(screen.value(0)) else { return Ok(false) };
        Ok(self.bridge.call(&screen.id, "IsAnimationPlaying", json!({ "InAnimation": light }))?["return"].flag())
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
        let nothing = builds.is_empty() && techs.is_empty() && !self.flashes()?;
        if nothing || self.near.0.iter().any(|o| o.fights) {
            self.unseen &= !nothing;
            return Ok(());
        }
        self.unseen = false;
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

    /// Puts what is in one place of the pack to use instead of what is in another, as dragging the one onto the other does.
    pub(super) fn wear(&mut self, new: &str, old: &str, item: &str) -> Result<Step, BridgeError> {
        let ids = self.bridge.ask(&[new, old].map(|slot| Ask::call(slot, "GetSlotId", Value::Null)))?;
        self.bridge.call(PACK, "RequestSwap_ToServer", json!({ "RequestId": request(), "SlotA": ids[0]["return"], "SlotB": ids[1]["return"] }))?;
        let there = soon(500, || Ok(self.bridge.get(old, &["ItemId.StaticId"])?[0].s() == item))?;
        log_info!(LOG, "{} the {item}", if there { "has put to use" } else { "could not put to use" });
        if !there {
            self.tried("Wear", 3, "the two do not change places");
        }
        // (What it strikes with is another now.)
        (self.arms.1, self.weighed) = (None, None);
        Ok(Step::Acted)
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

    /// What a chest is called where things are moved, and each of its places: which that is, what lies there, and how many.
    fn places_of(&self, chest: &Building) -> Result<(Value, Vec<Lies>), BridgeError> {
        let concrete = reference(&self.bridge.get(&chest.id, &["MapObjectModel.ConcreteModel"])?[0]).unwrap_or_default();
        let module = reference(&self.bridge.call(&concrete, "GetItemContainerModule", Value::Null)?["return"]).unwrap_or_default();
        let container = reference(&self.bridge.call(&module, "GetContainer", Value::Null)?["return"]).unwrap_or_default();
        let mut told = self.bridge.get(&container, &["ID", "ItemSlotArray"])?;
        let (to, places) = (told[0].take(), told[1].list().iter().filter_map(reference).collect::<Vec<_>>());
        let filled = self.bridge.ask(&places.iter().map(|id| Ask::get(id, &["ItemId.StaticId", "StackCount"])).collect::<Vec<_>>())?;
        Ok((to, places.into_iter().zip(filled).map(|(id, slot)| (id, slot[0].s().to_string(), slot[1].int())).collect()))
    }

    /// What a chest holds: what it is called where things are moved, what lies in it, and how many of its places are empty.
    fn holds(&self, chest: &Building) -> Result<(Value, Vec<String>, usize), BridgeError> {
        let (to, places) = self.places_of(chest)?;
        let (filled, empty): (Vec<_>, Vec<_>) = places.into_iter().partition(|(.., n)| *n > 0);
        Ok((to, filled.into_iter().map(|(_, item, _)| item).collect(), empty.len()))
    }

    /// Puts so many of what is in these places of the pack into a building that holds things, as dragging them there does.
    pub(super) fn put_into(&self, at: &Building, all: &[(String, i64)]) -> Result<(), BridgeError> {
        let to = self.places_of(at)?.0;
        self.bridge.call(PACK, "RequestMoveToContainer_ToServer", json!({ "RequestId": request(), "ToContainerId": to, "Froms": self.places(all)? })).map(|_| ())
    }

    /// Takes what things are made of back out of a chest; out of one of the base's, from which they are made as well, only
    /// remedies and something to eat.
    pub(super) fn regain(&mut self, me: &Me, chest: &Building) -> Result<Step, BridgeError> {
        let (base, none) = (self.memory.camp.is_some_and(|camp| camp.flat(chest.at) < BASE), [pack::no_remedy(&chest.id), pack::no_food(&chest.id)]);
        let want = if base { pack::PROVISIONS.1 - Bag::look(&self.bridge, me)?.count(pack::PROVISIONS.0) } else { 0 };
        let some = |places: &[Lies]| [remedies(places), provisions(places, want)].concat();
        // (What lies in it is told from afar.)
        if base && some(&self.places_of(chest)?.1).is_empty() {
            none.iter().for_each(|one| self.put_aside(one, "there is nothing in it to take along"));
            return Ok(Step::Acted);
        }
        if !base && of_use(&self.places_of(chest)?.1).is_empty() {
            self.put_aside_for(&chest.id, "there is nothing of use in it", EMPTY);
            return Ok(Step::Acted);
        }
        if !self.at_it(me, chest)? {
            return Ok(Step::Acted);
        }
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        soon(900, || Ok(self.bridge.shown(CHEST)?.is_some()))?;
        let places = self.places_of(chest)?.1;
        let all = if base { some(&places) } else { of_use(&places) };
        let own = reference(&self.bridge.call(&me.pack, "TryGetContainerFromInventoryType", json!({ "inventoryType": "Common" }))?["OutContainer"]).unwrap_or_default();
        let to = self.bridge.get(&own, &["ID"])?[0].take();
        if !all.is_empty() {
            self.bridge.call(PACK, "RequestMoveToContainer_ToServer", json!({ "RequestId": request(), "ToContainerId": to, "Froms": self.places(&all)? }))?;
            soon(600, || Ok(Me::look(&self.bridge)?.is_some_and(|now| now.load > me.load)))?;
        }
        self.close()?;
        let now = Me::look(&self.bridge)?.map_or(me.load, |now| now.load);
        log_info!(LOG, "took {} things of use out of the chest: the load is {:.0}%, it was {:.0}%", all.len(), now * 100.0, me.load * 100.0);
        if base {
            none.iter().for_each(|one| self.put_aside(one, "what it takes along was taken out of it"));
        } else {
            self.put_aside_for(&chest.id, "what is of use was taken out of it", EMPTY);
        }
        self.weighed = None;
        Ok(Step::Acted)
    }

    /// Those of these places of the pack that go into a chest where this `lies` already, with so many `empty` places.
    fn fitting(&self, all: &[(String, i64)], lies: &[String], empty: usize) -> Result<Vec<(String, i64)>, BridgeError> {
        let told = self.bridge.ask(&all.iter().map(|(slot, _)| Ask::get(slot, &["ItemId.StaticId"])).collect::<Vec<_>>())?;
        let fits = goes_in(&told.iter().map(|v| v[0].s().to_string()).collect::<Vec<_>>(), lies, empty);
        Ok(all.iter().zip(fits).filter(|(_, fits)| *fits).map(|(one, _)| one.clone()).collect())
    }

    /// How much so many of what lies in these places of the pack weigh, as a share of what it can carry.
    fn weight(&self, me: &Me, all: &[(String, i64)]) -> Result<f64, BridgeError> {
        let told = self.bridge.ask(&all.iter().map(|(slot, _)| Ask::get(slot, &["ItemId.StaticId"])).collect::<Vec<_>>())?;
        let each = |v: &Value| self.lore.weighs.get(v[0].s()).copied().unwrap_or(0.0);
        Ok(told.iter().zip(all).map(|(v, (_, n))| each(v) * *n as f64).sum::<f64>() / me.bears.max(1.0))
    }

    /// Puts what the character has too much of into a chest. (It is looked first which of those thereabouts takes the most of it: to find
    /// one full costs the walk there.)
    pub(super) fn store(&mut self, me: &Me, chest: &Building, all: &[(String, i64)], buildings: &[Building]) -> Result<Step, BridgeError> {
        if self.peeked.as_ref().is_none_or(|(id, at)| *id != chest.id || at.elapsed() > LOOKED) {
            let near = buildings
                .iter()
                .filter(|b| b.what.starts_with(pack::CHEST) && b.done && b.at.flat(chest.at) < ABOUT && self.memory.camp.is_none_or(|camp| camp.flat(b.at) < BASE) && !self.aside.contains_key(&b.id));
            let mut takes: Vec<(String, usize)> = Vec::new();
            let mut lighter: f64 = 0.0;
            for one in near {
                let (_, lies, empty) = self.holds(one)?;
                let fits = self.fitting(all, &lies, empty)?;
                lighter = lighter.max(self.weight(me, &fits)?);
                takes.push((one.id.clone(), fits.len()));
            }
            // (The nearest comes first among those that take as much.)
            let most = takes.iter().map(|(_, n)| *n).max().unwrap_or(0);
            // (For a thing or two of many it does not walk there, and back: with the chests all but full another is put up.)
            if most < all.len().min(WORTH.0) && lighter < WORTH.1 {
                for (id, _) in &takes {
                    self.put_aside(id, "the chests are all but full");
                }
                self.weighed = None;
                return Ok(Step::Acted);
            }
            for (id, _) in takes.iter().filter(|(_, n)| *n == 0) {
                self.put_aside(id, "the chest takes none of it");
            }
            for (id, _) in takes.iter().filter(|(_, n)| (1..most).contains(n)) {
                self.put_aside_for(id, "another chest takes more of it", LOOKED * 2);
            }
            let Some((best, _)) = takes.into_iter().find(|(_, n)| *n == most).filter(|_| most > 0) else { return Ok(Step::Acted) };
            let here = best == chest.id;
            self.peeked = Some((best, Instant::now()));
            if !here {
                return Ok(Step::Acted);
            }
        }
        if !self.at_it(me, chest)? {
            return Ok(Step::Acted);
        }
        let room = |player: &Player| Ok::<_, BridgeError>(Bag::look(&player.bridge, me)?.free.unwrap_or(0));
        let had = room(self)?;
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        soon(900, || Ok(self.bridge.shown(CHEST)?.is_some()))?;
        // (The game moves all of it or nothing: what is one too many for the places in there keeps all the rest out as well.)
        let (to, lies, empty) = self.holds(chest)?;
        let all = self.fitting(all, &lies, empty)?;
        if !all.is_empty() {
            self.bridge.call(PACK, "RequestMoveToContainer_ToServer", json!({ "RequestId": request(), "ToContainerId": to, "Froms": self.places(&all)? }))?;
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
        log_info!(LOG, "used a {item}{}: {left} left of {before}", if pal.is_some() { " on a Pal" } else { "" });
        let heals = pal.is_some() && [goals::REMEDY, pack::REVIVAL].iter().any(|begins| item.starts_with(begins));
        let what = if heals { pack::for_pal(item) } else { item.to_string() };
        if left < before {
            self.tries.remove(&what);
            if heals {
                // (It works for a while: another before that is over would be wasted.)
                self.put_aside_for(&what, "the Pal has just had some", WORKS);
                self.camp.1 = None;
            }
        } else {
            self.tried(&what, 2, "it cannot be used");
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_of_the_same_goes_into_a_full_chest() {
        let all = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        let (pack, lies) = (all(&["Wood", "ClothArmor", "Venom", "Venom", "Horn"]), all(&["Wood", "Stone"]));
        assert_eq!(goes_in(&pack, &lies, 0), [true, false, false, false, false], "only what it can be put with");
        assert_eq!(goes_in(&pack, &lies, 2), [true, true, true, true, false], "two of one thing take one place");
        assert_eq!(goes_in(&pack, &[], 9), [true; 5]);
    }

    #[test]
    fn what_things_are_made_of_is_taken_back() {
        let lies: Vec<Lies> = [("CopperIngot", 16), ("CopperOre", 45), ("Horn", 4), ("None", 0), ("cloth", 5)].iter().map(|(item, n)| (format!("slot of {item}"), item.to_string(), *n)).collect();
        assert_eq!(of_use(&lies), [("slot of CopperIngot".to_string(), 16), ("slot of CopperOre".to_string(), ARMFUL), ("slot of cloth".to_string(), 5)], "but no more ore than it can carry");
    }

    #[test]
    fn no_more_food_is_taken_along_than_it_wants() {
        let lies: Vec<Lies> = [("a", "Berries", 40), ("b", "Wood", 9), ("c", "Berries", 300), ("d", "Berries", 5)].iter().map(|(id, item, n)| (id.to_string(), item.to_string(), *n)).collect();
        assert_eq!(provisions(&lies, 60), [("a".to_string(), 40), ("c".to_string(), 20)]);
        assert!(provisions(&lies, 0).is_empty() && provisions(&lies, -4).is_empty());
    }

    #[test]
    fn remedies_are_told_from_what_else_lies_in_a_chest() {
        let lies: Vec<Lies> = [("Potion_Low", 4), ("Wood", 9), ("Potion_High", 0)].iter().map(|(item, n)| (format!("slot of {item}"), item.to_string(), *n)).collect();
        assert_eq!(remedies(&lies), [("slot of Potion_Low".to_string(), 4)]);
    }
}
