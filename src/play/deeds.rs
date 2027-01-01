//! What the player has done: the game's achievements, as Game Center tells of them, and the game's own records of the
//! world (the Pals caught, the areas found, what was collected) that most of them count. They are only read here: an
//! achievement is had by doing what it asks for.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.deeds");

/// How many achievements the game has; each is known by its number.
pub const ACHIEVEMENTS: u32 = 84;
/// How often Game Center is asked anew (what it answers is read the next time).
const ASK: Duration = Duration::from_secs(45);
/// Where the engine reads the achievements it was told of.
const LIBRARY: &str = "default:AchievementBlueprintLibrary";
/// What asks Game Center for them.
const QUERY: &str = "default:AchievementQueryCallbackProxy";
/// The effigies' kinds, by what touching them strengthens (as the game's records name them).
const EFFIGIES: [&str; 13] = [
    "CapturePower",
    "HungerReduction",
    "SwimSpeed",
    "FoodDecayReduction",
    "JumpPower",
    "GliderSpeed",
    "ClimbSpeed",
    "StatusAilmentResist",
    "StaminaReduction",
    "SphereHoming",
    "ExpBonus",
    "RainbowPassiveRate",
    "MoveSpeed",
];

/// An achievement.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Deed {
    /// its number
    pub id: u32,
    /// its name
    pub title: String,
    /// what it asks for
    pub what: String,
    /// whether it is had
    pub done: bool,
}

/// What the game has on record about the character in this world.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Records {
    /// how many Pals of each kind were caught
    pub caught: BTreeMap<String, i64>,
    /// the areas that were found
    pub areas: BTreeSet<String>,
    /// how many notes
    pub notes: i64,
    /// how many statues to travel by
    pub statues: i64,
    /// how many bosses out in the land were beaten
    pub bosses: i64,
    /// the places of those, by the game's names for them
    pub beaten: BTreeSet<String>,
    /// how many effigies of each kind, those there are any of
    pub effigies: BTreeMap<&'static str, i64>,
}

impl Records {
    /// These records with none but Pals among those caught: a person that a sphere holds stands in the same list, but is no kind
    /// of Pal. As long as the `names` of the kinds are not known, as they are.
    pub fn of_pals(mut self, names: &[(String, &str)]) -> Records {
        let pal = |kind: &str| names.iter().any(|(_, one)| one.eq_ignore_ascii_case(kind));
        self.caught.retain(|kind, _| names.is_empty() || pal(kind));
        self
    }
}

impl std::fmt::Display for Records {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let (kinds, all): (usize, i64) = (self.caught.len(), self.caught.values().sum());
        let effigies: i64 = self.effigies.values().sum();
        write!(
            f,
            "{kinds} kinds of Pals caught ({all} in all), {} areas, {effigies} effigies, {} notes and {} statues found, {} bosses beaten",
            self.areas.len(),
            self.notes,
            self.statues,
            self.bosses
        )
    }
}

/// The achievements, and the records.
#[derive(Debug, Default)]
pub struct Deeds {
    /// the achievements, as last told
    pub all: Vec<Deed>,
    /// the records, as last read
    pub records: Records,
    /// when Game Center was last asked
    asked: Option<Instant>,
}

/// The entries of a list in the game's records, by name: those that are set, with their number (1 for a flag).
fn entries(list: &Value) -> BTreeMap<String, i64> {
    let number = |v: &Value| v.as_bool().map_or_else(|| v.int(), i64::from);
    list["Items"].list().iter().map(|item| (item["Key"].s().to_string(), number(&item["Value"]))).filter(|(_, n)| *n > 0).collect()
}

/// Reads the game's records of the character in this world.
pub fn records(bridge: &Bridge) -> Result<Records, BridgeError> {
    let record = bridge.ask(&[Ask::call("first:PalPlayerState", "GetRecordData", Value::Null)])?;
    let record = record.first().and_then(|v| reference(&v["return"])).unwrap_or_default();
    let effigies = EFFIGIES.map(|kind| format!("RelicObtainForInstanceFlag_{kind}"));
    let paths: Vec<&str> =
        ["PalCaptureCount", "FindAreaFlag", "NoteObtainForInstanceFlag", "FastTravelPointUnlockFlag", "NormalBossDefeatFlag"].into_iter().chain(effigies.iter().map(String::as_str)).collect();
    let told: Vec<BTreeMap<String, i64>> = bridge.get(&record, &paths)?.iter().map(entries).collect();
    let many = |i: usize| told[i].len() as i64;
    let effigies = EFFIGIES.into_iter().zip(&told[5..]).map(|(kind, all)| (kind, all.len() as i64)).filter(|(_, n)| *n > 0).collect();
    Ok(Records { caught: told[0].clone(), areas: told[1].keys().cloned().collect(), notes: many(2), statues: many(3), bosses: many(4), beaten: told[4].keys().cloned().collect(), effigies })
}

/// Has Game Center tell how the achievements stand; it takes a moment (see [`told`]).
pub fn ask(bridge: &Bridge) -> Result<(), BridgeError> {
    let who = json!({ "WorldContextObject": "first:PlayerController", "PlayerController": "first:PlayerController" });
    let queries = bridge.ask(&["CacheAchievementDescriptions", "CacheAchievements"].map(|f| Ask::call(QUERY, f, who.clone())))?;
    bridge.ask(&queries.iter().filter_map(|v| reference(&v["return"])).map(|id| Ask::call(&id, "Activate", Value::Null)).collect::<Vec<_>>())?;
    Ok(())
}

/// The achievements as Game Center last told of them; none before it did.
pub fn told(bridge: &Bridge) -> Result<Vec<Deed>, BridgeError> {
    let asks = (1..=ACHIEVEMENTS).flat_map(|id| {
        let args = json!({ "WorldContextObject": "first:PlayerController", "PlayerController": "first:PlayerController", "AchievementId": format!("Pal_Achievement_{id}") });
        [Ask::call(LIBRARY, "GetCachedAchievementDescription", args.clone()), Ask::call(LIBRARY, "GetCachedAchievementProgress", args)]
    });
    let told = bridge.ask(&asks.collect::<Vec<_>>())?;
    Ok((1..=ACHIEVEMENTS).zip(told.chunks(2)).filter_map(|(id, v)| read(id, &v[0], &v[1])).collect())
}

/// Reads one achievement; none when Game Center did not tell of it.
fn read(id: u32, about: &Value, progress: &Value) -> Option<Deed> {
    let done = progress["bFoundID"].flag() && progress["Progress"].float() >= 100.0;
    about["bFoundID"].flag().then(|| Deed { id, title: about["Title"].s().trim().to_string(), what: about["LockedDescription"].s().trim().to_string(), done })
}

impl Deeds {
    /// Reads the records, and every now and then the achievements; tells in the log of those newly had.
    pub fn look(&mut self, bridge: &Bridge, records: Records) -> Result<(), BridgeError> {
        self.records = records;
        if self.asked.is_some_and(|at| at.elapsed() < ASK) {
            return Ok(());
        }
        if self.asked.replace(Instant::now()).is_some() {
            let all = told(bridge)?;
            if !all.is_empty() {
                let had = all.iter().filter(|d| d.done).count();
                for deed in all.iter().filter(|d| d.done && !self.all.iter().any(|old| old.id == d.id && old.done)) {
                    let when = if self.all.is_empty() { "had already" } else { "reached" };
                    log_info!(LOG, "achievement {when}: {} ({}); {had} of {ACHIEVEMENTS}", deed.title, deed.what);
                }
                self.all = all;
            }
            log_info!(LOG, "{}", self.records);
        }
        ask(bridge)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_count_what_is_set() {
        let list = json!({"Items": [{"Key": "SheepBall", "Value": 3}, {"Key": "PinkCat", "Value": 0}, {"Key": "Grass_001", "Value": true}, {"Key": "Grass_3", "Value": false}]});
        assert_eq!(entries(&list).into_iter().collect::<Vec<_>>(), [("Grass_001".to_string(), 1), ("SheepBall".to_string(), 3)]);
        assert!(entries(&Value::Null).is_empty());
    }

    #[test]
    fn an_achievement_is_had_when_it_is_told_to_be_complete() {
        let about = json!({"bFoundID": true, "Title": "Newbie Pal Tamer", "LockedDescription": "Caught 10 kinds of Pals "});
        let with = |progress: Value| read(7, &about, &progress).unwrap();
        assert_eq!(with(json!({"bFoundID": true, "Progress": 100.0})), Deed { id: 7, title: "Newbie Pal Tamer".into(), what: "Caught 10 kinds of Pals".into(), done: true });
        assert!(!with(json!({"bFoundID": true, "Progress": 40.0})).done && !with(json!({"bFoundID": false, "Progress": 0.0})).done);
        assert_eq!(read(99, &json!({"bFoundID": false}), &Value::Null), None);
    }

    #[test]
    fn a_person_that_was_caught_is_no_kind_of_pal() {
        let records = Records { caught: [("SheepBall", 2), ("Male_People02", 1)].map(|(kind, n)| (kind.to_string(), n)).into(), ..Records::default() };
        assert_eq!(records.clone().of_pals(&[]), records, "as long as nothing is known of the kinds");
        assert_eq!(records.of_pals(&[("Lamball".to_string(), "Sheepball")]).caught.into_keys().collect::<Vec<_>>(), ["SheepBall"]);
    }
}
