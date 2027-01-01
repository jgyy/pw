//! The base's own missions: what it has to have for its next level, as the game's table lists it (so many of some buildings,
//! and so many Pals at work), and the technology each of those buildings takes.

use serde_json::{json, Value};

use super::super::lore::Lore;
use super::{Building, Camp, Player, GROUNDS, LOG};
use crate::base::{named, JsonExt};
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::log_info;

/// The game's tables of what each level asks for, and of what each technology unlocks.
const TABLES: [&str; 2] = ["DT_BaseCampTask", "DT_TechnologyRecipeUnlock"];
/// How many buildings a level asks for at the most.
const PARTS: usize = 3;

/// What is laid where something stands on nothing but a foundation, and the technology it takes.
pub const FLOOR: (&str, &str) = ("Wooden_foundation", "Wooden_houseset");
/// How near the middle of a foundation something stands on it.
const ON: f64 = 190.0;

/// A foundation among these at the base on which nothing stands.
pub fn floor(all: &[Building], home: Place) -> Option<&Building> {
    let free = |floor: &&Building| !all.iter().any(|b| b.id != floor.id && b.at.flat(floor.at) < ON);
    all.iter().filter(|b| b.what == FLOOR.0 && b.done && b.at.flat(home) < GROUNDS).find(free)
}

/// What the base has to have for its next level.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Aim {
    /// the level it has now
    pub level: i64,
    /// the buildings, how many of each, and the technology each takes
    pub builds: Vec<(&'static str, i64, &'static str)>,
    /// how many Pals have to be at work
    pub workers: i64,
}

/// The names in a list as the engine writes it down: `("ItemChest","CampFire")`.
fn names(text: &str) -> impl Iterator<Item = &str> {
    text.split('"').skip(1).step_by(2).filter(|name| !name.is_empty())
}

/// What each level asks for, from columns of the tables: the building, and how many of it, for each part; the Pals; the
/// technologies, and what they unlock.
fn read(columns: &[Value], technologies: &[Value]) -> Vec<Aim> {
    let cell = |column: usize, row: usize| columns.get(column).and_then(|c| c["return"].list().get(row)).map(JsonExt::s).unwrap_or_default();
    let number = |column: usize, row: usize| cell(column, row).parse::<i64>().unwrap_or(0);
    let unlocks = |what: &str| {
        let all = technologies[0]["OutRowNames"].list().iter().zip(technologies[1]["return"].list());
        all.into_iter().find(|(_, unlocked)| names(unlocked.s()).any(|name| name == what)).map(|(technology, _)| named(technology.s()))
    };
    let rows = columns.first().map_or(0, |c| c["return"].list().len());
    let build = |part: usize, row: usize| {
        let what = named(names(cell(part * 2, row)).next()?);
        Some((what, number(part * 2 + 1, row).max(1), unlocks(what).unwrap_or_default()))
    };
    (0..rows).map(|row| Aim { level: row as i64 + 1, builds: (0..PARTS).filter_map(|part| build(part, row)).collect(), workers: number(PARTS * 2, row) }).collect()
}

/// What each level of a base asks for, the first first; nothing when the game has no such table.
fn aims(bridge: &Bridge) -> Result<Vec<Aim>, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let [Some(tasks), Some(learnt)] = TABLES.map(|name| tables.iter().find(|t| t.name == name)) else { return Ok(Vec::new()) };
    let column = |table: &str, name: &str| Ask::call("default:DataTableFunctionLibrary", "GetDataTableColumnAsString", json!({ "DataTable": table, "PropertyName": name }));
    let parts = (1..=PARTS).flat_map(|part| [format!("BuildObject{part}"), format!("BuildObjectNum{part}")]).chain(["WorkerNum".to_string()]);
    let columns = bridge.ask(&parts.map(|name| column(&tasks.id, &name)).collect::<Vec<_>>())?;
    let rows = Ask::call("default:DataTableFunctionLibrary", "GetDataTableRowNames", json!({ "Table": learnt.id }));
    Ok(read(&columns, &bridge.ask(&[rows, column(&learnt.id, "UnlockBuildObjects")])?))
}

/// The level of the base at `home`.
pub fn level(bridge: &Bridge, home: Place) -> Result<Option<i64>, BridgeError> {
    let bases = bridge.find("PalBaseCampModel", &["Level_InGuildProperty", "Transform.Translation"], None)?;
    Ok(bases.iter().find(|base| Place::read(base.value(1)).is_some_and(|at| at.flat(home) < GROUNDS)).map(|base| base.value(0).int()))
}

/// What the base's missions have built (for looking up what it costs).
pub fn things(camp: &Camp) -> Vec<(&'static str, bool)> {
    camp.aim.iter().flat_map(|aim| aim.builds.iter().map(|(what, ..)| (*what, true))).chain([(FLOOR.0, true)]).collect()
}

/// The technologies they take.
pub fn learns(camp: &Camp, lore: &Lore) -> Vec<&'static str> {
    let builds = || camp.aim.iter().flat_map(|aim| &aim.builds);
    let floor = builds().any(|(what, ..)| lore.costs.get(what).is_some_and(|cost| cost.floor)).then_some(FLOOR.1);
    builds().map(|(.., technology)| *technology).filter(|technology| !technology.is_empty()).chain(floor).collect()
}

impl Player {
    /// What a base of this level has to have for its next one; none without a base.
    pub(crate) fn aim(&mut self, level: Option<i64>) -> Result<Option<Aim>, BridgeError> {
        if self.aims.is_none() {
            self.aims = Some(aims(&self.bridge)?);
        }
        let aim = self.aims.iter().flatten().find(|aim| Some(aim.level) == level).cloned();
        if aim.is_some() && aim != self.camp.0.aim {
            log_info!(LOG, "the base's missions: {:?}", aim);
        }
        Ok(aim)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::lore::Cost;
    use super::*;

    #[test]
    fn a_foundation_is_free_until_something_stands_on_it() {
        let at = |id: &str, what: &str, x: f64| Building { id: id.into(), what: what.into(), at: Place { x, y: 0.0, z: 0.0 }, done: true, ..Building::default() };
        let all = [at("a", FLOOR.0, 0.0), at("b", FLOOR.0, 400.0), at("c", "PlayerBed_02", 50.0)];
        assert_eq!(floor(&all, Place::default()).map(|b| b.id.as_str()), Some("b"));
        assert!(floor(&all[..1], Place::default()).is_some() && floor(&[all[0].clone(), all[2].clone()], Place::default()).is_none());
    }

    #[test]
    fn what_each_level_asks_for_is_read_off_the_game_s_table() {
        let column = |cells: [&str; 2]| json!({ "return": cells });
        let columns =
            [column(["(\"ItemChest\")", "(\"Crusher\")"]), column(["1", "1"]), column(["(\"MedicalPalBed_02\")", ""]), column(["3", "0"]), column(["", ""]), column(["0", "0"]), column(["4", "0"])];
        let technologies = [json!({ "OutRowNames": ["Chest", "Beds"] }), json!({ "return": ["(\"Other\",\"ItemChest\")", "(\"MedicalPalBed_02\")"] })];
        let all = read(&columns, &technologies);
        assert_eq!(all[0], Aim { level: 1, builds: vec![("ItemChest", 1, "Chest"), ("MedicalPalBed_02", 3, "Beds")], workers: 4 });
        assert_eq!(all[1], Aim { level: 2, builds: vec![("Crusher", 1, "")], workers: 0 });
        let camp = Camp { aim: Some(all[0].clone()), ..Camp::default() };
        assert_eq!((things(&camp).len(), learns(&camp, &Lore::default())), (3, vec!["Chest", "Beds"]));
        let mut lore = Lore::default();
        lore.costs.insert("MedicalPalBed_02", Cost { floor: true, ..Cost::default() });
        assert_eq!(learns(&camp, &lore), ["Chest", "Beds", FLOOR.1]);
    }
}
