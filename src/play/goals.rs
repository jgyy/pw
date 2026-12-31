//! What matters most, given how the character is, what it carries and knows, and what is about it: a plan of things to
//! make and build in order, with eating, learning and catching Pals in between.

use super::camp::{Building, Camp, Making};
use super::lore::Lore;
use super::senses::{Bag, Me, Other};
use crate::bridge::model::Place;

/// Something to be done.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// eat what is in this place of the pack
    Eat(String),
    /// spend a point on the character's own strength
    Grow,
    /// learn a technology
    Learn(&'static str),
    /// finish a building, or what a bench is making
    Work(Building),
    /// make so many of an item at a bench
    Make(&'static str, i64, Building),
    /// put up a building
    Build(&'static str),
    /// send a Pal to work at the camp
    Station(Building),
    /// raise the camp's level
    Upgrade(Building),
    /// get back what was dropped where the character died
    Fetch(Place),
    /// catch a Pal
    Catch(Other),
    /// gather whatever is nearest of these
    Gather(Vec<&'static str>),
}

impl std::fmt::Display for Goal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Goal::Eat(_) => write!(f, "eating"),
            Goal::Grow => write!(f, "growing stronger"),
            Goal::Learn(what) => write!(f, "learning {what}"),
            Goal::Work(at) => write!(f, "working at the {}", at.what),
            Goal::Make(what, n, _) => write!(f, "making {n} {what}"),
            Goal::Build(what) => write!(f, "building a {what}"),
            Goal::Station(_) => write!(f, "sending a Pal to work"),
            Goal::Upgrade(_) => write!(f, "raising the camp's level"),
            Goal::Fetch(_) => write!(f, "getting back what was dropped"),
            Goal::Catch(pal) => write!(f, "catching a {} of level {}", pal.kind, pal.level),
            Goal::Gather(what) => write!(f, "gathering {}", what.join(", ")),
        }
    }
}

/// A thing the plan wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// a building near the camp
    Built(&'static str),
    /// at least so many of an item in the pack; when fewer, as many more as the second number are made
    Kept(&'static str, i64, i64),
}

/// The plan, each with the technology it takes (empty: none).
const PLAN: [(Want, &str); 17] = [
    (Want::Built("Workbench"), "Workbench"),
    (Want::Kept("Axe_Tier_00", 1, 1), "Product_Axe_Grade_01"),
    (Want::Kept("Pickaxe_Tier_00", 1, 1), "Product_Pickaxe_Grade_01"),
    (Want::Kept("Bat", 1, 1), "Battle_MeleeWeapon_Bat"),
    (Want::Built("PalBoxV2"), "PalBox"),
    (Want::Built("ItemChest"), "Infra_ItemChest_Grade_01"),
    (Want::Kept("PalSphere", 1, 5), ""),
    (Want::Built("CampFire"), "Product_Cooking_Grade_01"),
    (Want::Built("MedicalPalBed_02"), "Infra_PalBed_Grade_01"),
    (Want::Built("PlayerBed_02"), "Infra_PlayerBed_Grade_01"),
    (Want::Kept("ClothArmor", 1, 1), "Battle_Armor_Grade_01_Cloth"),
    (Want::Built("PalFoodBox"), "PalFoodBox"),
    (Want::Built("FarmBlockV2_Berries"), "Product_Farm_Berries"),
    (Want::Kept("Shield_01", 1, 1), "Shield_01"),
    (Want::Built("StationDeforest2"), "Product_StationDeforest"),
    (Want::Built("StonePit"), "Product_StonePit"),
    (Want::Kept("Bat2", 1, 1), "Battle_MeleeWeapon_Bat2"),
];
/// Materials that are made of others (all at the bench).
const MADE: [&str; 1] = ["cloth"];

/// What comes straight from the land, and what is gathered to get it (fiber comes with a tree's wood, seeds with
/// berries). Wool and leather are not here: they come with the Pals that are caught.
const RAW: [(&str, &str); 7] =
    [("Wood", "Wood"), ("Stone", "Stone"), ("Pal_crystal_S", "Pal_crystal_S"), ("Berries", "Berries"), ("CopperOre", "CopperOre"), ("Fiber", "Wood"), ("BerrySeeds", "Berries")];
/// What is worth a stop whenever something is being gathered.
const EXTRA: [&str; 6] = ["Chest", "Relic", "Statue", "Egg", "Note", "PalSphere"];
/// What can be eaten as it is, the best first.
const FOOD: [&str; 7] = ["Pan", "BakedBerries", "BakedMeat_SheepBall", "BakedMeat_ChickenPal", "Berries", "Mushroom", "Baked_Mushroom"];
/// The share of a full stomach under which the character eats, and under which food comes before all else.
const HUNGRY: (f64, f64) = (0.55, 0.3);
/// The heart of the camp.
const PALBOX: &str = "PalBoxV2";
/// Where things are made.
const BENCH: &str = "Workbench";
/// The load, as a share of what can be carried, over which no more is gathered than a plan needs.
const LADEN: f64 = 0.85;
/// The health the character needs to go back to where it died.
const WELL: f64 = 0.7;

/// All that is weighed.
pub struct Sight<'a> {
    /// the character
    pub me: &'a Me,
    /// its pack
    pub bag: &'a Bag,
    /// what it knows
    pub lore: &'a Lore,
    /// the buildings about it, the nearest first
    pub buildings: &'a [Building],
    /// how the camp stands
    pub camp: &'a Camp,
    /// the Pals it could catch, the nearest first
    pub pals: &'a [Other],
    /// where what was dropped at the last death lies
    pub grave: Option<Place>,
    /// what did not go well lately, left aside for a while
    pub aside: &'a dyn Fn(&str) -> bool,
}

/// Everything the plan makes and builds, and whether it is built (for looking up what it costs).
pub fn things() -> impl Iterator<Item = (&'static str, bool)> {
    let wanted = PLAN.iter().map(|(want, _)| match want {
        Want::Built(what) => (*what, true),
        Want::Kept(what, ..) => (*what, false),
    });
    wanted.chain(MADE.iter().map(|what| (*what, false)))
}

/// What to do next.
pub fn next(sight: &Sight) -> Goal {
    let Sight { me, bag, lore, .. } = sight;
    let food = FOOD.iter().find_map(|item| bag.slots.iter().find(|s| s.item == *item));
    if let Some(slot) = food.filter(|_| me.food < HUNGRY.0) {
        return Goal::Eat(slot.id.clone());
    }
    if me.points > 0 && !(sight.aside)("Grow") {
        return Goal::Grow;
    }
    if let Some(what) = lore.next.filter(|what| !(sight.aside)(what)) {
        return Goal::Learn(what);
    }
    if me.food < HUNGRY.1 {
        return Goal::Gather(vec!["Berries", "Mushroom"]);
    }
    if let Some(grave) = sight.grave.filter(|_| me.health > WELL && !(sight.aside)("Fetch")) {
        return Goal::Fetch(grave);
    }
    if let Some(at) = sight.buildings.iter().find(|b| (!b.done || b.making != Making::Nothing) && !(sight.aside)(&b.id)) {
        return Goal::Work(at.clone());
    }
    if let Some(palbox) = sight.buildings.iter().find(|b| b.what == PALBOX && b.done && !(sight.aside)(&b.id)) {
        if sight.camp.party > 0 && sight.camp.posts > 0 && !(sight.aside)("Station") {
            return Goal::Station(palbox.clone());
        }
        if sight.camp.ready && !(sight.aside)("Upgrade") {
            return Goal::Upgrade(palbox.clone());
        }
    }
    if let Some(pal) = sight.pals.first().filter(|_| bag.spheres() > 0) {
        return Goal::Catch(pal.clone());
    }
    let known = PLAN.iter().filter(|(_, technology)| technology.is_empty() || lore.known.contains(*technology));
    match known.filter_map(|(want, _)| towards(sight, *want)).next() {
        Some(Goal::Gather(short)) => Goal::Gather(short.into_iter().chain(EXTRA).collect()),
        Some(goal) => goal,
        None if me.load < LADEN => Goal::Gather(["Pal_crystal_S", "Berries"].into_iter().chain(EXTRA).collect()),
        None => Goal::Gather(EXTRA.to_vec()),
    }
}

/// What is still to be done for something the plan wants; none when it is there, or cannot be had now.
fn towards(sight: &Sight, want: Want) -> Option<Goal> {
    match want {
        Want::Built(what) if (sight.aside)(what) || sight.buildings.iter().any(|b| b.what == what) => None,
        Want::Built(what) => with_materials(sight, what, 1, Goal::Build(what)),
        Want::Kept(what, least, _) if (sight.aside)(what) || sight.bag.count(what) >= least => None,
        Want::Kept(what, _, more) => make(sight, what, more),
    }
}

/// Making `n` of an item at the nearest bench, or first getting what it takes.
fn make(sight: &Sight, what: &'static str, n: i64) -> Option<Goal> {
    let bench = sight.buildings.iter().find(|b| b.what == BENCH && b.done)?;
    with_materials(sight, what, n, Goal::Make(what, n, bench.clone()))
}

/// `then`, when the materials for `n` of `what` are there; else getting the ones that are not. None when one of them
/// can be neither gathered nor made.
fn with_materials(sight: &Sight, what: &str, n: i64, then: Goal) -> Option<Goal> {
    let mut short = Vec::new();
    for (item, each) in &sight.lore.costs.get(what)?.needs {
        let missing = each * n - sight.bag.count(item);
        if missing <= 0 {
            continue;
        }
        if let Some(made) = MADE.iter().find(|made| made.eq_ignore_ascii_case(item)) {
            return make(sight, made, missing);
        }
        let (_, from) = RAW.iter().find(|(raw, _)| raw == item)?;
        if !short.contains(from) {
            short.push(from);
        }
    }
    Some(if short.is_empty() { then } else { Goal::Gather(short) })
}

#[cfg(test)]
mod tests {
    use super::super::lore::Cost;
    use super::super::senses::Slot;
    use super::*;

    /// A character that is well.
    fn well() -> Me {
        Me { health: 1.0, food: 0.9, level: 1, ..Me::default() }
    }

    /// A pack with these items.
    fn bag(items: &[(&str, i64)]) -> Bag {
        Bag { slots: items.iter().map(|(item, count)| Slot { id: format!("slot of {item}"), item: item.to_string(), count: *count, part: "Common" }).collect() }
    }

    /// What is known at the start of a world, and what the first things cost.
    fn lore() -> Lore {
        let cost = |needs: &[(&str, i64)]| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), tab: "Product".into() };
        Lore {
            known: ["Workbench", "Product_Axe_Grade_01", "Battle_MeleeWeapon_Bat"].map(String::from).into(),
            next: None,
            costs: [
                ("Workbench", cost(&[("Wood", 2)])),
                ("Axe_Tier_00", cost(&[("Wood", 5), ("Stone", 5)])),
                ("PalSphere", cost(&[("Pal_crystal_S", 1)])),
                ("PalBoxV2", cost(&[("Pal_crystal_S", 1), ("Wood", 8), ("Stone", 3)])),
                ("ClothArmor", cost(&[("Cloth", 2), ("Fiber", 7)])),
                ("cloth", cost(&[("Wool", 2)])),
            ]
            .into(),
        }
    }

    /// A finished building.
    fn building(what: &str) -> Building {
        Building { id: format!("a {what}"), what: what.into(), done: true, ..Building::default() }
    }

    /// What is decided on this.
    fn decided(me: &Me, bag: &Bag, lore: &Lore, buildings: &[Building], aside: &[&str]) -> Goal {
        next(&Sight { me, bag, lore, buildings, camp: &Camp::default(), pals: &[], grave: None, aside: &|what| aside.contains(&what) })
    }

    /// What is gathered, without what is always worth a stop.
    fn gathered(goal: Goal) -> Vec<&'static str> {
        match goal {
            Goal::Gather(what) => what.into_iter().filter(|w| !EXTRA.contains(w)).collect(),
            other => panic!("not gathering but {other}"),
        }
    }

    #[test]
    fn a_bench_comes_first_and_its_materials_before_it() {
        assert_eq!(gathered(decided(&well(), &bag(&[]), &lore(), &[], &[])), ["Wood"]);
        assert_eq!(decided(&well(), &bag(&[("Wood", 2)]), &lore(), &[], &[]), Goal::Build("Workbench"));
        let bench = [building("Workbench")];
        assert_eq!(gathered(decided(&well(), &bag(&[("Wood", 9)]), &lore(), &bench, &[])), ["Stone"]);
        assert_eq!(decided(&well(), &bag(&[("Wood", 5), ("Stone", 5)]), &lore(), &bench, &[]), Goal::Make("Axe_Tier_00", 1, bench[0].clone()));
    }

    #[test]
    fn only_what_is_known_is_built() {
        let (bench, rich) = ([building("Workbench")], bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Wood", 90), ("Stone", 90), ("Pal_crystal_S", 9)]));
        assert_eq!(decided(&well(), &rich, &lore(), &bench, &[]), Goal::Make("PalSphere", 5, bench[0].clone()));
        let mut learnt = lore();
        learnt.known.insert("PalBox".into());
        assert_eq!(decided(&well(), &rich, &learnt, &bench, &[]), Goal::Build("PalBoxV2"));
        assert_eq!(decided(&well(), &rich, &learnt, &bench, &["PalBoxV2"]), Goal::Make("PalSphere", 5, bench[0].clone()), "what did not go well waits");
    }

    #[test]
    fn pals_are_sent_to_work_and_the_camp_raised() {
        let (me, pack, know, palbox) = (well(), bag(&[]), lore(), [building("PalBoxV2")]);
        let with = |camp: Camp| next(&Sight { me: &me, bag: &pack, lore: &know, buildings: &palbox, camp: &camp, pals: &[], grave: None, aside: &|_| false });
        assert_eq!(with(Camp { party: 1, posts: 1, ready: true }), Goal::Station(palbox[0].clone()));
        assert_eq!(with(Camp { party: 1, posts: 0, ready: true }), Goal::Upgrade(palbox[0].clone()));
        assert_eq!(gathered(with(Camp { party: 1, posts: 0, ready: false })), ["Wood"]);
    }

    #[test]
    fn what_cannot_be_had_is_passed_over() {
        let mut learnt = lore();
        learnt.known.insert("Battle_Armor_Grade_01_Cloth".into());
        let (bench, pack) = ([building("Workbench")], [("Axe_Tier_00", 1), ("PalSphere", 0), ("Bat", 1)]);
        assert_eq!(gathered(decided(&well(), &bag(&pack), &learnt, &bench, &["PalSphere"])), ["Pal_crystal_S", "Berries"]);
        let wool = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Wool", 4)]);
        assert_eq!(decided(&well(), &wool, &learnt, &bench, &["PalSphere"]), Goal::Make("cloth", 2, bench[0].clone()));
        let cloth = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("cloth", 2)]);
        assert_eq!(gathered(decided(&well(), &cloth, &learnt, &bench, &["PalSphere"])), ["Wood"], "fiber comes with wood");
    }

    #[test]
    fn hunger_unfinished_work_and_pals_come_before_the_plan() {
        let hungry = Me { food: 0.4, ..well() };
        assert_eq!(decided(&hungry, &bag(&[("Berries", 3)]), &lore(), &[], &[]), Goal::Eat("slot of Berries".into()));
        assert_eq!(gathered(decided(&Me { food: 0.2, ..well() }, &bag(&[]), &lore(), &[], &[])), ["Berries", "Mushroom"]);
        let site = Building { done: false, ..building("PalBoxV2") };
        assert_eq!(decided(&well(), &bag(&[]), &lore(), std::slice::from_ref(&site), &[]), Goal::Work(site));
        let sheep = Other { kind: "SheepBall".into(), level: 1, ..Other::default() };
        let (me, with, know) = (well(), bag(&[("PalSphere", 1)]), lore());
        let camp = Camp::default();
        let sight = |bag| Sight { me: &me, bag, lore: &know, buildings: &[], camp: &camp, pals: std::slice::from_ref(&sheep), grave: None, aside: &|_| false };
        assert_eq!(next(&sight(&with)), Goal::Catch(sheep.clone()));
        assert_eq!(gathered(next(&sight(&bag(&[])))), ["Wood"], "without a sphere there is nothing to catch with");
    }

    #[test]
    fn what_was_dropped_is_fetched_in_good_health() {
        let (pack, know, camp, there) = (bag(&[]), lore(), Camp::default(), Place { x: 1.0, y: 2.0, z: 3.0 });
        let with = |me: &Me, aside: bool| next(&Sight { me, bag: &pack, lore: &know, buildings: &[], camp: &camp, pals: &[], grave: Some(there), aside: &|what| aside && what == "Fetch" });
        assert_eq!(with(&well(), false), Goal::Fetch(there));
        assert_eq!(gathered(with(&Me { health: 0.5, ..well() }, false)), ["Wood"]);
        assert_eq!(gathered(with(&well(), true)), ["Wood"]);
    }
}
