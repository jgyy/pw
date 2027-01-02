//! What the pack holds too much of: where that goes, and when. It has so many places as well as so much that it can carry: with all of
//! them taken nothing is picked up any more, however light it is.

use std::collections::HashMap;

use super::super::camp::{eggs::NEST, Building};
use super::super::lore::Cost;
use super::super::senses::Slot;
use super::missions::{self, Task};
use super::raise::{at_base, BASE};
use super::{gear, ingots, larder, with_materials, Goal, Sight, HUNTED, INGOT, LADEN, LARDER, NEARBY, ORE};

/// The load over which what there is too much of is put into the camp's chest, when that is near by, and over which it is
/// thrown away, when it is not: over the whole of what it can carry the character crawls.
pub const BURDEN: (f64, f64) = (0.5, 0.75);
/// How many of an item are kept in the pack then; the materials, which lie about everywhere, come first.
const KEPT: [(&str, i64); 14] = [
    ("Wood", 30),
    ("Stone", 30),
    ("Fiber", 40),
    ("CopperOre", 10),
    ("Wool", 10),
    ("bone", 5),
    ("Venom", 5),
    ("PalFluid", 5),
    ("BerrySeeds", 5),
    ("Leather", 10),
    ("Pal_crystal_S", 30),
    ("Coal", 0),
    ("Sulfur", 0),
    ("PalEgg", 0),
];
/// What is thrown away rather than carried about, and how many of it are kept: at first, and when that was not enough.
const CHEAP: [&[(&str, i64)]; 2] = [
    &[("Wood", 30), ("Stone", 30), ("Fiber", 40), ("CopperOre", 10), ("Pal_crystal_S", 30), ("Wool", 10), ("bone", 5)],
    &[("Wood", 10), ("Stone", 10), ("Fiber", 20), ("CopperOre", 0), ("Pal_crystal_S", 20), ("Wool", 4), ("bone", 0), ("BerrySeeds", 5)],
];
/// The load with which it can hardly run any more, and how far it goes back to a chest with a heavy one.
pub const CRAWLS: f64 = 0.9;
/// See [`CRAWLS`].
const BACK: f64 = 30_000.0;
/// How much further off the chest may be that it is on its way to: at the edge of what is near by it would turn round at every step.
const BOUND: f64 = 1.5;
/// How many things too many are worth stopping for to throw them away, as long as it can still run.
const FEW: i64 = 15;
/// How much lighter its load has to get for a walk to the chest, as a share of what it can carry; and with one that makes it crawl, or
/// before it sets out for somewhere.
const WORTH: (f64, f64) = (0.12, 0.05);
/// How many chests the camp has at the most.
const CHESTS: usize = 14;
/// The camp's chest.
pub const CHEST: &str = "ItemChest";
/// With how few places free in the pack what it does not need out there is put away: at the camp, and anywhere else.
const ROOM: (usize, usize) = (10, 2);
/// How many eggs it has with it at the most, for the incubator.
const BROOD: i64 = 6;
/// How the names of eggs begin that somebody hatches from.
pub const EGG: &str = "PalEgg_";
/// How the names of remedies begin that give health back, those there are, and under how many of them it fetches more.
pub const REMEDY: &str = "Potion_";
/// What gets a Pal that fainted on its feet again at once.
pub const REVIVAL: &str = "PalRevive";
/// See [`REMEDY`].
pub const REMEDIES: [&str; 3] = ["Potion_Low", "Potion_High", "Potion_Extreme"];
/// See [`REMEDY`].
const DOSES: i64 = 2;
/// Where the base's Pals get their food from: what the plantation bears is carried there.
pub const FEEDS: &str = "PalFoodBox";
/// What it takes along to eat out of there, or out of the base's chests, and up to how many of it: there is always far more.
pub const PROVISIONS: (&str, i64) = ("Berries", 60);
/// How the names of things begin that stay in the pack besides food and what missions ask for: spheres, what opens chests, what it
/// uses up by itself, tools, weapons and what it wears.
const STAYS: [&str; 20] = [
    REMEDY,
    REVIVAL,
    "BronzeSword",
    "PalSphere",
    "Arrow",
    "Money",
    "TreasureBoxKey",
    "TechnologyBook_",
    "Elixir_",
    "ExpBoost_",
    "Axe",
    "Pickaxe",
    "Bat",
    "Spear",
    "Bow",
    "FurArmor",
    "FurHelmet",
    "ClothArmor",
    "Shield",
    "Glider",
];

/// Whether the base reaches as far as a building: from a chest beyond that nothing is taken for what is made there.
fn reached(sight: &Sight, at: &Building) -> bool {
    sight.home.is_none_or(|home| home.flat(at.at) < BASE)
}

/// The chest at the camp that what there is too much of goes into, of those that still take something.
pub fn chest<'a>(sight: &Sight<'a>) -> Option<&'a Building> {
    let fits = sight.buildings.iter().filter(|b| b.what.starts_with(CHEST) && b.done && reached(sight, b) && !(sight.aside)(&b.id));
    fits.min_by(|a, b| sight.me.at.flat(a.at).total_cmp(&sight.me.at.flat(b.at)))
}

/// Whether what is in this place of the pack is of no use away from the camp: an egg, a plan, a part of a Pal.
fn idle(sight: &Sight, slot: &Slot) -> bool {
    let asked = |what: &str| sight.missions.iter().any(|m| matches!(&m.task, Task::Have(items) if items.iter().any(|(item, _)| item.eq_ignore_ascii_case(what))));
    let egg = slot.item.starts_with(EGG);
    let kept = KEPT.iter().any(|(item, _)| slot.item.eq_ignore_ascii_case(item)) || STAYS.iter().any(|begin| slot.item.starts_with(begin));
    slot.part == "Common" && (egg || gear::outdone(sight.bag, &slot.item) || !kept && !asked(&slot.item) && sight.lore.fills.get(&slot.item).is_none_or(|fills| *fills <= 0))
}

/// Making room in the pack: at the camp while there is little left, and from anywhere near enough once there is none to speak of.
pub fn stow(sight: &Sight) -> Option<Goal> {
    let (free, chest) = (sight.bag.free?, chest(sight)?);
    let least = if sight.me.at.flat(chest.at) < NEARBY { ROOM.0 } else { ROOM.1 };
    if free > least || (sight.aside)("Store") || sight.off(chest.at) > HUNTED {
        return None;
    }
    let mut all = surplus(sight, &KEPT);
    all.extend(sight.bag.slots.iter().filter(|slot| idle(sight, slot) && !slot.item.starts_with(EGG)).map(|slot| (slot.id.clone(), slot.count)));
    (!all.is_empty()).then(|| Goal::Store(chest.clone(), all))
}

/// How many of an item the missions' things take that are still to be made, and what the base puts up next, while it is not too far
/// off; and of ore the ingots for the base. (Or it would throw away what it has just got for that, and get it again for ever.)
fn reserved(sight: &Sight, item: &str) -> i64 {
    if item.eq_ignore_ascii_case(ORE.0) {
        let each = sight.lore.costs.get(INGOT).and_then(|cost| cost.needs.first()).map_or(0, |(_, n)| *n);
        return ingots(sight).max(0) * each;
    }
    let begun = |what: &str| sight.buildings.iter().any(|b| b.what == what);
    let costs = missions::things(sight.missions).into_iter().filter(|(what, built)| !(*built && begun(what))).filter_map(|(what, _)| sight.lore.costs.get(what));
    let takes = |cost: &Cost| cost.needs.iter().filter(|(needed, _)| needed.eq_ignore_ascii_case(item)).map(|(_, n)| *n).sum::<i64>();
    let near = sight.home.is_some_and(|home| sight.off(home) < HUNTED);
    let missing = |(what, n, technology): &&(&'static str, i64, &'static str)| {
        (technology.is_empty() || sight.lore.known.contains(*technology)) && !(sight.aside)(what) && (at_base(sight, what).count() as i64) < *n
    };
    let builds = sight.camp.aim.iter().filter(|_| near).flat_map(|aim| &aim.builds).filter(missing);
    let next = builds.filter_map(|(what, ..)| sight.lore.costs.get(what)).map(takes).max().unwrap_or(0);
    costs.map(takes).sum::<i64>() + next
}

/// What there is too much of in the pack, besides what the missions take: the places it is in, and how many of each.
fn surplus(sight: &Sight, of: &[(&str, i64)]) -> Vec<(String, i64)> {
    beyond(sight, of, |item| reserved(sight, item))
}

/// The same, besides so many of each as are `set` by.
fn beyond(sight: &Sight, of: &[(&str, i64)], set: impl Fn(&str) -> i64) -> Vec<(String, i64)> {
    let (mut all, bag) = (Vec::new(), sight.bag);
    // (Eggs wait in the pack for their turn in the incubator, once there is one: out of a chest nobody hatches.)
    let hatches = at_base(sight, NEST).any(|nest| nest.done);
    for (item, keep) in of {
        let keep = if *item == "PalEgg" && hatches { &BROOD } else { keep };
        let mut over = -keep.max(&set(item));
        for slot in bag.slots.iter().filter(|s| s.part == "Common" && (s.item.eq_ignore_ascii_case(item) || *item == "PalEgg" && s.item.starts_with(EGG))) {
            over += slot.count;
            if over > 0 {
                all.push((slot.id.clone(), over.min(slot.count)));
                over = 0;
            }
        }
    }
    all
}

/// How much lighter it gets without so many of what lies in these places of its pack, as a share of what it can carry. (Whatever it is
/// not known of what it weighs counts for a lot.)
fn heft(sight: &Sight, all: &[(String, i64)]) -> f64 {
    let item = |id: &str| sight.bag.slots.iter().find(|slot| slot.id == *id).and_then(|slot| sight.lore.weighs.get(&slot.item));
    all.iter().map(|(id, n)| item(id).map_or(f64::MAX, |each| each * *n as f64 / sight.me.bears.max(1.0))).sum()
}

/// What a remedy is called among what is left aside when it was given to a Pal: the character may still take one itself.
pub fn for_pal(item: &str) -> String {
    format!("{item} for a Pal")
}

/// Looking after a Pal that goes along, out of the pack: one that fainted gets up again at once with what is made for that, and one that is
/// badly hurt gets a remedy as long as there is another for the character.
pub fn tend(sight: &Sight) -> Option<Goal> {
    let found = |begins: &str| sight.bag.slots.iter().find(|slot| slot.count > 0 && slot.item.starts_with(begins) && !(sight.aside)(&for_pal(&slot.item)));
    let remedies: i64 = sight.bag.slots.iter().filter(|slot| slot.item.starts_with(REMEDY)).map(|slot| slot.count).sum();
    let revives = sight.camp.fallen.as_ref().zip(found(REVIVAL));
    let heals = || sight.camp.hurt.as_ref().filter(|_| remedies > 1).zip(found(REMEDY));
    revives.or_else(heals).map(|(pal, slot)| Goal::Use(slot.id.clone(), slot.item.clone(), Some(pal.clone())))
}

/// What a chest of the base is called among what is left aside once there was no remedy in it.
pub fn no_remedy(chest: &str) -> String {
    format!("remedy {chest}")
}

/// What a chest of the base is called among what is left aside once there was nothing to eat in it.
pub fn no_food(chest: &str) -> String {
    format!("food {chest}")
}

/// Whether something to eat lies in the base's chests.
pub fn stocked(sight: &Sight) -> bool {
    sight.bag.stored.get(&PROVISIONS.0.to_lowercase()).is_some_and(|n| *n > 0)
}

/// Taking something to eat along out of the base's chests, when it has little: out there it would have to look for berries hungry.
pub fn provisions(sight: &Sight) -> Option<Goal> {
    if larder(sight.bag, sight.lore) >= LARDER || !stocked(sight) {
        return None;
    }
    let holds = |b: &&Building| b.done && reached(sight, b) && sight.me.at.flat(b.at) < NEARBY && !(sight.aside)(&no_food(&b.id));
    let chests = || sight.buildings.iter().filter(|b| b.what.starts_with(CHEST));
    sight.buildings.iter().filter(|b| b.what == FEEDS).chain(chests()).find(holds).map(|b| Goal::Regain(b.clone()))
}

/// Fetching a remedy out of the base's chests, when it has hardly one left: they do nobody any good in there.
pub fn remedies(sight: &Sight) -> Option<Goal> {
    let has: i64 = sight.bag.slots.iter().filter(|slot| slot.item.starts_with(REMEDY)).map(|slot| slot.count).sum();
    if has >= DOSES || !REMEDIES.iter().any(|item| sight.bag.stored.get(&item.to_lowercase()).is_some_and(|n| *n > 0)) {
        return None;
    }
    let holds = |b: &&Building| b.what.starts_with(CHEST) && b.done && reached(sight, b) && sight.me.at.flat(b.at) < NEARBY && !(sight.aside)(&no_remedy(&b.id));
    sight.buildings.iter().find(holds).map(|b| Goal::Regain(b.clone()))
}

/// Getting back what lies in a chest that the base does not reach, when that is close by and there is not much on its back.
pub fn stray(sight: &Sight) -> Option<Goal> {
    let lost = |b: &&Building| b.what.starts_with(CHEST) && b.done && !reached(sight, b) && sight.me.at.flat(b.at) < NEARBY && !(sight.aside)(&b.id);
    sight.buildings.iter().filter(|_| sight.me.load < LADEN).find(lost).map(|b| Goal::Regain(b.clone()))
}

/// Laying off what weighs it down into a chest close by: what there is too much of, and all that is of no use out there. Before it is
/// `leaving`, and when it can hardly move, what is to be made at the base goes as well, as the benches there take from the chests: ore
/// above all weighs as much as nothing else. With a heavy load it goes some way back for that.
pub fn lighten(sight: &Sight, leaving: bool) -> Option<Goal> {
    let load = sight.me.load;
    let most = if load > CRAWLS {
        BACK * 2.0
    } else if load > if leaving { LADEN } else { BURDEN.1 } {
        BACK
    } else {
        NEARBY
    } * if matches!(sight.now, Some(Goal::Store(..))) { BOUND } else { 1.0 };
    let chest = chest(sight).filter(|b| sight.off(b.at) < most && load > if leaving { BURDEN.0 } else { LADEN } && !(sight.aside)("Store"))?;
    let set = |item: &str| if leaving || load > CRAWLS { 0 } else { reserved(sight, item) };
    let mut all = beyond(sight, &KEPT, set);
    all.extend(sight.bag.slots.iter().filter(|slot| idle(sight, slot) && !slot.item.starts_with(EGG)).map(|slot| (slot.id.clone(), slot.count)));
    // (Not for a little of it: it would walk there after everything that it has made.)
    let least = if leaving || load > CRAWLS { WORTH.1 } else { WORTH.0 };
    (heft(sight, &all) >= least).then(|| Goal::Store(chest.clone(), all))
}

/// Getting rid of a load: into the camp's chest, or away with it where there is none near by.
pub fn unload(sight: &Sight) -> Option<Goal> {
    let any = chest(sight);
    let chest = any.filter(|b| sight.me.at.flat(b.at) < NEARBY);
    let (load, full) = (sight.me.load, |all: &Vec<(String, i64)>| !all.is_empty());
    if let Some(chest) = chest.filter(|_| load > BURDEN.0 && !(sight.aside)("Store")) {
        if let Some(all) = Some(surplus(sight, &KEPT)).filter(|all| full(all) && heft(sight, all) >= WORTH.0) {
            return Some(Goal::Store(chest.clone(), all));
        }
    }
    // (With the chests at the camp full another is put up, as long as there are not too many.)
    let chests = sight.buildings.iter().filter(|b| b.what.starts_with(CHEST) && reached(sight, b) && sight.me.at.flat(b.at) < NEARBY).count();
    if load > LADEN && any.is_none() && (1..CHESTS).contains(&chests) && !(sight.aside)(CHEST) && sight.home.is_some_and(|home| sight.me.at.flat(home) < NEARBY) {
        if let Some(goal @ Goal::Build(_)) = with_materials(sight, CHEST, 1, Goal::Build(CHEST), &mut HashMap::new()) {
            return Some(goal);
        }
    }
    // (Nor is anything thrown away that it can still carry to a chest.)
    let carries = load <= 1.0 && !(sight.aside)("Store") && any.is_some_and(|b| sight.off(b.at) < BACK);
    let sheds = load > BURDEN.1 && !carries && !(sight.aside)("Shed");
    // (Not for a stone or two that it has just picked up: it would stop for that every few steps.)
    let worth = |all: &Vec<(String, i64)>| load > 1.0 || all.iter().map(|(_, n)| n).sum::<i64>() >= FEW;
    CHEAP.iter().filter(|_| sheds).map(|cheap| surplus(sight, cheap)).find(full).filter(worth).map(Goal::Shed)
}
