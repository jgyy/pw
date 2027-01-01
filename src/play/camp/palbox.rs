//! Who of its Pals is where: who goes with the character, who works at the camp, and who waits in the Palbox. One that
//! fainted does not come round while it goes with the character: in the Palbox it does, and a healthy one goes instead.

use std::time::Duration;

use serde_json::{json, Value};

use super::{party, Building, BOX};
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;
use crate::play::goals::missions;
use crate::play::senses::Me;
use crate::play::{pause, soon, until, Player, Step};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.palbox");

/// What holds the Pals in the Palbox, page by page.
const STORAGE: &str = "first:PalPlayerDataPalStorage";
/// How many of its pages are looked at at a time.
const PAGES: usize = 3;
/// How many Pals go with the character at the most.
pub const PARTY: i64 = 5;
/// Who does the most kinds of work at a camp that has just begun, the best first.
const WORKERS: [&str; 7] = ["PinkCat", "SheepBall", "Monkey", "Kitsunebi", "Penguin", "PlantSlime", "SamuraiDog"];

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
    let save = ["SaveParameter.CharacterID", "SaveParameter.Level", "SaveParameter.Hp.Value"];
    let told = bridge.ask(&pals.iter().flatten().map(|id| Ask::get(id, &save)).collect::<Vec<_>>())?;
    let there = slots.into_iter().zip(pals).filter_map(|(slot, pal)| pal.map(|pal| (slot, pal)));
    Ok(there.zip(told).map(|((slot, numbers), v)| Own { slot, kind: v[0].s().to_string(), level: v[1].int_or(1), out: v[2].int() <= 0, numbers }).collect())
}

/// Those who go with the character.
pub fn going(bridge: &Bridge, holder: &str) -> Result<Vec<Own>, BridgeError> {
    let slots = bridge.ask(&(0..PARTY).map(|i| Ask::call(holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect::<Vec<_>>())?;
    those(bridge, slots.iter().filter_map(|v| reference(&v["return"])).collect())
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

impl Player {
    /// Sees to the Pals in the Palbox's window: who fainted goes in, the strongest who are well go with the character instead,
    /// and others to work at the camp. One of the kind `along` is taken along in any case, and as many places as people ask for Pals
    /// are left free: who is caught with no place left is sent to the Palbox, and would have to be fetched from here.
    pub(in crate::play) fn station(&mut self, me: &Me, palbox: &Building, along: Option<&str>) -> Result<Step, BridgeError> {
        if !self.at_it(me, palbox)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let list = until(Duration::from_secs(3), || bridge.shown(BOX))?;
        if let (Some(list), Some(holder)) = (list, party(&bridge)?) {
            pause(250);
            let moves = |how: &str, pal: &Own, what: &str| -> Result<(), BridgeError> {
                bridge.call(&list, how, json!({ "MoveSlot": pal.slot }))?;
                log_info!(LOG, "{what}: {} of level {}", pal.kind, pal.level);
                soon(500, || Ok(those(&bridge, vec![pal.slot.clone()])?.iter().all(|now| now.numbers != pal.numbers)))?;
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
            let wanted = along.filter(|kind| !with.iter().any(|pal| pal.kind == *kind));
            if let Some(pal) = wanted.and_then(|kind| wait.iter().filter(|pal| pal.kind == kind).min_by_key(|pal| pal.level)) {
                if let Some(weakest) = with.iter().min_by_key(|pal| pal.level).filter(|_| with.len() as i64 >= PARTY) {
                    moves("TryMoveToBoxForOtomo", weakest, "stays behind for another")?;
                }
                moves("TryMoveToOtomo", pal, "goes with the character, as one is wanted")?;
            }
            let most = (PARTY - missions::asked(&self.missions)) as usize;
            let mut with = going(&bridge, &holder)?;
            with.sort_by_key(|pal| (self.wanted(&pal.kind), pal.level));
            for pal in with.iter().take(with.len().saturating_sub(most)).filter(|pal| !self.wanted(&pal.kind)) {
                moves("TryMoveToBoxForOtomo", pal, "stays behind, to leave a place for one that is asked for")?;
            }
            for _ in going(&bridge, &holder)?.len()..most {
                let Some(pal) = waiting(&bridge)?.into_iter().next() else { break };
                moves("TryMoveToOtomo", &pal, "goes with the character")?;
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
        self.drill("")?;
        self.camp.1 = None;
        self.tried("Station", 3, "the Pals do not go where they should");
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_kinds_who_do_many_kinds_of_work_are_sent_to_the_camp_first() {
        let pal = |kind: &str, level: i64| Own { kind: kind.into(), level, ..Own::default() };
        let all = [pal("Ganesha", 9), pal("SheepBall", 2), pal("SheepBall", 5), pal("PinkCat", 1)];
        let chosen = |there: &[&str]| worker(&all, &there.iter().map(|kind| kind.to_string()).collect::<Vec<_>>()).map(|pal| (pal.kind.clone(), pal.level));
        assert_eq!(chosen(&[]), Some(("PinkCat".into(), 1)));
        assert_eq!(chosen(&["PinkCat"]), Some(("SheepBall".into(), 5)));
        assert_eq!(chosen(&["PinkCat", "SheepBall"]), Some(("Ganesha".into(), 9)));
        assert_eq!(worker(&[], &[]), None);
    }
}
