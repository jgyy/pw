//! Where those live that attack on sight, all over the world, by day and by night: no goal is chosen near those too strong
//! for the character, and its ways lead around them.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{json, Value};

use super::COMMON;
use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::play::goals::missions::written;

/// The game's tables of where its spawners are, of whom they bring out, and of what each kind is like.
const TABLES: [&str; 3] = ["DT_PalSpawnerPlacement", "DT_PalWildSpawner", "DT_PalMonsterParameter"];
/// How those take it that somebody comes near who attack them, as the game calls it.
const ATTACKS: [&str; 4] = ["Warlike", "Warlike_Anyway", "Kill_All", "Boss"];
/// How many kinds a group is of at the most.
const KINDS: usize = 3;
/// How seldom one may come out to be no matter.
const SELDOM: f64 = 0.03;
/// How far about its lair one is met.
pub const ROAMS: f64 = 9000.0;

/// A place where some come out who attack on sight.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lair {
    /// where it is
    pub at: Place,
    /// the highest level of any of them by day; 0 when there are none
    pub day: i64,
    /// the same by night
    pub night: i64,
}

/// One of a group that a spawner brings out.
#[derive(Debug, Clone, Copy)]
struct Member<'a> {
    /// its kind
    kind: &'a str,
    /// its highest level
    level: i64,
    /// the time of day at which alone it comes out
    time: &'a str,
    /// how often it is this group, beside the others
    weight: f64,
}

/// The highest level among those who attack on sight, by day or by night.
fn strongest(group: &[Member], night: bool, attacks: impl Fn(&str) -> bool) -> i64 {
    let out: Vec<&Member> = group.iter().filter(|one| night || one.time != COMMON.1).collect();
    let all: f64 = out.iter().map(|one| one.weight).sum();
    out.iter().filter(|one| one.weight >= all * SELDOM && one.weight > 0.0 && attacks(one.kind)).map(|one| one.level).max().unwrap_or(0)
}

/// What is known of those who attack on sight.
#[derive(Debug, Default)]
pub struct Hunters {
    /// where they live, all over the world
    pub lairs: Vec<Lair>,
    /// their kinds, in small letters
    kinds: BTreeSet<String>,
}

impl Hunters {
    /// Whether this kind attacks on sight. (As long as nothing is known, each may.)
    pub fn attacks(&self, kind: &str) -> bool {
        self.kinds.is_empty() || self.kinds.contains(&kind.to_lowercase())
    }
}

/// Reads who attacks on sight, and where they live.
pub fn hunters(bridge: &Bridge) -> Result<Hunters, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let id = |name: &str| tables.iter().find(|t| t.name == name).map(|t| t.id.clone());
    let [Some(places), Some(groups), Some(kinds)] = TABLES.map(id) else { return Ok(Hunters::default()) };
    let ask = |function: &str, args: Value| Ask::call("default:DataTableFunctionLibrary", function, args);
    let column = |table: &str, name: &str| ask("GetDataTableColumnAsString", json!({ "DataTable": table, "PropertyName": name }));
    let mut asked = vec![ask("GetDataTableRowNames", json!({ "Table": kinds })), column(&kinds, "AIResponse")];
    asked.extend(["SpawnerName", "Location"].map(|name| column(&places, name)));
    asked.extend(["SpawnerName", "OnlyTime", "Weight"].map(|name| column(&groups, name)));
    asked.extend((1..=KINDS).flat_map(|n| [column(&groups, &format!("Pal_{n}")), column(&groups, &format!("LvMax_{n}"))]));
    let told = bridge.ask(&asked)?;
    let list = |n: usize| told.get(n).map_or(&[][..], |v| v["return"].list());
    let names = told.first().map_or(&[][..], |v| v["OutRowNames"].list());
    let kinds: BTreeSet<String> = names.iter().zip(list(1)).filter(|(_, how)| ATTACKS.contains(&how.s())).map(|(name, _)| name.s().to_lowercase()).collect();
    let attacks = |kind: &str| kinds.contains(&kind.to_lowercase());
    let mut brings: BTreeMap<String, Vec<Member>> = BTreeMap::new();
    for (row, name) in list(4).iter().enumerate() {
        let of = |n: usize| list(n).get(row).map_or("", Value::s);
        let weight = of(6).parse().unwrap_or(0.0);
        let members = (0..KINDS).map(|n| Member { kind: of(7 + 2 * n), level: of(8 + 2 * n).parse().unwrap_or(0), time: of(5), weight });
        brings.entry(name.s().to_lowercase()).or_default().extend(members.filter(|one| !matches!(one.kind, "" | "None" | "RowName")));
    }
    let lair = |(name, at): (&Value, &Value)| {
        let group = brings.get(&name.s().to_lowercase())?;
        Some(Lair { at: written(at.s())?, day: strongest(group, false, attacks), night: strongest(group, true, attacks) })
    };
    let lairs = list(2).iter().zip(list(3)).filter_map(lair).filter(|lair| lair.day.max(lair.night) > 0).collect();
    Ok(Hunters { lairs, kinds })
}

/// Where those are out at this time of day who are above the level `most`, so far about a place.
pub fn perils(lairs: &[Lair], at: Place, reach: f64, night: bool, most: i64) -> Vec<Place> {
    lairs.iter().filter(|lair| at.flat(lair.at) < reach && (if night { lair.night } else { lair.day }) > most).map(|lair| lair.at).collect()
}

/// Whether a place is well away from all of these.
pub fn safe(perils: &[Place], at: Place) -> bool {
    !perils.iter().any(|lair| lair.flat(at) < ROAMS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_those_who_attack_on_sight_are_kept_away_from() {
        let known = Hunters { lairs: Vec::new(), kinds: BTreeSet::from(["hadesbird".to_string()]) };
        assert!(known.attacks("HadesBird") && !known.attacks("WizardOwl") && !known.attacks("Male_Scholar01_v01"));
        assert!(Hunters::default().attacks("WizardOwl"), "as long as nothing is known");
    }

    #[test]
    fn those_who_hunt_by_night_are_no_peril_by_day() {
        let one = |kind: &'static str, level: i64, time: &'static str, weight: f64| Member { kind, level, time, weight };
        let group = [one("Eagle", 18, "Undefined", 15.0), one("Boar", 11, "Undefined", 25.0), one("HadesBird", 28, "Night", 30.0), one("Manticore", 50, "Undefined", 0.5)];
        let attacks = |kind: &str| kind != "Eagle";
        assert_eq!((strongest(&group, false, attacks), strongest(&group, true, attacks)), (11, 28), "one that hardly ever comes out is no matter");
        let at = Place { x: 0.0, y: 0.0, z: 0.0 };
        let lairs = [Lair { at, day: 11, night: 28 }];
        assert!(perils(&lairs, at, 100.0, false, 15).is_empty());
        let out = perils(&lairs, at, 100.0, true, 15);
        assert!(!safe(&out, Place { x: 5400.0, ..at }) && safe(&out, Place { x: 20_000.0, ..at }));
        assert!(perils(&lairs, at, 100.0, true, 30).is_empty(), "a match for them it may go there");
    }
}
