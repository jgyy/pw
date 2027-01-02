//! The cakes that a mission wants. Most of what goes into them no one gathers: Pals give it at a ranch, each kind its own, day after day,
//! and others grow the wheat. So that is set going at the base and left to them; it bakes once there is enough of everything.

use std::collections::HashMap;

use super::super::camp::Making;
use super::missions::{Mission, Task};
use super::raise::at_base;
use super::{hunt, make, with_materials, Goal, Sight, NEARBY, PALBOX};

/// What a mission wants baked.
pub const CAKE: &str = "Cake";
/// What goes into it that is made itself.
pub const FLOUR: &str = "Flour";
/// What that is made of.
const WHEAT: &str = "Wheat";
/// Where the Pals that give something are kept.
const RANCH: &str = "MonsterFarm";
/// What Pals give at the ranch, and which of them.
const GIVES: [(&str, &[&str]); 3] = [("Milk", &["CowPal"]), ("Egg", &["ChickenPal"]), ("Honey", &["CuteButterfly", "SoldierBee"])];

/// What of all this may lie in the chests of the base.
pub fn materials() -> impl Iterator<Item = &'static str> {
    GIVES.iter().map(|(what, _)| *what).chain([FLOUR, WHEAT])
}

/// How many cakes are asked for.
fn asked(missions: &[Mission]) -> i64 {
    let cakes = |m: &Mission| if let Task::Have(items) = &m.task { items.iter().filter(|(what, _)| *what == CAKE).map(|(_, n)| *n).sum() } else { 0 };
    missions.iter().map(cakes).sum()
}

/// The kinds of which one is to be at the ranch, for each thing they give there.
pub fn tenders(missions: &[Mission]) -> Vec<&'static [&'static str]> {
    GIVES.iter().filter(|_| asked(missions) > 0).map(|(_, kinds)| *kinds).collect()
}

/// What is to be done next for the cakes: near the base what there is to do there; from `anywhere` the walk there as well, and the
/// hunt for who is missing at the ranch. None as long as all of it goes on by itself.
pub fn next(sight: &Sight, anywhere: bool) -> Option<Goal> {
    let missing = asked(sight.missions) - sight.bag.count(CAKE);
    let near = sight.home.is_some_and(|home| sight.me.at.flat(home) < NEARBY);
    if missing <= 0 || !near && !anywhere || (sight.aside)(CAKE) {
        return None;
    }
    let by = &mut HashMap::new();
    let Some(ranch) = at_base(sight, RANCH).next() else {
        let builds = sight.lore.known.contains(RANCH) && !(sight.aside)(RANCH);
        return if builds { with_materials(sight, RANCH, 1, Goal::Build(RANCH), by) } else { None };
    };
    if !ranch.done {
        return (!(sight.aside)(&ranch.id)).then(|| Goal::Work(ranch.clone()));
    }
    let needs = &sight.lore.costs.get(CAKE)?.needs;
    let lacks = |what: &str| needs.iter().find(|(item, _)| item.eq_ignore_ascii_case(what)).map_or(0, |(_, each)| each * missing) - sight.bag.stock(what);
    for (_, kinds) in GIVES.iter().filter(|(what, _)| lacks(what) > 0) {
        if kinds.iter().any(|kind| sight.camp.works.iter().any(|one| one == kind)) {
            continue;
        }
        if kinds.iter().any(|kind| sight.camp.has_waiting(kind)) {
            let palbox = at_base(sight, PALBOX).find(|b| b.done).filter(|_| !(sight.aside)("Station"));
            if let Some(palbox) = palbox {
                return Some(Goal::Station(palbox.clone(), None));
            }
        } else if anywhere && sight.bag.spheres() > 0 {
            if let Some(goal) = hunt(sight, kinds) {
                return Some(goal);
            }
        }
    }
    let flour = lacks(FLOUR);
    if flour > 0 {
        // (The mill goes by itself once it is set going, and does not take more meanwhile.)
        if (sight.aside)(FLOUR) || at_base(sight, "FlourMill").any(|mill| mill.making == Making::Something) {
            return None;
        }
        let each = sight.lore.costs.get(FLOUR)?.needs.iter().find(|(item, _)| item.eq_ignore_ascii_case(WHEAT)).map_or(1, |(_, n)| *n).max(1);
        let n = flour.min(sight.bag.stock(WHEAT) / each);
        return if n > 0 { make(sight, FLOUR, n, super::craft::place_for(FLOUR), by) } else { None };
    }
    // (As many as there is enough for: they take a good while, and the rest comes in meanwhile.)
    let n = needs.iter().map(|(item, each)| sight.bag.stock(item) / (*each).max(1)).min().unwrap_or(0).min(missing);
    if n > 0 {
        make(sight, CAKE, n, super::craft::place_for(CAKE), by)
    } else {
        None
    }
}
