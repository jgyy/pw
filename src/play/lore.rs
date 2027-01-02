//! What the character knows to make and what it takes: the technologies learnt, the points to learn more, and what each
//! recipe and building costs (read from the game's own tables, so that a world with other settings is right too).

use std::collections::{BTreeSet, HashMap};

use serde_json::{json, Value};

use super::senses::Me;
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError};

/// The technologies in the order they are learnt: what the plan makes and builds (see `goals`), and then whatever else is of use, so that
/// no points are left lying about. (Those for what bosses drop are paid with points of their own.)
const ORDER: [&str; 75] = [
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
    "SkillUnlock_Carbunclo",
    "Product_StationDeforest",
    "Product_StonePit",
    "MonsterFarm",
    "Product_Ingot_Grade_01_Copper",
    "Product_Pickaxe_Grade_02",
    "Product_Axe_Grade_02",
    "Battle_Helm_Grade_02_Fur",
    "Battle_Armor_Grade_02_Fur",
    "Spear_2",
    "BronzeSword",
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
    "BreedFarm",
    "Special_HatchingPalEgg",
    "Special_PalRankUp",
    "Altar",
    "UnlockEquipmentSlot_Weapon_01",
    "Battle_Glider_Grade_02",
    "Battle_Armor_Grade_03_Copper",
    "Battle_Helm_Grade_03_Copper",
    "Special_PalSphere_Grade_04",
    "Infra_ElectricGenerator_Grade_01",
    "Shield_03",
    "Battle_MeleeWeapon_Sword",
    "Product_Ingot_Grade_02_Iron",
    "Product_Axe_Grade_03",
    "Product_Pickaxe_Grade_03",
    "Spear_3",
    "AdditionalInventory_001",
    "Infra_PalBed_Grade_02",
    "PalMedicineBox",
    "SkillUnlock_Garm",
    "SkillUnlock_Deer",
    "SkillUnlock_HawkBird",
    "SkillUnlock_Monkey",
    "AutoMealPouch_Tier1",
    "AutoMealPouch_Tier2",
    "AutoMealPouch_Tier3",
    "BaseCampWorkHard",
    "BaseCampWorkHard02",
    "FishingRod_02_1",
    "FishingPond1",
    "Product_Factory_Hard_Grade_02",
    "Special_SphereFactory_Black_Grade_02",
    "Polymer",
    "Battle_RangeWeapon_BowGun",
    "Product_CopperPit",
    "GrapplingGun",
    "GrapplingGun2",
    "GrapplingGun3",
    "Unlock_Picking_Tier1",
    "Unlock_Picking_Tier2",
    "Battle_Armor_Grade_03_Copper_Heat",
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

/// What a technology takes to be learnt.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Price {
    /// whether the game lets it be learnt
    open: bool,
    /// whether something else has to be done first: a boss beaten, or another technology learnt
    later: bool,
    /// the level of the character from which it can be
    level: i64,
    /// how many points
    points: i64,
    /// whether those are the ones that bosses give
    boss: bool,
}

impl Price {
    /// Reads the game's row of a technology.
    fn read(open: bool, row: &Value) -> Price {
        let needs = ["RequireDefeatTowerBoss", "RequireDefeatUltraTowerBoss", "RequireTechnology", "RequireResearchId"];
        let later = !open && needs.iter().any(|need| !["", "None"].contains(&row[*need].s()));
        Price { open, later, level: row["LevelCap"].int_or(99), points: row["Cost"].int_or(99), boss: row["IsBossTechnology"].flag() }
    }
}

/// The technology to learn next, of those with points of either sort: the first within reach of the level, which is saved up for rather
/// than passed over for a cheaper one.
fn affords(all: &[(&'static str, Price)], level: i64, points: (i64, i64)) -> Option<&'static str> {
    [(false, points.0), (true, points.1)].into_iter().find_map(|(boss, points)| {
        let first = all.iter().find(|(_, price)| price.boss == boss && !price.later && price.level <= level);
        first.filter(|(_, price)| price.open && price.points <= points).map(|(name, _)| *name)
    })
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
    /// how much each of those weighs
    pub weighs: HashMap<String, f64>,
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
        let told = bridge.get(&me.technology, &["UnlockedTechnologyNameArray", "TechnologyPoint", "bossTechnologyPoint"])?;
        self.known = told[0].list().iter().map(|v| v.s().to_string()).collect();
        self.next = None;
        let points = (told[1].int(), told[2].int());
        if points.0 > 0 || points.1 > 0 {
            let left: Vec<&'static str> = wanted.iter().copied().chain(ORDER).filter(|t| !self.known.contains(*t)).collect();
            let ask = |t: &&str| {
                [Ask::call(&me.technology, "IsUnlockableRecipeTechnology", json!({ "technologyName": t })), Ask::call(&me.technology, "GetTechlonogyBaseData", json!({ "technologyName": t }))]
            };
            let answers = bridge.ask(&left.iter().flat_map(ask).collect::<Vec<_>>())?;
            let all: Vec<(&'static str, Price)> = left.into_iter().zip(answers.chunks(2).map(|v| Price::read(v[0]["return"].flag(), &v[1]["return"]))).collect();
            self.next = affords(&all, me.level, points);
        }
        Ok(())
    }

    /// Looks up how much each of these items fills the stomach and weighs, but for those that were.
    pub fn taste<'a>(&mut self, bridge: &Bridge, items: impl Iterator<Item = &'a str>) -> Result<(), BridgeError> {
        let new: BTreeSet<&str> = items.filter(|item| !self.fills.contains_key(*item)).collect();
        if new.is_empty() {
            return Ok(());
        }
        let found = bridge.ask(&new.iter().map(|item| Ask::call("first:PalItemIDManager", "GetStaticItemData", json!({ "StaticItemId": item }))).collect::<Vec<_>>())?;
        let all: Vec<(&str, Option<String>)> = new.into_iter().zip(found.iter().map(|v| reference(&v["return"]))).collect();
        let told = bridge.ask(&all.iter().filter_map(|(_, id)| id.as_ref()).map(|id| Ask::get(id, &["TypeA", "Weight"])).collect::<Vec<_>>())?;
        self.weighs.extend(all.iter().filter(|(_, id)| id.is_some()).zip(&told).map(|((item, _), v)| (item.to_string(), v[1].float())));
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
    fn points_of_either_sort_are_spent() {
        let price = |level: i64, points: i64, boss: bool| Price { open: true, later: false, level, points, boss };
        let farm = Price { open: false, later: true, ..price(10, 2, true) };
        let all = [("Lab", price(19, 2, false)), ("Farm", farm), ("Armor", price(15, 3, false)), ("Saddle", price(9, 1, false)), ("Egg", price(10, 1, true))];
        assert_eq!(affords(&all, 16, (4, 5)), Some("Armor"), "what the level does not reach is passed over");
        assert_eq!(affords(&all, 16, (1, 5)), Some("Egg"), "the one is saved up for, and the other sort spent meanwhile");
        assert_eq!(affords(&all, 16, (1, 0)), None);
        let row = json!({"LevelCap": 19, "Cost": 2, "IsBossTechnology": true, "RequireDefeatTowerBoss": "ForestBoss", "RequireTechnology": "None"});
        assert_eq!(Price::read(false, &row), Price { open: false, later: true, level: 19, points: 2, boss: true });
    }

    #[test]
    fn costs_are_read_from_the_game_s_rows() {
        let row = json!({"TypeA": "Pal", "Material1_Id": "Wood", "Material1_Count": 8, "Material2_Id": "None", "Material2_Count": 0, "Material3_Id": "Stone", "Material3_Count": 3, "bIsInstallOnlyOnBase": true});
        assert_eq!(Cost::read(&row), Some(Cost { needs: vec![("Wood".into(), 8), ("Stone".into(), 3)], tab: "Pal".into(), floor: true, batch: 0 }));
        let parts = Cost { batch: 5, ..Cost::default() };
        assert_eq!((parts.goes(10), parts.goes(11), Cost::default().goes(3)), (2, 3, 3));
        assert_eq!(Cost::read(&Value::Null), None);
    }
}
