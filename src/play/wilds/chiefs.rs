//! The bosses out in the land, each at a place of its own: where they are all over the world, and which of them to go after next.

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::play::goals::missions::written;

/// The game's table of them, and what stands there for the kind of one who is a person.
const TABLE: (&str, &str) = ("DT_BossSpawnerLoactionData", "None");
/// How the names of their kinds begin.
pub const BOSS: &str = "BOSS_";

/// A boss out in the land.
#[derive(Debug, Clone, PartialEq)]
pub struct Chief {
    /// what it is called in the log, and when it is left aside: its kind, and the game's name for its place
    pub name: String,
    /// the game's name for its place, by which it tells whether it was beaten
    pub place: String,
    /// where it is
    pub at: Place,
    /// its level
    pub level: i64,
}

/// Reads where they are. (Those who are people are left out: they shoot, and stand among others who do.)
pub fn chiefs(bridge: &Bridge) -> Result<Vec<Chief>, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let Some(table) = tables.iter().find(|t| t.name == TABLE.0) else { return Ok(Vec::new()) };
    let column = |name: &str| Ask::call("default:DataTableFunctionLibrary", "GetDataTableColumnAsString", json!({ "DataTable": table.id, "PropertyName": name }));
    let told = bridge.ask(&["CharacterID", "SpawnerID", "Location", "Level"].map(column))?;
    let list = |i: usize| told[i]["return"].list().iter().map(Value::s);
    Ok(list(0).zip(list(1)).zip(list(2)).zip(list(3)).filter_map(|(((kind, place), at), level)| read(kind, place, at, level)).collect())
}

/// Reads one of them.
fn read(kind: &str, place: &str, at: &str, level: &str) -> Option<Chief> {
    if kind == TABLE.1 {
        return None;
    }
    Some(Chief { name: format!("{kind} {place}"), place: place.to_string(), at: written(at)?, level: level.parse().ok()? })
}

/// Which to go after next: of those that are no match for somebody of this level the nearest, by how far `off` it is.
pub fn next(chiefs: &[Chief], level: i64, off: impl Fn(Place) -> f64, aside: impl Fn(&str) -> bool) -> Option<&Chief> {
    chiefs.iter().filter(|one| one.level <= level && !aside(&one.name)).map(|one| (off(one.at), one)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, one)| one)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_boss_that_is_no_match_for_it_comes_first() {
        let one = |kind: &str, x: &str, level: &str| read(kind, "1_grass_FBOSS", &format!("(X={x},Y=0.0,Z=5.0)"), level);
        assert_eq!(one("None", "1.0", "10"), None, "a person");
        let all: Vec<Chief> = [("BOSS_MopKing", "900.0", "11"), ("BOSS_IceFox", "500.0", "15"), ("BOSS_KingAlpaca", "100.0", "23")].iter().filter_map(|(kind, x, level)| one(kind, x, level)).collect();
        let to = |level: i64, aside: &str| next(&all, level, |at| at.x, |name| name.starts_with(aside) && !aside.is_empty()).map(|one| one.name.clone());
        assert_eq!(to(17, "").as_deref(), Some("BOSS_IceFox 1_grass_FBOSS"));
        assert_eq!(to(17, "BOSS_IceFox").as_deref(), Some("BOSS_MopKing 1_grass_FBOSS"), "left aside");
        assert_eq!(to(10, ""), None);
    }
}
