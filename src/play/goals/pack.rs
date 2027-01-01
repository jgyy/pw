//! What the pack holds too much of: where that goes, and when. It has so many places as well as so much that it can carry: with all of
//! them taken nothing is picked up any more, however light it is.

use std::collections::HashMap;

use super::super::camp::Building;
use super::super::senses::Slot;
use super::missions::{self, Task};
use super::{ingots, with_materials, Goal, Sight, HUNTED, INGOT, LADEN, NEARBY, ORE};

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
/// How many chests the camp has at the most.
const CHESTS: usize = 6;
/// The camp's chest.
pub const CHEST: &str = "ItemChest";
/// With how few places free in the pack what it does not need out there is put away: at the camp, and anywhere else.
const ROOM: (usize, usize) = (10, 2);
/// How the names of things begin that stay in the pack besides food and what missions ask for: spheres, what opens chests, what it
/// uses up by itself, tools, weapons and what it wears.
const STAYS: [&str; 17] =
    ["PalSphere", "Arrow", "Money", "TreasureBoxKey", "TechnologyBook_", "Elixir_", "ExpBoost_", "Axe", "Pickaxe", "Bat", "Spear", "Bow", "FurArmor", "FurHelmet", "ClothArmor", "Shield", "Glider"];

/// The chest at the camp that what there is too much of goes into, of those that still take something.
fn chest<'a>(sight: &Sight<'a>) -> Option<&'a Building> {
    let fits = sight.buildings.iter().filter(|b| b.what.starts_with(CHEST) && b.done && !(sight.aside)(&b.id));
    fits.min_by(|a, b| sight.me.at.flat(a.at).total_cmp(&sight.me.at.flat(b.at)))
}

/// Whether what is in this place of the pack is of no use away from the camp: an egg, a plan, a part of a Pal.
fn idle(sight: &Sight, slot: &Slot) -> bool {
    let asked = |what: &str| sight.missions.iter().any(|m| matches!(&m.task, Task::Have(items) if items.iter().any(|(item, _)| item.eq_ignore_ascii_case(what))));
    let egg = slot.item.starts_with("PalEgg_");
    let kept = KEPT.iter().any(|(item, _)| slot.item.eq_ignore_ascii_case(item)) || STAYS.iter().any(|begin| slot.item.starts_with(begin));
    slot.part == "Common" && (egg || !kept && !asked(&slot.item) && sight.lore.fills.get(&slot.item).is_none_or(|fills| *fills <= 0))
}

/// Making room in the pack: at the camp while there is little left, and from anywhere near enough once there is none to speak of.
pub fn stow(sight: &Sight) -> Option<Goal> {
    let (free, chest) = (sight.bag.free?, chest(sight)?);
    let least = if sight.me.at.flat(chest.at) < NEARBY { ROOM.0 } else { ROOM.1 };
    if free > least || (sight.aside)("Store") || sight.off(chest.at) > HUNTED {
        return None;
    }
    let mut all = surplus(sight, &KEPT);
    all.extend(sight.bag.slots.iter().filter(|slot| idle(sight, slot) && !slot.item.starts_with("PalEgg_")).map(|slot| (slot.id.clone(), slot.count)));
    (!all.is_empty()).then(|| Goal::Store(chest.clone(), all))
}

/// How many of an item the missions' things take that are still to be made, and of ore the ingots for the base.
fn reserved(sight: &Sight, item: &str) -> i64 {
    if item.eq_ignore_ascii_case(ORE.0) {
        let each = sight.lore.costs.get(INGOT).and_then(|cost| cost.needs.first()).map_or(0, |(_, n)| *n);
        return ingots(sight).max(0) * each;
    }
    let begun = |what: &str| sight.buildings.iter().any(|b| b.what == what);
    let costs = missions::things(sight.missions).into_iter().filter(|(what, built)| !(*built && begun(what))).filter_map(|(what, _)| sight.lore.costs.get(what));
    costs.flat_map(|cost| &cost.needs).filter(|(needed, _)| needed.eq_ignore_ascii_case(item)).map(|(_, n)| n).sum()
}

/// What there is too much of in the pack, besides what the missions take: the places it is in, and how many of each.
fn surplus(sight: &Sight, of: &[(&str, i64)]) -> Vec<(String, i64)> {
    let (mut all, bag) = (Vec::new(), sight.bag);
    for (item, keep) in of {
        let mut over = -keep.max(&reserved(sight, item));
        for slot in bag.slots.iter().filter(|s| s.part == "Common" && (s.item.eq_ignore_ascii_case(item) || *item == "PalEgg" && s.item.starts_with("PalEgg_"))) {
            over += slot.count;
            if over > 0 {
                all.push((slot.id.clone(), over.min(slot.count)));
                over = 0;
            }
        }
    }
    all
}

/// Getting rid of a load: into the camp's chest, or away with it where there is none near by.
pub fn unload(sight: &Sight) -> Option<Goal> {
    let chest = chest(sight).filter(|b| sight.me.at.flat(b.at) < NEARBY);
    let (load, full) = (sight.me.load, |all: &Vec<(String, i64)>| !all.is_empty());
    if let Some(chest) = chest.filter(|_| load > BURDEN.0 && !(sight.aside)("Store")) {
        if let Some(all) = Some(surplus(sight, &KEPT)).filter(full) {
            return Some(Goal::Store(chest.clone(), all));
        }
    }
    // (With the chests at the camp full another is put up, as long as there are not too many.)
    let chests = sight.buildings.iter().filter(|b| b.what.starts_with(CHEST) && sight.me.at.flat(b.at) < NEARBY).count();
    if load > LADEN && (1..CHESTS).contains(&chests) && !(sight.aside)(CHEST) && sight.home.is_some_and(|home| sight.me.at.flat(home) < NEARBY) {
        if let Some(goal @ Goal::Build(_)) = with_materials(sight, CHEST, 1, Goal::Build(CHEST), &mut HashMap::new()) {
            return Some(goal);
        }
    }
    let sheds = load > BURDEN.1 && !(sight.aside)("Shed");
    CHEAP.iter().filter(|_| sheds).map(|cheap| surplus(sight, cheap)).find(full).map(Goal::Shed)
}
