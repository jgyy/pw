//! What the character knows of itself and of what is about it: health, hunger, the pack, the Pals near by.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Thing};
use crate::bridge::{Ask, Bridge, BridgeError};

/// The class of the player's own character.
pub const BODY: &str = "PalPlayerCharacter";
/// Where a character's own numbers are.
pub const PARAMETER: &str = "CharacterParameterComponent.IndividualParameter";
/// The game's health is counted in thousandths.
pub const HEALTH_UNIT: f64 = 1000.0;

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
    /// how much it can carry, by weight
    pub bears: f64,
    /// how much breath it has to run and climb with, of 1
    pub stamina: f64,
    /// whether it holds on to a wall, climbing
    pub climbing: bool,
    /// whether it swims
    pub swimming: bool,
    /// whether it is in the air
    pub falling: bool,
    /// whether it hangs on its glider
    pub gliding: bool,
    /// whether it has a glider to open
    pub glides: bool,
    /// which way the view looks: yaw and pitch, in degrees
    pub view: [f64; 2],
    /// what the game offers it to take or use where it stands, if anything, and that thing's class
    pub offered: Option<(String, String)>,
    /// whether it has no health left
    pub down: bool,
    /// whether the cold gets at it: at night it does wherever nothing warms it, and takes its health and its food
    pub cold: bool,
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
    /// how much health a second of its blows takes, in points, by the best it has to strike with (0: not looked at)
    pub tells: f64,
    /// how many Pals in good health go with it
    pub backed: usize,
    /// the most of its health that it lost at one blow in this fight, of 1
    pub sore: f64,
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
            "CharacterMovement".to_string(),
            "CharacterParameterComponent".to_string(),
            "InteractComponent.TargetInteractiveObject".to_string(),
            "Controller.ControlRotation".to_string(),
            "BP_GliderComponent".to_string(),
            "PalBodyTemperature.TemperatureInfo".to_string(),
        ];
        let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
        let Some(body) = bridge.find(BODY, &paths, None)?.into_iter().next() else { return Ok(None) };
        let (Some(at), Some(parameter), Some(pack)) = (Place::read(body.value(0)), reference(body.value(6)), reference(body.value(7))) else { return Ok(None) };
        let (movement, own) = (reference(body.value(11)).unwrap_or_default(), reference(body.value(12)).unwrap_or_default());
        let offered = reference(body.value(13));
        let more = bridge.ask(&[
            Ask::call(&parameter, "GetMaxHP", Value::Null),
            Ask::call(&pack, "GetNowItemWeight", Value::Null),
            Ask::call(&pack, "GetMaxItemWeight", Value::Null),
            Ask::call(&movement, "IsClimbing", Value::Null),
            Ask::call(&own, "GetSP", Value::Null),
            Ask::call(&own, "GetMaxSP", Value::Null),
            Ask::call(offered.as_deref().unwrap_or_default(), "GetOwner", Value::Null),
            Ask::call(&movement, "IsSwimming", Value::Null),
            Ask::call(&movement, "IsFalling", Value::Null),
            Ask::call(&movement, "IsGliding", Value::Null),
            Ask::call(reference(body.value(15)).as_deref().unwrap_or_default(), "IsEquipGlider", Value::Null),
        ])?;
        let [most, load, bears] = [0, 1, 2].map(|i| more[i]["return"].float());
        let health = body.value(1).float() / HEALTH_UNIT;
        Ok(Some(Me {
            at,
            health: health / most.max(1.0),
            food: body.value(2).float() / body.value(3).float().max(1.0),
            level: body.value(4).int(),
            points: body.value(5).int(),
            load: load / bears.max(1.0),
            bears,
            stamina: more[4]["return"]["Value"].float() / more[5]["return"]["Value"].float().max(1.0),
            climbing: more[3]["return"].flag(),
            swimming: more[7]["return"].flag(),
            falling: more[8]["return"].flag(),
            gliding: more[9]["return"].flag(),
            glides: more[10]["return"].flag(),
            view: ["Yaw", "Pitch"].map(|name| body.value(14)[name].float()),
            offered: reference(&more[6]["return"]).map(|id| (id, more[6]["return"]["class"].s().to_string())),
            down: health <= 0.0,
            cold: body.value(16)["CurrentBodyState"].s() == "Cold",
            parameter,
            pack,
            technology: reference(body.value(8)).unwrap_or_default(),
            builder: reference(body.value(9)).unwrap_or_default(),
            shooter: reference(body.value(10)).unwrap_or_default(),
            tells: 0.0,
            backed: 0,
            sore: 0.0,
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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slot {
    /// the place
    pub id: String,
    /// the item's id (`Wood`)
    pub item: String,
    /// how many
    pub count: i64,
    /// which part of the pack it is in (`Common`, `WeaponLoadout`, ...)
    pub part: &'static str,
    /// how worn it is: 0 as new, 1 broken (0 as well for what does not wear)
    pub worn: f64,
}

/// What the character carries.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bag {
    /// the places with something in them
    pub slots: Vec<Slot>,
    /// how many places there are still with nothing in them (none: it was not looked)
    pub free: Option<usize>,
    /// how many of an item lie in the camp's chests, out in the land as they were when it was last there: what is made there takes from them
    pub stored: BTreeMap<String, i64>,
}

/// The parts of the pack looked into.
const PARTS: [&str; 5] = ["Common", "Essential", "WeaponLoadout", "PlayerEquipArmor", "FoodEquip"];
/// What is repaired, by a part of its name: one of each has to be whole.
const WEARS: [&str; 4] = ["Axe", "Pickaxe", "Armor", "Helm"];
/// What it strikes with, the worst first: the best of them has to be whole.
const STRIKES: [&str; 6] = ["Bat", "Spear", "Bat2", "Spear_2", "BronzeSword", "Sword"];

/// What is in a place of the pack, by what the game tells of it, and of how worn that is (nothing of what does not wear).
fn slot((part, id): (&'static str, String), v: &Value, wear: &Value) -> Slot {
    let worn = if wear[1].float() > 0.0 { 1.0 - wear[0].float() / wear[1].float() } else { 0.0 };
    Slot { id, item: v[0].s().to_string(), count: v[1].int(), part, worn }
}

impl Bag {
    /// Looks into the pack.
    pub fn look(bridge: &Bridge, me: &Me) -> Result<Bag, BridgeError> {
        let asks: Vec<Ask> = PARTS.iter().map(|part| Ask::call(&me.pack, "TryGetContainerFromInventoryType", json!({ "inventoryType": part }))).collect();
        let held: Vec<(&str, String)> = PARTS.iter().copied().zip(bridge.ask(&asks)?).filter_map(|(part, v)| Some((part, reference(&v["OutContainer"])?))).collect();
        let arrays = bridge.ask(&held.iter().map(|(_, id)| Ask::get(id, &["ItemSlotArray"])).collect::<Vec<_>>())?;
        let places: Vec<(&str, String)> = held.iter().zip(&arrays).flat_map(|((part, _), all)| all[0].list().iter().filter_map(reference).map(|id| (*part, id)).collect::<Vec<_>>()).collect();
        // (How worn it is, is asked by itself: an egg knows nothing of that, and with one thing asked that it has not got there is no answer
        // to any of it. Its place would look empty.)
        let about = |get: &'static [&'static str]| places.iter().map(move |(_, id)| Ask::get(id, get));
        let mut told = bridge.ask(&about(&["ItemId.StaticId", "StackCount"]).chain(about(&["DynamicItemData.Durability", "DynamicItemData.MaxDurability"])).collect::<Vec<_>>())?;
        let wear = told.split_off(places.len().min(told.len()));
        let (slots, empty): (Vec<Slot>, Vec<Slot>) = places.into_iter().zip(told).zip(wear).map(|((place, v), wear)| slot(place, &v, &wear)).partition(|s| s.count > 0);
        let free = empty.iter().filter(|s| s.part == PARTS[0]).count();
        Ok(Bag { slots, free: Some(free), stored: BTreeMap::new() })
    }

    /// Counts what lies in the chests of the camp the character is at.
    pub fn look_into_chests(&mut self, bridge: &Bridge, me: &Me, items: &[&str]) -> Result<(), BridgeError> {
        let count = |item: &&str| Ask::call("default:PalItemUtility", "CountLocalPlayerInsideBaseCampItemNum64", json!({ "WorldContextObject": me.body, "StaticItemId": item }));
        let told = bridge.ask(&items.iter().map(count).collect::<Vec<_>>())?;
        self.stored = items.iter().zip(told).map(|(item, v)| (item.to_lowercase(), v["return"].int())).collect();
        Ok(())
    }

    /// How many of an item there are to make something of: in the pack, and in the chests at hand.
    pub fn stock(&self, item: &str) -> i64 {
        self.count(item) + self.stored.get(&item.to_lowercase()).copied().unwrap_or(0)
    }

    /// How many of an item there are in all (the game does not tell capitals apart in its names).
    pub fn count(&self, item: &str) -> i64 {
        self.slots.iter().filter(|s| s.item.eq_ignore_ascii_case(item)).map(|s| s.count).sum()
    }

    /// How many spheres of any kind there are.
    pub fn spheres(&self) -> i64 {
        self.slots.iter().filter(|s| s.item.starts_with("PalSphere")).map(|s| s.count).sum()
    }

    /// Whether something the character needs is worn by more than so much, of 1, and it has no other as good: all its axes, say.
    /// (Of what it strikes with the best one counts: with a plain bat for a broken good one a fight takes twice as long.)
    pub fn worn(&self, over: f64) -> bool {
        let all_worn = |mut all: std::iter::Peekable<&mut dyn Iterator<Item = &Slot>>| all.peek().is_some() && all.all(|s| s.worn > over);
        let best = STRIKES.iter().rfind(|what| self.count(what) > 0);
        let mut strikes = self.slots.iter().filter(|s| best.is_some_and(|best| s.item.eq_ignore_ascii_case(best)));
        let strikes: &mut dyn Iterator<Item = &Slot> = &mut strikes;
        WEARS.iter().any(|kind| {
            let mut of_kind = self.slots.iter().filter(|s| s.item.contains(kind));
            let of_kind: &mut dyn Iterator<Item = &Slot> = &mut of_kind;
            all_worn(of_kind.peekable())
        }) || all_worn(strikes.peekable())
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
    /// whether it is fighting
    pub fights: bool,
    /// whether it is about to blow itself up
    pub lit: bool,
}

/// How the names of the kinds begin that are out to kill: a good deal stronger than others of their level, and no sphere holds them.
pub const PREDATOR: &str = "PREDATOR_";
/// How the names of the kinds begin that are bosses out in the land.
const CHIEF: &str = "BOSS_";
/// How the names of the kinds begin that are bosses in a tower.
pub const TOWERS: &str = "GYM_";

/// The kinds that run up to whom they fight and blow themselves up, which nobody near survives.
const BOMBS: [&str; 1] = ["ColorfulBird"];

/// What the kinds of people begin with who shoot at whom they see: the gangs' and the cults'.
const ARMED: [&str; 6] = ["Hunter_", "Believer_", "FireCult_", "Scientist_", "Male_Soldier", "Female_Soldier"];

impl Other {
    /// Whether it is one of a gang: they keep together, and shoot at whom they see.
    pub fn armed(&self) -> bool {
        self.person && !self.owned && ARMED.iter().any(|kind| self.kind.starts_with(kind))
    }

    /// Whether it is a predator: one that comes after whoever it sees, strikes several times as hard as others of its level, and is
    /// beaten or got away from, but never caught.
    pub fn predator(&self) -> bool {
        self.kind.starts_with(PREDATOR)
    }

    /// Whether it is one of the great ones out in the land, who come to the help of the small ones of their kind about them.
    pub fn chief(&self) -> bool {
        self.kind.starts_with(CHIEF)
    }

    /// Whether it is a boss at all, out in the land or in a tower: what it does costs half of somebody's health at a time.
    pub fn boss(&self) -> bool {
        self.chief() || self.kind.starts_with(TOWERS)
    }

    /// Whether it is one that blows itself up.
    pub fn bomb(&self) -> bool {
        !self.owned && (self.lit || BOMBS.contains(&self.kind.as_str()))
    }
}

/// Reads a character found by [`others`].
fn read(t: &Thing) -> Option<Other> {
    let (owner, does) = (t.value(4), t.value(9)["class"].s());
    Some(Other {
        at: Place::read(t.value(0))?,
        kind: t.value(1).s().to_string(),
        level: t.value(2).int(),
        health: t.value(3).float() / HEALTH_UNIT,
        parameter: reference(t.value(6))?,
        person: t.class.contains("NPC") || t.class.contains("Male") || t.class.contains("Female"),
        fights: t.value(8).flag(),
        lit: does.contains("Action_SelfDestruct"),
        // (One that works at a camp has no owner any more, but it had one. One in a gang's cage is the gang's.)
        owned: !t.value(7).list().is_empty() || does.contains("CapturedCage") || ["A", "B", "C", "D"].iter().any(|part| owner[*part].int() != 0),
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
        "bIsBattleMode".to_string(),
        "ActionComponent.CurrentAction".to_string(),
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
    fn who_is_a_danger_is_told_by_its_name() {
        let of = |kind: &str| Other { kind: kind.into(), ..Other::default() };
        assert!(of("BOSS_KingAlpaca").chief() && !of("KingAlpaca").chief() && !of("PREDATOR_Boar").chief());
        assert!(of("GYM_LilyQueen").boss() && !of("GYM_LilyQueen").chief() && of("BOSS_KingAlpaca").boss() && !of("KingAlpaca").boss());
        assert!(of("PREDATOR_Boar").predator() && !of("BOSS_KingAlpaca").predator());
    }

    #[test]
    fn a_bag_adds_up_its_stacks() {
        let slot = |item: &str, count| Slot { item: item.into(), count, ..Slot::default() };
        let bag = Bag { slots: vec![slot("Wood", 5), slot("Stone", 2), slot("Wood", 7)], ..Bag::default() };
        assert_eq!((bag.count("Wood"), bag.count("Fiber")), (12, 0));
        assert_eq!(bag.all().into_iter().collect::<Vec<_>>(), [("Stone", 2), ("Wood", 12)]);
    }

    #[test]
    fn a_tool_is_broken_when_there_is_no_whole_one() {
        let bag = |all: &[(&str, f64)]| Bag { slots: all.iter().map(|(item, worn)| Slot { item: item.to_string(), count: 1, worn: *worn, ..Slot::default() }).collect(), ..Bag::default() };
        assert!(!bag(&[("Axe_Tier_00", 0.5), ("Bat", 1.0), ("Bat2", 0.0), ("Wood", 0.0)]).worn(0.9), "there is a better one");
        assert!(bag(&[("Bat", 0.0), ("Bat2", 1.0)]).worn(0.9), "the best one is broken");
        assert!(bag(&[("Axe_Tier_00", 1.0), ("Pickaxe_Tier_00", 0.0)]).worn(0.9));
        assert!(bag(&[("ClothArmor", 0.5)]).worn(0.4) && !bag(&[("ClothArmor", 0.5)]).worn(0.9));
        assert!(!bag(&[]).worn(0.9), "what is not there is made, not repaired");
    }

    #[test]
    fn a_pal_at_work_in_a_camp_is_not_wild() {
        let nobody = json!({"A": 0, "B": 0, "C": 0, "D": 0});
        let pal = |owner: Value, before: Value| {
            let get = json!([{"X": 1.0, "Y": 2.0, "Z": 3.0}, "SheepBall", 2, 540000, owner, false, {"ref": "2.2.2"}, before, true]);
            read(&crate::bridge::model::things(&json!([{"ref": "1.1.1", "class": "BP_SheepBall_C", "get": get}]))[0]).unwrap()
        };
        assert!(!pal(nobody.clone(), json!([])).owned);
        assert!(pal(json!({"A": 0, "B": 0, "C": 0, "D": 1}), json!([])).owned, "in the party");
        assert!(pal(nobody.clone(), json!([{"A": 0, "B": 0, "C": 0, "D": 1}])).owned, "at work");
        assert_eq!((pal(nobody.clone(), json!([])).health, pal(nobody, json!([])).fights), (540.0, true));
    }

    #[test]
    fn an_egg_is_seen_in_the_pack_though_it_does_not_wear() {
        let place = || ("Common", "1.2.3".to_string());
        let egg = slot(place(), &json!(["PalEgg_Dragon_05", 1]), &json!({ "error": "there is no Durability" }));
        assert_eq!((egg.item.as_str(), egg.count, egg.worn), ("PalEgg_Dragon_05", 1, 0.0));
        assert!((slot(place(), &json!(["Axe", 1]), &json!([30.0, 120.0])).worn - 0.75).abs() < 1e-9);
    }
}
