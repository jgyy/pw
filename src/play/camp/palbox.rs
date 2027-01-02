//! Who of its Pals is where: who goes with the character, who works at the camp, and who waits in the Palbox. One that
//! fainted does not come round while it goes with the character: in the Palbox it does, and a healthy one goes instead.

use std::cell::Cell;
use std::time::Duration;

use serde_json::{json, Value};

use super::{party, Building, Camp, BOX};
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;
use crate::play::goals::bake;
use crate::play::goals::missions::{self, Task};
use crate::play::senses::{Me, HEALTH_UNIT};
use crate::play::{pause, soon, until, Player, Step};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.palbox");

/// What holds the Pals in the Palbox, page by page.
const STORAGE: &str = "first:PalPlayerDataPalStorage";
/// How many of its pages are looked at at a time.
const PAGES: usize = 3;
/// How many Pals go with the character at the most.
pub const PARTY: i64 = 5;
/// Who does the most kinds of work at a camp that has just begun, the best first; among them those who make all the others there better
/// at theirs: at making things, at gathering and at watering.
const WORKERS: [&str; 10] = ["PinkCat", "SheepBall", "PinkRabbit", "CloverFairy", "ClioneTwins", "Monkey", "Kitsunebi", "Penguin", "PlantSlime", "SamuraiDog"];

/// Who is of use just by going along, the most useful first: one gets the character up again when it is down, one shoots at whom it
/// fights, one makes its blows harder, one carries a part of what it has, and with one it takes no harm when it falls. (Two of a kind
/// do no more than one.)
const HELPERS: [&str; 5] = [REVIVES, "DreamDemon", "SamuraiDog", "PinkCat", "FlyingManta"];
/// The one that gets the character up again.
pub const REVIVES: &str = "LeafMomonga";
/// How many of those who go along are there because they are the strongest, whatever else they can do.
const STRONG: usize = 2;

/// A Pal it has.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Own {
    /// the place it is in
    pub slot: String,
    /// its kind
    pub kind: String,
    /// its level
    pub level: i64,
    /// whether it has fainted
    pub out: bool,
    /// its own numbers
    pub numbers: String,
    /// its passive skills
    pub skills: Vec<String>,
}

impl Own {
    /// Whether it is what somebody asks for: of this kind, or with this passive skill.
    pub fn is(&self, what: &str) -> bool {
        self.kind == what || self.skills.iter().any(|skill| skill == what)
    }
}

/// What each of these answers to a function without arguments; none where there is nothing to ask.
fn each(bridge: &Bridge, of: &[Option<String>], function: &str) -> Result<Vec<Option<String>>, BridgeError> {
    let mut told = bridge.ask(&of.iter().flatten().map(|id| Ask::call(id, function, Value::Null)).collect::<Vec<_>>())?.into_iter();
    Ok(of.iter().map(|id| id.as_ref().and_then(|_| told.next()).and_then(|v| reference(&v["return"]))).collect())
}

/// The Pals in these places.
pub(in crate::play) fn those(bridge: &Bridge, slots: Vec<String>) -> Result<Vec<Own>, BridgeError> {
    let places: Vec<Option<String>> = slots.iter().cloned().map(Some).collect();
    let pals = each(bridge, &each(bridge, &places, "GetHandle")?, "TryGetIndividualParameter")?;
    let save = ["SaveParameter.CharacterID", "SaveParameter.Level", "SaveParameter.Hp.Value", "SaveParameter.PassiveSkillList"];
    let told = bridge.ask(&pals.iter().flatten().map(|id| Ask::get(id, &save)).collect::<Vec<_>>())?;
    let there = slots.into_iter().zip(pals).filter_map(|(slot, pal)| pal.map(|pal| (slot, pal)));
    let skills = |v: &Value| v.list().iter().map(|skill| skill.s().to_string()).collect();
    Ok(there.zip(told).map(|((slot, numbers), v)| Own { slot, kind: v[0].s().to_string(), level: v[1].int_or(1), out: v[2].int() <= 0, numbers, skills: skills(&v[3]) }).collect())
}

/// Those who go with the character.
pub fn going(bridge: &Bridge, holder: &str) -> Result<Vec<Own>, BridgeError> {
    let slots = bridge.ask(&(0..PARTY).map(|i| Ask::call(holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect::<Vec<_>>())?;
    those(bridge, slots.iter().filter_map(|v| reference(&v["return"])).collect())
}

/// How much health each of these has left, as a share of what it can have.
pub fn shares(bridge: &Bridge, of: &[Own]) -> Result<Vec<f64>, BridgeError> {
    let asks = of.iter().flat_map(|pal| [Ask::get(&pal.numbers, &["SaveParameter.Hp.Value"]), Ask::call(&pal.numbers, "GetMaxHP", Value::Null)]);
    let told = bridge.ask(&asks.collect::<Vec<_>>())?;
    Ok(told.chunks(2).map(|v| v[0][0].float() / HEALTH_UNIT / v[1]["return"].float().max(1.0)).collect())
}

/// Those who work at the camp, and how many more could.
pub fn working(bridge: &Bridge) -> Result<(Vec<Own>, i64), BridgeError> {
    let slots = match bridge.call("first:PalBaseCampWorkerDirector", "GetCharacterHandleSlots", Value::Null) {
        Ok(v) => v["OutSlots"].list().iter().filter_map(reference).collect::<Vec<_>>(),
        Err(BridgeError::Refused(_)) => Vec::new(),
        Err(e) => return Err(e),
    };
    let told = bridge.ask(&slots.iter().flat_map(|s| [Ask::call(s, "IsEmpty", Value::Null), Ask::call(s, "IsLocked", Value::Null)]).collect::<Vec<_>>())?;
    let posts = told.chunks(2).filter(|v| v[0]["return"].flag() && !v[1]["return"].flag()).count() as i64;
    Ok((those(bridge, slots)?, posts))
}

/// Those who wait in the Palbox, healthy, the best first.
pub fn waiting(bridge: &Bridge) -> Result<Vec<Own>, BridgeError> {
    let mut all = Vec::new();
    let pages = match bridge.call(STORAGE, "GetPageNum", Value::Null) {
        Ok(v) => v["return"].int(),
        Err(BridgeError::Refused(_)) => 0,
        Err(e) => return Err(e),
    };
    for page in (0..pages).step_by(PAGES) {
        let some = bridge.ask(&(page..pages.min(page + PAGES as i64)).map(|page| Ask::call(STORAGE, "GetSlotsInPage", json!({ "pageIndex": page }))).collect::<Vec<_>>())?;
        let some = those(bridge, some.iter().flat_map(|page| page["Slots"].list()).filter_map(reference).collect())?;
        // (They fill it from the front.)
        if some.is_empty() {
            break;
        }
        all.extend(some);
    }
    all.retain(|pal| !pal.out);
    all.sort_by_key(|pal| -pal.level);
    Ok(all)
}

/// Who of those that wait is to work at the camp where these work already: one of another kind, who does many kinds of work.
fn worker<'a>(waiting: &'a [Own], there: &[String]) -> Option<&'a Own> {
    let rank = |kind: &str| WORKERS.iter().position(|one| *one == kind).unwrap_or(WORKERS.len());
    waiting.iter().min_by_key(|pal| (there.contains(&pal.kind), rank(&pal.kind), -pal.level))
}

/// Who of those that work at the camp can be spared the soonest: nobody who sows, waters or makes fire, for no other does that.
fn spare(there: &[Own]) -> Option<&Own> {
    const ALONE: [&str; 3] = ["PlantSlime", "Penguin", "Kitsunebi"];
    let gives = |kind: &str| ["CowPal", "ChickenPal", "CuteButterfly", "SoldierBee"].contains(&kind);
    let rank = |kind: &str| WORKERS.iter().position(|one| *one == kind).unwrap_or(WORKERS.len());
    there.iter().filter(|pal| !ALONE.contains(&pal.kind.as_str()) && !gives(&pal.kind)).max_by_key(|pal| (rank(&pal.kind), -pal.level))
}

/// For how many that only help there is a place among `most` who go along, when so many of them are asked for by somebody.
fn places(most: usize, asked: usize) -> usize {
    most.saturating_sub(STRONG.max(asked))
}

/// Who of these goes along, `most` at the most: who is asked for and goes already, who is of use just by going along, and then the
/// strongest.
fn team<'a>(with: &'a [Own], wait: &'a [Own], most: usize, asked: impl Fn(&Own) -> bool) -> Vec<&'a Own> {
    let mut all: Vec<&Own> = with.iter().chain(wait).filter(|pal| !pal.out).collect();
    all.sort_by_key(|pal| -pal.level);
    let mut team: Vec<&Own> = with.iter().filter(|pal| asked(pal)).collect();
    let free = places(most, team.len());
    let helpers = HELPERS.iter().filter_map(|kind| all.iter().copied().find(|pal| pal.kind == *kind)).take(free);
    for pal in helpers.chain(all.iter().copied()) {
        if team.len() < most && !team.contains(&pal) {
            team.push(pal);
        }
    }
    team
}

/// The kind of somebody who would be of use just by going along, and is elsewhere while there is a place for them.
pub fn helper(camp: &Camp, most: usize, asked: usize) -> Option<&'static str> {
    let goes = |kind: &&&str| camp.going.iter().any(|one| one == **kind);
    let elsewhere = |kind: &&&str| camp.waits.iter().chain(&camp.works).any(|one| one == **kind);
    let free = HELPERS.iter().filter(goes).count() < places(most, asked);
    HELPERS.iter().find(|kind| free && !goes(kind) && elsewhere(kind)).copied()
}

impl Player {
    /// Sees to the Pals in the Palbox's window: who fainted goes in, those who are of use and the strongest who are well go with the
    /// character instead, and others to work at the camp. One of the kind `along` is taken along in any case, and as many places as people ask for Pals
    /// are left free: who is caught with no place left is sent to the Palbox, and would have to be fetched from here.
    pub(in crate::play) fn station(&mut self, me: &Me, palbox: &Building, along: Option<&str>) -> Result<Step, BridgeError> {
        if !self.at_it(me, palbox)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let list = until(Duration::from_secs(3), || bridge.shown(BOX))?;
        let went = Cell::new(false);
        if let (Some(list), Some(holder)) = (list, party(&bridge)?) {
            pause(250);
            let moves = |how: &str, pal: &Own, what: &str| -> Result<(), BridgeError> {
                bridge.call(&list, how, json!({ "MoveSlot": pal.slot }))?;
                log_info!(LOG, "{what}: {} of level {}", pal.kind, pal.level);
                went.set(soon(500, || Ok(those(&bridge, vec![pal.slot.clone()])?.iter().all(|now| now.numbers != pal.numbers)))? || went.get());
                Ok(())
            };
            for pal in going(&bridge, &holder)?.iter().filter(|pal| pal.out) {
                moves("TryMoveToBoxForOtomo", pal, "fainted, into the Palbox to come round")?;
            }
            for pal in working(&bridge)?.0.iter().filter(|pal| pal.out) {
                moves("TryMoveToBoxForWorker", pal, "fainted at the camp, into the Palbox to come round")?;
            }
            // (In the place of the weakest, when there is no other. Of several of its kind the weakest goes.)
            let (with, wait) = (going(&bridge, &holder)?, waiting(&bridge)?);
            let wanted = along.filter(|kind| !with.iter().any(|pal| pal.is(kind)));
            if let Some(pal) = wanted.and_then(|kind| wait.iter().filter(|pal| pal.is(kind)).min_by_key(|pal| pal.level)) {
                if let Some(weakest) = with.iter().min_by_key(|pal| pal.level).filter(|_| with.len() as i64 >= PARTY) {
                    moves("TryMoveToBoxForOtomo", weakest, "stays behind for another")?;
                }
                moves("TryMoveToOtomo", pal, "goes with the character, as one is wanted")?;
            }
            let most = (PARTY - missions::asked(&self.missions)) as usize;
            let with = going(&bridge, &holder)?;
            // (Who would be of more use going along does not work at the camp.)
            let kinds = |pals: &[Own]| pals.iter().map(|pal| pal.kind.clone()).collect::<Vec<_>>();
            let (wait, works) = (waiting(&bridge)?, working(&bridge)?.0);
            let now = Camp { going: kinds(&with), waits: kinds(&wait), works: kinds(&works), ..Camp::default() };
            if let Some(kind) = helper(&now, most, with.iter().filter(|pal| self.wants(pal)).count()).filter(|kind| !now.waits.iter().any(|one| one == kind)) {
                if let Some(pal) = works.iter().filter(|pal| pal.kind == kind).max_by_key(|pal| pal.level) {
                    moves("TryMoveToBoxForWorker", pal, "is of more use going along than working")?;
                }
            }
            let wait = waiting(&bridge)?;
            let team = team(&with, &wait, most, |pal| self.wants(pal));
            for pal in with.iter().filter(|pal| !team.contains(pal)) {
                moves("TryMoveToBoxForOtomo", pal, "stays behind, as others are of more use or are asked for")?;
            }
            for pal in wait.iter().filter(|pal| team.contains(pal)) {
                moves("TryMoveToOtomo", pal, "goes with the character")?;
            }
            let (there, posts) = working(&bridge)?;
            // (A mission that wants somebody to work there does not wait until there is one to spare.)
            let with = going(&bridge, &holder)?;
            if there.is_empty() && posts > 0 && with.len() > 1 && waiting(&bridge)?.is_empty() && self.missions.iter().any(|m| m.task == Task::Man) {
                if let Some(pal) = with.iter().filter(|pal| !self.wants(pal)).min_by_key(|pal| pal.level) {
                    moves("TryMoveToBoxForOtomo", pal, "stays behind, as somebody is wanted at the camp")?;
                }
            }
            // (Who gives what a mission wants baked comes before all others, in the place of somebody who can be spared.)
            for kinds in bake::tenders(&self.missions) {
                let (there, posts) = working(&bridge)?;
                let gives = |pal: &&Own| kinds.contains(&pal.kind.as_str());
                let wait = waiting(&bridge)?;
                let Some(pal) = wait.iter().filter(gives).max_by_key(|pal| pal.level).filter(|_| !there.iter().any(|pal| gives(&pal))) else { continue };
                if let Some(spare) = spare(&there).filter(|_| posts == 0) {
                    moves("TryMoveToBoxForWorker", spare, "makes room at the camp for somebody who gives what is wanted")?;
                }
                moves("TryMoveToBaseCamp", pal, "goes to the ranch")?;
            }
            let (there, posts) = working(&bridge)?;
            let mut there: Vec<String> = there.into_iter().map(|pal| pal.kind).collect();
            for _ in 0..posts {
                let Some(pal) = worker(&waiting(&bridge)?, &there).cloned() else { break };
                moves("TryMoveToBaseCamp", &pal, "goes to work at the camp")?;
                there.push(pal.kind);
            }
        }
        self.close()?;
        // (Who goes along now does so with the best moves it knows.)
        self.duel.worth = self.drill("")?;
        self.camp.1 = None;
        // (Only what was of no use counts: one Pal after another is brought here.)
        if went.get() {
            self.tries.remove("Station");
        } else {
            self.tried("Station", 3, "the Pals do not go where they should");
        }
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Pal of this kind and level.
    fn pal(kind: &str, level: i64) -> Own {
        Own { kind: kind.into(), level, slot: format!("{kind} {level}"), ..Own::default() }
    }

    #[test]
    fn who_helps_by_going_along_goes_with_the_strongest() {
        let with = [pal("Boar", 9), pal("WeaselDragon", 11), pal("Kitsunebi", 8), pal("CatBat", 2)];
        let wait = [pal("LeafMomonga", 9), pal("LeafMomonga", 3), pal("SheepBall", 8), pal("DreamDemon", 4), pal("SamuraiDog", 8)];
        let kinds = |most: usize, asked: &str| team(&with, &wait, most, |pal| pal.kind == asked).iter().map(|pal| pal.kind.clone()).collect::<Vec<_>>();
        assert_eq!(kinds(5, ""), ["LeafMomonga", "DreamDemon", "SamuraiDog", "WeaselDragon", "Boar"]);
        assert_eq!(kinds(4, "CatBat"), ["CatBat", "LeafMomonga", "DreamDemon", "WeaselDragon"], "who is asked for stays");
        assert_eq!(kinds(2, ""), ["WeaselDragon", "Boar"], "the strongest before all");
    }

    #[test]
    fn who_would_help_is_fetched_while_there_is_a_place() {
        let all = |kinds: &[&str]| kinds.iter().map(|kind| kind.to_string()).collect::<Vec<_>>();
        let camp = |going: &[&str], waits: &[&str], works: &[&str]| Camp { going: all(going), waits: all(waits), works: all(works), ..Camp::default() };
        assert_eq!(helper(&camp(&["Boar"], &["SamuraiDog"], &["LeafMomonga"]), 4, 0), Some("LeafMomonga"), "from its work too");
        assert_eq!(helper(&camp(&["LeafMomonga", "SamuraiDog"], &["DreamDemon"], &[]), 4, 0), None, "no place for a third");
        assert_eq!(helper(&camp(&["LeafMomonga", "SamuraiDog"], &["DreamDemon"], &[]), 5, 0), Some("DreamDemon"));
        assert_eq!(helper(&camp(&["LeafMomonga"], &["DreamDemon"], &[]), 4, 3), None, "the places are for those who are asked for");
        assert_eq!(helper(&camp(&["Boar"], &["LeafMomonga"], &[]), 2, 0), None);
    }

    #[test]
    fn who_is_needed_at_the_camp_makes_room_for_nobody() {
        let all = [pal("PinkCat", 16), pal("SamuraiDog", 17), pal("CowPal", 2), pal("FlyingManta", 16), pal("Kitsunebi", 16)];
        assert_eq!(spare(&all).map(|pal| pal.kind.as_str()), Some("FlyingManta"));
        assert_eq!(spare(&all[..3]).map(|pal| pal.kind.as_str()), Some("SamuraiDog"));
        assert_eq!((spare(&all[2..3]), spare(&all[4..])), (None, None));
    }

    #[test]
    fn other_kinds_who_do_many_kinds_of_work_are_sent_to_the_camp_first() {
        let all = [pal("Ganesha", 9), pal("SheepBall", 2), pal("SheepBall", 5), pal("PinkCat", 1)];
        let chosen = |there: &[&str]| worker(&all, &there.iter().map(|kind| kind.to_string()).collect::<Vec<_>>()).map(|pal| (pal.kind.clone(), pal.level));
        assert_eq!(chosen(&[]), Some(("PinkCat".into(), 1)));
        assert_eq!(chosen(&["PinkCat"]), Some(("SheepBall".into(), 5)));
        assert_eq!(chosen(&["PinkCat", "SheepBall"]), Some(("Ganesha".into(), 9)));
        assert_eq!(worker(&[], &[]), None);
    }
}
