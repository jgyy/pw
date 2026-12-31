//! What the character knows of itself and of what is about it: health, hunger, the pack, the Pals near by.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Thing};
use crate::bridge::{Ask, Bridge, BridgeError};

/// The class of the player's own character.
pub const BODY: &str = "PalPlayerCharacter";
/// Where a character's own numbers are.
const PARAMETER: &str = "CharacterParameterComponent.IndividualParameter";
/// The game's health is counted in thousandths.
const HEALTH_UNIT: f64 = 1000.0;

/// The character, as it is at one moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Me {
    /// the character
    pub body: String,
    /// where it stands
    pub at: Place,
    /// its health, of 1
    pub health: f64,
    /// how full its stomach is, of 1
    pub food: f64,
    /// its level
    pub level: i64,
    /// points to spend on its own strength
    pub points: i64,
    /// how much of what it can carry it carries, of 1 (more: too much)
    pub load: f64,
    /// whether it has no health left
    pub down: bool,
    /// its own numbers
    pub parameter: String,
    /// its pack
    pub pack: String,
    /// what it knows to make
    pub technology: String,
    /// what it builds with
    pub builder: String,
    /// what it holds and shoots with
    pub shooter: String,
}

impl Me {
    /// Looks at the character; none while there is none (a menu, a loading screen).
    pub fn look(bridge: &Bridge) -> Result<Option<Me>, BridgeError> {
        let save = |name: &str| format!("{PARAMETER}.SaveParameter.{name}");
        let paths = [
            "RootComponent.RelativeLocation".to_string(),
            save("Hp.Value"),
            save("FullStomach"),
            save("MaxFullStomach"),
            save("Level"),
            save("UnusedStatusPoint"),
            PARAMETER.to_string(),
            "PlayerState.InventoryData".to_string(),
            "PlayerState.TechnologyData".to_string(),
            "BuilderComponent".to_string(),
            "ShooterComponent".to_string(),
        ];
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let Some(body) = bridge.find(BODY, &paths, None)?.into_iter().next() else { return Ok(None) };
        let (Some(at), Some(parameter), Some(pack)) = (Place::read(body.value(0)), reference(body.value(6)), reference(body.value(7))) else { return Ok(None) };
        let more = bridge.ask(&[Ask::call(&parameter, "GetMaxHP", Value::Null), Ask::call(&pack, "GetNowItemWeight", Value::Null), Ask::call(&pack, "GetMaxItemWeight", Value::Null)])?;
        let more: Vec<f64> = more.iter().map(|v| v["return"].float()).collect();
        let [most, load, bears] = more[..] else { return Ok(None) };
        let health = body.value(1).float() / HEALTH_UNIT;
        Ok(Some(Me {
            at,
            health: health / most.max(1.0),
            food: body.value(2).float() / body.value(3).float().max(1.0),
            level: body.value(4).int(),
            points: body.value(5).int(),
            load: load / bears.max(1.0),
            down: health <= 0.0,
            parameter,
            pack,
            technology: reference(body.value(8)).unwrap_or_default(),
            builder: reference(body.value(9)).unwrap_or_default(),
            shooter: reference(body.value(10)).unwrap_or_default(),
            body: body.id,
        }))
    }
}

impl std::fmt::Display for Me {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "level {}, health {:.0}%, food {:.0}%, load {:.0}%, at {:.0} {:.0} {:.0}", self.level, self.health * 100.0, self.food * 100.0, self.load * 100.0, self.at.x, self.at.y, self.at.z)
    }
}

/// A place in the pack with something in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Slot {
    /// the place
    pub id: String,
    /// the item's id (`Wood`)
    pub item: String,
    /// how many
    pub count: i64,
    /// which part of the pack it is in (`Common`, `WeaponLoadout`, ...)
    pub part: &'static str,
}

/// What the character carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bag {
    /// the places with something in them
    pub slots: Vec<Slot>,
}

/// The parts of the pack looked into.
const PARTS: [&str; 5] = ["Common", "Essential", "WeaponLoadout", "PlayerEquipArmor", "FoodEquip"];

impl Bag {
    /// Looks into the pack.
    pub fn look(bridge: &Bridge, me: &Me) -> Result<Bag, BridgeError> {
        let asks: Vec<Ask> = PARTS.iter().map(|part| Ask::call(&me.pack, "TryGetContainerFromInventoryType", json!({ "inventoryType": part }))).collect();
        let held: Vec<(&str, String)> = PARTS.iter().copied().zip(bridge.ask(&asks)?).filter_map(|(part, v)| Some((part, reference(&v["OutContainer"])?))).collect();
        let arrays = bridge.ask(&held.iter().map(|(_, id)| Ask::get(id, &["ItemSlotArray"])).collect::<Vec<_>>())?;
        let places: Vec<(&str, String)> = held.iter().zip(&arrays).flat_map(|((part, _), all)| all[0].list().iter().filter_map(reference).map(|id| (*part, id)).collect::<Vec<_>>()).collect();
        let told = bridge.ask(&places.iter().map(|(_, id)| Ask::get(id, &["ItemId.StaticId", "StackCount"])).collect::<Vec<_>>())?;
        let slot = |((part, id), v): ((&'static str, String), Value)| Slot { id, item: v[0].s().to_string(), count: v[1].int(), part };
        Ok(Bag { slots: places.into_iter().zip(told).map(slot).filter(|s| s.count > 0).collect() })
    }

    /// How many of an item there are in all (the game does not tell capitals apart in its names).
    pub fn count(&self, item: &str) -> i64 {
        self.slots.iter().filter(|s| s.item.eq_ignore_ascii_case(item)).map(|s| s.count).sum()
    }

    /// How many spheres of any kind there are.
    pub fn spheres(&self) -> i64 {
        self.slots.iter().filter(|s| s.item.starts_with("PalSphere")).map(|s| s.count).sum()
    }

    /// Everything carried, by item.
    pub fn all(&self) -> BTreeMap<&str, i64> {
        let mut all = BTreeMap::new();
        for slot in &self.slots {
            *all.entry(slot.item.as_str()).or_insert(0) += slot.count;
        }
        all
    }
}

/// A character near by: a Pal, or a person.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Other {
    /// the character
    pub id: String,
    /// what it is (`SheepBall`)
    pub kind: String,
    /// where it stands
    pub at: Place,
    /// its level
    pub level: i64,
    /// its health, in points
    pub health: f64,
    /// its own numbers
    pub parameter: String,
    /// whether it is a person rather than a Pal
    pub person: bool,
    /// whether it belongs to somebody, or to somebody's camp
    pub owned: bool,
}

/// Reads a character found by [`others`].
fn read(t: &Thing) -> Option<Other> {
    let owner = t.value(4);
    Some(Other {
        at: Place::read(t.value(0))?,
        kind: t.value(1).s().to_string(),
        level: t.value(2).int(),
        health: t.value(3).float() / HEALTH_UNIT,
        parameter: reference(t.value(6))?,
        person: t.class.contains("NPC") || t.class.contains("Male") || t.class.contains("Female"),
        // (One that works at a camp has no owner any more, but it had one.)
        owned: !t.value(7).list().is_empty() || ["A", "B", "C", "D"].iter().any(|part| owner[*part].int() != 0),
        id: t.id.clone(),
    })
}

/// The characters within `reach` of a place, the nearest first (the player's own left out).
pub fn others(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Other>, BridgeError> {
    let save = |name: &str| format!("{PARAMETER}.SaveParameter.{name}");
    let paths = [
        "RootComponent.RelativeLocation".to_string(),
        save("CharacterID"),
        save("Level"),
        save("Hp.Value"),
        save("OwnerPlayerUId"),
        save("IsPlayer"),
        PARAMETER.to_string(),
        save("OldOwnerPlayerUIds"),
    ];
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let mut all: Vec<Other> = bridge.find("PalCharacter", &paths, Some([at.x, at.y, at.z, reach]))?.iter().filter(|t| !t.value(5).flag()).filter_map(read).filter(|o| o.health > 0.0).collect();
    all.sort_by(|a, b| at.far(a.at).total_cmp(&at.far(b.at)));
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bag_adds_up_its_stacks() {
        let slot = |item: &str, count| Slot { id: String::new(), item: item.into(), count, part: "Common" };
        let bag = Bag { slots: vec![slot("Wood", 5), slot("Stone", 2), slot("Wood", 7)] };
        assert_eq!((bag.count("Wood"), bag.count("Fiber")), (12, 0));
        assert_eq!(bag.all().into_iter().collect::<Vec<_>>(), [("Stone", 2), ("Wood", 12)]);
    }

    #[test]
    fn a_pal_at_work_in_a_camp_is_not_wild() {
        let nobody = json!({"A": 0, "B": 0, "C": 0, "D": 0});
        let pal = |owner: Value, before: Value| {
            let get = json!([{"X": 1.0, "Y": 2.0, "Z": 3.0}, "SheepBall", 2, 540000, owner, false, {"ref": "2.2.2"}, before]);
            read(&crate::bridge::model::things(&json!([{"ref": "1.1.1", "class": "BP_SheepBall_C", "get": get}]))[0]).unwrap()
        };
        assert!(!pal(nobody.clone(), json!([])).owned);
        assert!(pal(json!({"A": 0, "B": 0, "C": 0, "D": 1}), json!([])).owned, "in the party");
        assert!(pal(nobody.clone(), json!([{"A": 0, "B": 0, "C": 0, "D": 1}])).owned, "at work");
        assert_eq!(pal(nobody, json!([])).health, 540.0);
    }
}
