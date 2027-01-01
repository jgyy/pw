//! What the character knows to make and what it takes: the technologies learnt, the points to learn more, and what each
//! recipe and building costs (read from the game's own tables, so that a world with other settings is right too).

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Value};

use super::senses::Me;
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError};

/// The technologies in the order they are learnt: what the plan makes and builds (see `goals`).
const ORDER: [&str; 32] = [
    "PalBox",
    "Special_PalSphere_Grade_01",
    "Infra_ItemChest_Grade_01",
    "Product_Cooking_Grade_01",
    "Battle_Cloth",
    "Battle_Armor_Grade_01_Cloth",
    "PalFoodBox",
    "Infra_PalBed_Grade_01",
    "Shield_01",
    "Battle_Glider_Grade_01",
    "Product_Farm_Berries",
    "Battle_MeleeWeapon_Bat2",
    "SkillUnlock_Boar",
    "Product_StationDeforest",
    "Product_StonePit",
    "MonsterFarm",
    "Product_Ingot_Grade_01_Copper",
    "Product_Pickaxe_Grade_02",
    "Product_Axe_Grade_02",
    "Battle_Helm_Grade_02_Fur",
    "Battle_Armor_Grade_02_Fur",
    "Spear_2",
    "Special_PalSphere_Grade_02",
    "FishingSet1",
    "Infra_MachineParts",
    "Product_Factory_Hard_Grade_01",
    "Shield_02",
    "Processed_Wood",
    "Lab",
    "Cement",
    "Special_PalSphere_Grade_03",
    "Expedition",
];

/// What something takes to make.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cost {
    /// the materials, and how many of each
    pub needs: Vec<(String, i64)>,
    /// the tab of the build menu it is under (empty for what is made at a bench)
    pub tab: String,
    /// whether it stands on nothing but a foundation
    pub floor: bool,
    /// how many one go at the bench makes, when that is more than one
    pub batch: i64,
}

impl Cost {
    /// How many goes at the bench it takes to make `n`, and a whole batch each time.
    pub fn goes(&self, n: i64) -> i64 {
        let batch = self.batch.max(1);
        (n + batch - 1) / batch
    }

    /// Reads a row of the game's tables.
    fn read(row: &Value) -> Option<Cost> {
        row.as_object()?;
        let need = |i: usize| Some((row[format!("Material{i}_Id")].s().to_string(), row[format!("Material{i}_Count")].int())).filter(|(item, n)| *n > 0 && item != "None");
        Some(Cost { needs: (1..=5).filter_map(need).collect(), tab: row["TypeA"].s().to_string(), floor: row["bIsInstallOnlyOnBase"].flag(), batch: row["Product_Count"].int() })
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
    /// what the cost of was looked up (not everything has one)
    pub looked: BTreeSet<&'static str>,
    /// how much of the stomach each item that was ever in the pack fills (nothing, for what is no food)
    pub fills: HashMap<String, i64>,
}

impl Lore {
    /// Looks up what is known, and once what each of `things` (recipes and buildings) costs; what is `wanted` is learnt
    /// before the rest.
    pub fn look(&mut self, bridge: &Bridge, me: &Me, things: impl Iterator<Item = (&'static str, bool)>, wanted: &[&'static str]) -> Result<(), BridgeError> {
        let things: Vec<(&str, bool)> = things.filter(|(name, _)| !self.looked.contains(name)).collect();
        if !things.is_empty() {
            let table = bridge.call("default:PalMasterDataTablesUtility", "GetItemRecipeDataTableAccess", json!({ "WorldContextObject": me.body }))?;
            let table = reference(&table["return"]).unwrap_or_default();
            let ask = |(name, built): &(&str, bool)| match built {
                true => Ask::call("first:PalBuildObjectDataMap", "GetByMapObjectId", json!({ "MapObjectId": name })),
                false => Ask::call(&table, "BP_FindRow", json!({ "RowName": name })),
            };
            let rows = bridge.ask(&things.iter().map(ask).collect::<Vec<_>>())?;
            self.costs.extend(things.iter().zip(rows).filter_map(|((name, _), v)| Some((*name, Cost::read(&v["return"])?))));
            self.looked.extend(things.iter().map(|(name, _)| *name));
        }
        let told = bridge.get(&me.technology, &["UnlockedTechnologyNameArray", "TechnologyPoint"])?;
        self.known = told[0].list().iter().map(|v| v.s().to_string()).collect();
        self.next = None;
        if told[1].int() > 0 {
            let left: Vec<&'static str> = wanted.iter().copied().chain(ORDER).filter(|t| !self.known.contains(*t)).collect();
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

    /// Looks up how much each of these items fills the stomach, but for those that were.
    pub fn taste<'a>(&mut self, bridge: &Bridge, items: impl Iterator<Item = &'a str>) -> Result<(), BridgeError> {
        let new: BTreeSet<&str> = items.filter(|item| !self.fills.contains_key(*item)).collect();
        if new.is_empty() {
            return Ok(());
        }
        let found = bridge.ask(&new.iter().map(|item| Ask::call("first:PalItemIDManager", "GetStaticItemData", json!({ "StaticItemId": item }))).collect::<Vec<_>>())?;
        let all: Vec<(&str, Option<String>)> = new.into_iter().zip(found.iter().map(|v| reference(&v["return"]))).collect();
        let told = bridge.ask(&all.iter().filter_map(|(_, id)| id.as_ref()).map(|id| Ask::get(id, &["TypeA"])).collect::<Vec<_>>())?;
        // (Only what is eaten has a number for it, and to ask anything else for it is an error.)
        let mut kinds = told.iter().map(|v| v[0].s() == "Food");
        let food: Vec<(&str, Option<String>)> = all.into_iter().map(|(item, id)| (item, id.filter(|_| kinds.next().unwrap_or(false)))).collect();
        let fills = bridge.ask(&food.iter().filter_map(|(_, id)| id.as_ref()).map(|id| Ask::get(id, &["RestoreSatiety"])).collect::<Vec<_>>())?;
        let mut fills = fills.iter().map(|v| v[0].int());
        self.fills.extend(food.into_iter().map(|(item, id)| (item.to_string(), id.and_then(|_| fills.next()).unwrap_or(0))));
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
        let row = json!({"TypeA": "Pal", "Material1_Id": "Wood", "Material1_Count": 8, "Material2_Id": "None", "Material2_Count": 0, "Material3_Id": "Stone", "Material3_Count": 3, "bIsInstallOnlyOnBase": true});
        assert_eq!(Cost::read(&row), Some(Cost { needs: vec![("Wood".into(), 8), ("Stone".into(), 3)], tab: "Pal".into(), floor: true, batch: 0 }));
        let parts = Cost { batch: 5, ..Cost::default() };
        assert_eq!((parts.goes(10), parts.goes(11), Cost::default().goes(3)), (2, 3, 3));
        assert_eq!(Cost::read(&Value::Null), None);
    }
}
