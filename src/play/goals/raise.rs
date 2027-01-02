//! What the base needs for its next level, and the ore and ingots that takes: a furnace smelts without the character, which gets
//! the rest meanwhile.

use std::collections::HashMap;

use super::super::camp::level::{self, Aim, FLOOR};
use super::super::camp::{Building, Making};
use super::super::senses::{Me, Other};
use super::{gear, with_materials, Goal, Sight, BENCH, BURDEN, ERRAND, FURNACE, INGOT, LADEN, PALBOX, PARTS, PLANKS};
use crate::bridge::model::Place;

/// What it takes, and how much of that is laid in while it is at something: the next levels of a base take some 25 ingots each.
pub const ORE: (&str, i64) = ("CopperOre", 60);
/// How near a furnace it takes what is ready there although it is still at the rest, and how far from it it gets all the ore first.
pub const BY_IT: (f64, f64) = (450.0, 4000.0);
/// How many ingots are worth a walk to the furnace, when it can carry no more ore.
pub const SMELTS: i64 = 5;
/// How far from its Palbox the base goes.
pub const BASE: f64 = 3500.0;
/// The health with which it goes to fight off a raid on the base, how far from there, and how many levels above its own raiders are left
/// to the base itself.
const RAIDED: (f64, f64, i64) = (0.5, 60_000.0, 4);

/// Fighting off those who raid the base, one after the other, before they have it in pieces: when it is not too far off, and they are no
/// more than it can take on. The one it is at comes first, or it would run to and fro between them.
pub fn defend(sight: &Sight) -> Option<Goal> {
    let home = sight.home.filter(|home| sight.me.health > RAIDED.0 && sight.off(*home) < RAIDED.1)?;
    if sight.raiders.iter().any(|foe| foe.level > sight.me.level + RAIDED.2) {
        return None;
    }
    let begun = |foe: &Other| matches!(sight.now, Some(Goal::Defend(now)) if now.id == foe.id);
    let far = |foe: &Other| if begun(foe) { 0.0 } else { sight.me.at.far(foe.at) };
    let near = sight.raiders.iter().filter(|foe| foe.at.flat(home) < RAIDED.1 && !(sight.aside)(&foe.id)).min_by(|a, b| far(a).total_cmp(&far(b)));
    near.map(|foe| Goal::Defend(foe.clone()))
}

/// What the base's missions take next, as long as the character is no further off than `reach` (on its way to somewhere it does not
/// turn back for them): raising its level, finishing what was begun for that, putting up what is missing (first of all what it has
/// the materials for), or getting what that takes, in one round for all of it.
pub fn raising(sight: &Sight, reach: f64) -> Option<Goal> {
    let (aim, home) = (sight.camp.aim.as_ref()?, sight.home?);
    if sight.off(home) > reach {
        return None;
    }
    if raised(sight) && !(sight.aside)("Upgrade") {
        return at_base(sight, PALBOX).find(|b| b.done).map(|palbox| Goal::Upgrade(palbox.clone()));
    }
    let (mut by, mut short, mut first, mut hunts) = (HashMap::new(), Vec::new(), None, None);
    for (what, n, technology) in &aim.builds {
        if let Some(begun) = at_base(sight, what).find(|b| !b.done && !(sight.aside)(&b.id)) {
            return Some(Goal::Work(begun.clone()));
        }
        let known = technology.is_empty() || sight.lore.known.contains(*technology);
        if !known || (sight.aside)(what) || at_base(sight, what).count() as i64 >= *n {
            continue;
        }
        // (What stands on nothing but a foundation has one laid for it first.)
        let bare = sight.lore.costs.get(what).is_some_and(|cost| cost.floor) && level::floor(sight.buildings, home).is_none();
        let what = if bare { FLOOR.0 } else { *what };
        if bare && (!sight.lore.known.contains(FLOOR.1) || (sight.aside)(what)) {
            continue;
        }
        // (Whatever else the materials are for, too: what can be put up now is put up now, or the parts for it made.)
        match with_materials(sight, what, 1, Goal::Build(what), &mut HashMap::new()) {
            Some(goal) if matches!(&goal, Goal::Build(now) if *now == what) => return Some(goal),
            Some(goal) if matches!(goal, Goal::Make(..) | Goal::Work(_) | Goal::Build(BENCH)) => first = first.or(Some(goal)),
            _ => {}
        }
        match with_materials(sight, what, 1, Goal::Build(what), &mut by) {
            Some(Goal::Gather(items)) => items.into_iter().for_each(|item| {
                if !short.contains(&item) {
                    short.push(item)
                }
            }),
            // (A hunt leads away from the base: what there is to do and to gather here comes first.)
            Some(goal @ (Goal::Seek(..) | Goal::Catch(_))) => hunts = hunts.or(Some(goal)),
            Some(goal) => first = first.or(Some(goal)),
            None => {}
        }
    }
    first.or_else(|| (!short.is_empty()).then_some(Goal::Gather(short))).or(hunts).or_else(|| meanwhile(sight, home))
}

/// What it does near the base while the furnace there is at something that is waited for, rather than set out for somewhere and have to
/// turn back: it gets the ore for what comes next.
pub fn meanwhile(sight: &Sight, home: Place) -> Option<Goal> {
    let smelts = at_base(sight, FURNACE).any(|at| by_itself(sight.me, at));
    let can = sight.me.at.flat(home) < ERRAND * 2.0 && sight.me.load < LADEN && !(sight.aside)(ORE.0);
    (smelts && can && sight.bag.stock(ORE.0) < ORE.1).then(|| Goal::Gather(vec![ORE.0]))
}

/// How many ingots the base's missions take that it has not got, for all there is to build and for the parts that go into it:
/// smelted in one go that is one walk to the furnace.
pub fn ingots(sight: &Sight) -> i64 {
    let costs = &sight.lore.costs;
    let each = |what: &str, item: &str| costs.get(what).and_then(|cost| cost.needs.iter().find(|(needed, _)| needed == item)).map_or(0, |(_, n)| *n);
    let missing = |(what, n, _): &(&'static str, i64, &'static str)| (*what, if (sight.aside)(what) { 0 } else { (n - at_base(sight, what).count() as i64).max(0) });
    // (And what it wants to fight with and to wear.)
    let builds: Vec<(&str, i64)> = sight.camp.aim.iter().flat_map(|aim| aim.builds.iter().map(missing)).chain(gear::wants(sight).map(|what| (what, 1))).collect();
    let (straight, parts) = builds.iter().fold((0, 0), |(straight, parts), (what, n)| (straight + n * each(what, INGOT), parts + n * each(what, PARTS)));
    // (The planks that go into them take parts as well.)
    let planks = (builds.iter().map(|(what, n)| n * each(what, PLANKS)).sum::<i64>() - sight.bag.stock(PLANKS)).max(0);
    let parts = (parts + planks * each(PLANKS, PARTS) - sight.bag.stock(PARTS)).max(0);
    straight + costs.get(PARTS).map_or(0, |cost| cost.goes(parts) * each(PARTS, INGOT)) - sight.bag.stock(INGOT)
}

/// Where only the Pals of the camp work, with fire or with water.
const TENDED: [&str; 3] = [FURNACE, "FlourMill", "CookingStove"];

/// Whether a building is at something that only the Pals of the camp can do: nobody smelts by hand. (What is ready there before all of
/// it is, is taken by somebody who stands next to it, and not walked back for piece by piece.)
pub fn by_itself(me: &Me, at: &Building) -> bool {
    let at_it = at.making == Making::Something || at.making == Making::Made && at.pieces.1 > 0 && me.at.flat(at.at) > BY_IT.0;
    at.done && at_it && TENDED.iter().any(|what| at.what.starts_with(what))
}

/// Whether it gets the rest of the ore first, out where that is, before it goes back for what a furnace has made.
pub fn mines_on(sight: &Sight, furnace: &Building) -> bool {
    let rest = ingots(sight) - furnace.pieces.0 - furnace.pieces.1;
    let each = sight.lore.costs.get(INGOT).and_then(|cost| cost.needs.first()).map_or(0, |(_, n)| *n);
    sight.me.at.flat(furnace.at) > BY_IT.1 && sight.me.load < BURDEN.1 && !(sight.aside)(ORE.0) && sight.bag.stock(ORE.0) < rest * each
}

/// The buildings of a kind at the base: what stands further from its Palbox than the base goes does not count for the game.
pub fn at_base<'a>(sight: &'a Sight, what: &'a str) -> impl Iterator<Item = &'a Building> {
    sight.buildings.iter().filter(move |b| b.what == what && sight.home.is_some_and(|home| home.flat(b.at) < BASE))
}

/// Whether the base has all that its next level asks for.
pub fn raised(sight: &Sight) -> bool {
    let has = |aim: &Aim| sight.camp.workers >= aim.workers && aim.builds.iter().all(|(what, n, _)| at_base(sight, what).filter(|b| b.done).count() as i64 >= *n);
    sight.camp.aim.as_ref().is_some_and(has)
}
