//! What the character knows to make and what it takes: the technologies learnt, the points to learn more, and what each
//! recipe and building costs (read from the game's own tables, so that a world with other settings is right too).

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Value};

use super::senses::Me;
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError};

/// The technologies in the order they are learnt.
const ORDER: [&str; 21] = [
    "PalBox",
    "Infra_ItemChest_Grade_01",
    "Product_Cooking_Grade_01",
    "Infra_PlayerBed_Grade_01",
    "Battle_Cloth",
    "Battle_Armor_Grade_01_Cloth",
    "PalFoodBox",
    "Infra_PalBed_Grade_01",
    "Product_Farm_Berries",
    "Product_StationDeforest",
    "Product_StonePit",
    "Battle_MeleeWeapon_Bat2",
    "Battle_RangeWeapon_Bow1",
    "Arrow",
    "Shield_01",
    "MonsterFarm",
    "Crusher",
    "Product_Ingot_Grade_01_Copper",
    "Product_Axe_Grade_02",
    "Product_Pickaxe_Grade_02",
    "RepairBench",
];

/// What something takes to make.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cost {
    /// the materials, and how many of each
    pub needs: Vec<(String, i64)>,
    /// the tab of the build menu it is under (empty for what is made at a bench)
    pub tab: String,
}

impl Cost {
    /// Reads a row of the game's tables.
    fn read(row: &Value) -> Option<Cost> {
        row.as_object()?;
        let need = |i: usize| Some((row[format!("Material{i}_Id")].s().to_string(), row[format!("Material{i}_Count")].int())).filter(|(item, n)| *n > 0 && item != "None");
        Some(Cost { needs: (1..=5).filter_map(need).collect(), tab: row["TypeA"].s().to_string() })
    }
}

/// What the character knows.
#[derive(Debug, Clone, Default)]
pub struct Lore {
    /// the technologies learnt
    pub known: BTreeSet<String>,
    /// the technology to learn next, when there are the points and the level for one
    pub next: Option<&'static str>,
    /// what things cost, by name
    pub costs: HashMap<&'static str, Cost>,
}

impl Lore {
    /// Looks up what is known, and once what each of `things` (recipes and buildings) costs.
    pub fn look(&mut self, bridge: &Bridge, me: &Me, things: impl Iterator<Item = (&'static str, bool)>) -> Result<(), BridgeError> {
        if self.costs.is_empty() {
            let table = bridge.call("default:PalMasterDataTablesUtility", "GetItemRecipeDataTableAccess", json!({ "WorldContextObject": me.body }))?;
            let table = reference(&table["return"]).unwrap_or_default();
            let things: Vec<(&str, bool)> = things.collect();
            let ask = |(name, built): &(&str, bool)| match built {
                true => Ask::call("first:PalBuildObjectDataMap", "GetByMapObjectId", json!({ "MapObjectId": name })),
                false => Ask::call(&table, "BP_FindRow", json!({ "RowName": name })),
            };
            let rows = bridge.ask(&things.iter().map(ask).collect::<Vec<_>>())?;
            self.costs = things.iter().zip(rows).filter_map(|((name, _), v)| Some((*name, Cost::read(&v["return"])?))).collect();
        }
        let told = bridge.get(&me.technology, &["UnlockedTechnologyNameArray", "TechnologyPoint"])?;
        self.known = told[0].list().iter().map(|v| v.s().to_string()).collect();
        self.next = None;
        if told[1].int() > 0 {
            let left: Vec<&'static str> = ORDER.into_iter().filter(|t| !self.known.contains(*t)).collect();
            let ask = |t: &&str| {
                [Ask::call(&me.technology, "IsUnlockableRecipeTechnology", json!({ "technologyName": t })), Ask::call(&me.technology, "GetTechlonogyBaseData", json!({ "technologyName": t }))]
            };
            let answers = bridge.ask(&left.iter().flat_map(ask).collect::<Vec<_>>())?;
            let can = |v: &[Value]| v[0]["return"].flag() && v[1]["return"]["LevelCap"].int_or(99) <= me.level;
            // (The first within reach of the level is saved up for, rather than passed over for a cheaper one.)
            self.next = left
                .iter()
                .zip(answers.chunks(2))
                .find(|(_, v)| v[1]["return"]["LevelCap"].int_or(99) <= me.level)
                .filter(|(_, v)| can(v) && v[1]["return"]["Cost"].int_or(99) <= told[1].int())
                .map(|(t, _)| *t);
        }
        Ok(())
    }

    /// Learns a technology, as the button in the technology menu does.
    pub fn learn(&self, bridge: &Bridge, me: &Me, what: &str) -> Result<(), BridgeError> {
        bridge.call(&me.technology, "RequestUnlockRecipeTechnology", json!({ "UnlockTechnologyName": what })).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn costs_are_read_from_the_game_s_rows() {
        let row = json!({"TypeA": "Pal", "Material1_Id": "Wood", "Material1_Count": 8, "Material2_Id": "None", "Material2_Count": 0, "Material3_Id": "Stone", "Material3_Count": 3});
        assert_eq!(Cost::read(&row), Some(Cost { needs: vec![("Wood".into(), 8), ("Stone".into(), 3)], tab: "Pal".into() }));
        assert_eq!(Cost::read(&Value::Null), None);
    }
}
