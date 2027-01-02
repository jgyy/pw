//! What the character strikes with, wears and works with: the best it knows to make is made before it sets out for anything far off.
//! What it dies of most is being poorly armed: a sword of bronze strikes three times as hard as a bat, and fur holds off twice as much
//! as cloth.

use std::collections::HashMap;

use super::super::senses::{Bag, Slot};
use super::pack::chest;
use super::{make, place_for, Goal, Sight, Want, HUNTED, MADE, PLAN, RAW, SHED};

/// Things of one sort, the best first, each with the technology it takes: one of them is enough.
type Sort = &'static [(&'static str, &'static str)];

/// What it wears: any of it is enough against the cold of the night.
const ARMOUR: Sort = &[("CopperArmor", "Battle_Armor_Grade_03_Copper"), ("FurArmor", "Battle_Armor_Grade_02_Fur"), ("ClothArmor", "Battle_Armor_Grade_01_Cloth")];
/// What it shoots with: no blow reaches those that fly.
const SHOOTERS: Sort = &[("BowGun", "Battle_RangeWeapon_BowGun")];
/// With how few arrows it makes more for that, and how many; what they are called. (A boss takes some fifty.)
const ARROWS: (i64, i64, &str) = (60, 60, "Arrow");
/// With how few it does out in the land: what it set out with is there to be shot.
const FEW: i64 = 10;
/// The sorts, in the order in which they are seen to: what it fights with and what keeps it alive, and then its tools.
const SORTS: [Sort; 8] = [
    &[("Sword", "Battle_MeleeWeapon_Sword"), ("BronzeSword", "BronzeSword"), ("Spear_2", "Spear_2"), ("Bat2", "Battle_MeleeWeapon_Bat2"), ("Spear", "Spear"), ("Bat", "Battle_MeleeWeapon_Bat")],
    SHOOTERS,
    ARMOUR,
    &[("Shield_03", "Shield_03"), ("Shield_02", "Shield_02"), ("Shield_01", "Shield_01")],
    &[("CopperHelmet", "Battle_Helm_Grade_03_Copper"), ("FurHelmet", "Battle_Helm_Grade_02_Fur")],
    &[("Pickaxe_Tier_02", "Product_Pickaxe_Grade_03"), ("Pickaxe_Tier_01", "Product_Pickaxe_Grade_02"), ("Pickaxe_Tier_00", "Product_Pickaxe_Grade_01")],
    &[("Axe_Tier_02", "Product_Axe_Grade_03"), ("Axe_Tier_01", "Product_Axe_Grade_02"), ("Axe_Tier_00", "Product_Axe_Grade_01")],
    &[("Glider_Good", "Battle_Glider_Grade_02"), ("Glider_Old", "Battle_Glider_Grade_01")],
];
/// Who can do more with something made for it, when one goes along or waits to: its kind, what it takes, and the technology for that.
const ARMED: [(&str, &str, &str); 2] = [("Carbunclo", "SkillUnlock_Carbunclo", "SkillUnlock_Carbunclo"), ("Monkey", "SkillUnlock_Monkey", "SkillUnlock_Monkey")];
/// The parts of the pack where things are in use, and the one where they are only carried.
const WORN: [&str; 2] = ["WeaponLoadout", "PlayerEquipArmor"];
/// See [`WORN`].
const CARRIED: &str = "Common";
/// With how few spheres it makes some before it sets out, how many, and the technology they take.
const SPHERES: (i64, i64, &str) = (5, 10, "Special_PalSphere_Grade_01");
/// What weighs the most, and the load over which none of it is gathered.
const HEAVY: ([&str; 3], f64) = (["CopperOre", "Stone", "Wood"], 0.8);
/// How near a chest it is for what is of no use any more to go into it.
const BESIDE: f64 = 500.0;
/// How far from the camp it still gathers for what is made there: from further off it goes back first.
const ABOUT: f64 = 45_000.0;

/// The place of an item among those of a sort, the best being the first. (`FurArmor_2` is a better piece of the same.)
fn rank(sort: Sort, item: &str) -> Option<usize> {
    sort.iter().position(|(name, _)| item.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('_')))
}

/// The best of a sort that there is in the pack, whether in use or not.
fn has(sort: Sort, bag: &Bag) -> Option<usize> {
    bag.slots.iter().filter(|slot| slot.count > 0).filter_map(|slot| rank(sort, &slot.item)).min()
}

/// Whether there is something better of its sort in the pack than this: then it is not made any more.
pub fn outdone(bag: &Bag, what: &str) -> bool {
    SORTS.iter().find_map(|sort| Some((sort, rank(sort, what)?))).is_some_and(|(sort, this)| has(sort, bag).is_some_and(|best| best < this))
}

/// All that is made of these sorts, for looking up what it costs.
pub fn things() -> impl Iterator<Item = &'static str> {
    SORTS.iter().flat_map(|sort| sort.iter().map(|(what, _)| *what)).chain(ARMED.iter().map(|(_, what, _)| *what)).chain([ARROWS.2])
}

/// Whether all that something takes is there, or can be gathered, made, or got from Pals.
fn attainable(sight: &Sight, what: &str) -> bool {
    let known = |item: &str| {
        RAW.iter().any(|(raw, _)| raw.eq_ignore_ascii_case(item)) || MADE.iter().any(|(made, _)| made.eq_ignore_ascii_case(item)) || SHED.iter().any(|(shed, _)| shed.eq_ignore_ascii_case(item))
    };
    sight.lore.costs.get(what).is_some_and(|cost| cost.needs.iter().all(|(item, n)| known(item) || sight.bag.stock(item) >= *n))
}

/// What is to be made: of each sort the best that it knows and can get together, when it has nothing as good. (The plain things are in
/// the plan already; but nobody sets out with nothing on.)
pub fn wants<'a>(sight: &'a Sight) -> impl Iterator<Item = &'static str> + 'a {
    let plain = |what: &str| PLAN.iter().any(|(want, _)| matches!(want, Want::Kept(kept, ..) if *kept == what));
    let fits = move |(what, technology): &&(&'static str, &'static str)| {
        sight.lore.known.contains(*technology) && (!plain(what) || rank(ARMOUR, what).is_some()) && !(sight.aside)(what) && attainable(sight, what)
    };
    let own = SORTS.iter().filter_map(move |sort| sort[..has(sort, sight.bag).unwrap_or(sort.len())].iter().find(fits)).map(|(what, _)| *what);
    let armed = move |(kind, what, technology): &&(&str, &'static str, &str)| {
        let there = sight.camp.goes(kind) || sight.camp.has_waiting(kind);
        there && sight.bag.count(what) == 0 && sight.lore.known.contains(*technology) && !(sight.aside)(what) && attainable(sight, what)
    };
    own.chain(ARMED.iter().filter(armed).map(|(_, what, _)| *what))
}

/// Whether it could have something better to fight with than what it has: no boss is gone after before that is made.
pub fn poorly_armed(sight: &Sight) -> bool {
    let near = sight.home.is_some_and(|home| sight.off(home) < HUNTED);
    near && wants(sight).any(|what| rank(SORTS[0], what).or(rank(SHOOTERS, what)).is_some())
}

/// The next thing to do for what it fights with and wears, when there is better to be had and the camp is not too far off: making it, or
/// getting what it takes, in one round for all of it. The spheres come first: without them nothing is caught.
pub fn kit(sight: &Sight) -> Option<Goal> {
    let home = sight.home.filter(|home| sight.off(*home) < HUNTED)?;
    let (mut by, mut short, mut hunts) = (HashMap::new(), Vec::new(), None);
    let few = sight.bag.spheres() < SPHERES.0 && sight.lore.known.contains(SPHERES.2) && !(sight.aside)("PalSphere");
    let spheres = few.then_some(("PalSphere", SPHERES.1));
    let bare = has(SHOOTERS, sight.bag).is_some() && sight.bag.count(ARROWS.2) < if sight.me.at.flat(home) < HUNTED / 10.0 { ARROWS.0 } else { FEW } && !(sight.aside)(ARROWS.2);
    let arrows = bare.then_some((ARROWS.2, ARROWS.1));
    for (what, n) in spheres.into_iter().chain(arrows).chain(wants(sight).map(|what| (what, 1))) {
        match make(sight, what, n, place_for(what), &mut by) {
            Some(Goal::Gather(items)) => items.into_iter().filter(|item| !(sight.aside)(item)).for_each(|item| {
                if !short.contains(&item) {
                    short.push(item)
                }
            }),
            Some(goal @ (Goal::Seek(..) | Goal::Catch(_))) => hunts = hunts.or(Some(goal)),
            // (What is made at the camp is made with what is in its chests: it is gone back to for that.)
            Some(goal) => return Some(goal),
            None => {}
        }
    }
    // (With as much as it can run with on its back it mines no more: what it has is smelted first, or laid in a chest.)
    if sight.me.load > HEAVY.1 {
        short.retain(|item| !HEAVY.0.contains(item));
    }
    match short.is_empty() {
        true => hunts,
        false if sight.me.at.flat(home) > ABOUT => (!(sight.aside)("Home")).then_some(Goal::Home(home)),
        false => Some(Goal::Gather(short)),
    }
}

/// Something to wear, when the cold gets at it and it has nothing: that is made wherever it is, at a bench put up on the spot if there
/// is none, as all that it takes is wool and fiber.
pub fn warm(sight: &Sight) -> Option<Goal> {
    let (what, technology) = ARMOUR.last()?;
    let can = sight.me.cold && has(ARMOUR, sight.bag).is_none() && sight.lore.known.contains(*technology) && !(sight.aside)(what);
    can.then(|| make(sight, what, 1, place_for(what), &mut HashMap::new()))?
}

/// Putting to use what is better than what is in use: the two change places in the pack. And what is of no use any more goes into the
/// chest, when it stands at one: that is not worth a walk, and it goes there with other things some time.
pub fn wear(sight: &Sight) -> Option<Goal> {
    if (sight.aside)("Wear") {
        return None;
    }
    let slots = |parts: &'static [&'static str], sort: Sort| {
        sight.bag.slots.iter().filter(move |slot| slot.count > 0 && parts.contains(&slot.part)).filter_map(move |slot| Some((rank(sort, &slot.item)?, slot)))
    };
    // (There are only so many places for weapons: what shoots gets that of the worst it strikes with, when it has better.)
    if let (Some((_, new)), None) = (slots(&[CARRIED], SHOOTERS).find(|(_, slot)| slot.worn < 1.0), slots(&WORN, SHOOTERS).next()) {
        if let Some((_, worst)) = slots(&WORN, SORTS[0]).max_by_key(|(rank, _)| *rank).filter(|_| slots(&WORN, SORTS[0]).count() > 1) {
            return Some(Goal::Wear(new.id.clone(), worst.id.clone(), new.item.clone()));
        }
    }
    let mut old: Vec<&Slot> = Vec::new();
    for sort in SORTS {
        let Some(best) = slots(&WORN, sort).map(|(rank, _)| rank).min() else { continue };
        // (A broken one is no better than none.)
        let better = slots(&[CARRIED], sort).filter(|(rank, slot)| *rank < best && slot.worn < 1.0).min_by_key(|(rank, _)| *rank);
        if let (Some((_, new)), Some((_, worst))) = (better, slots(&WORN, sort).max_by_key(|(rank, _)| *rank)) {
            return Some(Goal::Wear(new.id.clone(), worst.id.clone(), new.item.clone()));
        }
        old.extend(slots(&[CARRIED], sort).filter(|(rank, _)| *rank > best).map(|(_, slot)| slot));
    }
    let chest = chest(sight).filter(|at| !old.is_empty() && sight.me.at.flat(at.at) < BESIDE && !(sight.aside)("Store"))?;
    Some(Goal::Store(chest.clone(), old.into_iter().map(|slot| (slot.id.clone(), slot.count)).collect()))
}
