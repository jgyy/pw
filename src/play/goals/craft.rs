//! Making and building: the plan of things, what each takes and where that comes from, and the next step towards one.

use std::collections::HashMap;

use super::super::camp::{Building, Making, BED};
use super::super::gather::LOCKED;
use super::super::AT_CAMP;
use super::pack::{BURDEN, REMEDIES};
use super::raise::{by_itself, ingots, mines_on, ORE, SMELTS};
use super::{away, bake, gear, hunt, worth_it, Goal, Sight, AT_HAND, BENCH, ERRAND, EXTRA, FULL, GROUNDS, HEAVY, LADEN, MENDS};

/// A thing the plan wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Want {
    /// a building near the camp
    Built(&'static str),
    /// as many of a building at the camp as Pals work there
    Each(&'static str),
    /// at least so many of an item in the pack; when fewer, as many more as the second number are made
    Kept(&'static str, i64, i64),
    /// at least so many of something that is gathered
    Got(&'static str, i64),
}

/// The furnace.
pub const FURNACE: &str = "BlastFurnace";
/// What it makes of ore.
pub const INGOT: &str = "CopperIngot";
/// What is made of ingots, and goes into much of what a base has.
pub const PARTS: &str = "MachineParts";

/// What is made of wood for the better buildings, and how many at a time: each takes ten pieces of wood.
pub const PLANKS: &str = "Processed_Wood";
/// See [`PLANKS`].
pub const AT_ONCE: i64 = 5;

/// The plan, each with the technology it takes (empty: none). (What is better than the plain things it begins with is seen to in
/// [`gear`].)
pub const PLAN: [(Want, &str); 31] = [
    (Want::Built("Workbench"), "Workbench"),
    (Want::Kept("Axe_Tier_00", 1, 1), "Product_Axe_Grade_01"),
    (Want::Kept("Pickaxe_Tier_00", 1, 1), "Product_Pickaxe_Grade_01"),
    (Want::Kept("Bat", 1, 1), "Battle_MeleeWeapon_Bat"),
    (Want::Built("PalBoxV2"), "PalBox"),
    (Want::Built("ItemChest"), "Infra_ItemChest_Grade_01"),
    (Want::Kept("PalSphere", 1, 5), ""),
    (Want::Built("CampFire"), "Product_Cooking_Grade_01"),
    (Want::Each(BED), "Infra_PalBed_Grade_01"),
    (Want::Kept("ClothArmor", 1, 1), "Battle_Armor_Grade_01_Cloth"),
    (Want::Built("PalFoodBox"), "PalFoodBox"),
    (Want::Got("Berries", 6), ""),
    (Want::Built("FarmBlockV2_Berries"), "Product_Farm_Berries"),
    (Want::Kept("Shield_01", 1, 1), "Shield_01"),
    (Want::Kept("PalSphere", 8, 8), ""),
    (Want::Kept("Bat2", 1, 1), "Battle_MeleeWeapon_Bat2"),
    (Want::Kept("Glider_Old", 1, 1), "Battle_Glider_Grade_01"),
    (Want::Kept(STEED.1, 1, 1), STEED.1),
    (Want::Built("StationDeforest2"), "Product_StationDeforest"),
    (Want::Built("StonePit"), "Product_StonePit"),
    (Want::Built("MonsterFarm"), "MonsterFarm"),
    (Want::Built("BlastFurnace"), "Product_Ingot_Grade_01_Copper"),
    (Want::Kept("PalSphere_Mega", 5, 8), "Special_PalSphere_Grade_02"),
    (Want::Built("CopperPit"), "Product_CopperPit"),
    (Want::Built("Lab"), "Lab"),
    (Want::Built("Expedition"), "Expedition"),
    (Want::Built("BaseCampWorkHard"), "BaseCampWorkHard"),
    (Want::Built("HatchingPalEgg"), "Special_HatchingPalEgg"),
    (Want::Built("CharacterRankUp"), "Special_PalRankUp"),
    (Want::Built("BreedFarm"), "BreedFarm"),
    (Want::Built("PalMedicineBox"), "PalMedicineBox"),
];
/// The kind of Pal that the character rides, and what it has to have for that.
pub const STEED: (&str, &str) = ("Boar", "SkillUnlock_Boar");
/// Materials that are made of others, and where: at a bench, or in a building of their own.
pub const MADE: [(&str, &str); 6] = [("cloth", BENCH), (INGOT, FURNACE), ("Charcoal", FURNACE), (PARTS, BENCH), (PLANKS, BENCH), ("Cement", FACTORY)];
/// The better bench, and the one for spheres.
pub const FACTORY: &str = "Factory_Hard_01";
/// See [`FACTORY`].
pub const SPHERERY: &str = "SphereFactory_Black_01";
/// What is made at a plain bench nowhere, by the game's own lists of what each of them makes, and where it is.
pub const ELSEWHERE: [(&str, &[&str]); 4] = [
    (
        FACTORY,
        &[
            "Axe_Tier_01",
            "Pickaxe_Tier_01",
            "Spear_2",
            "BronzeSword",
            "Sword",
            "BowGun",
            "Shield_02",
            "FurArmor",
            "FurArmorHeat",
            "FurArmorCold",
            "CopperArmor",
            "CopperArmorHeat",
            "CopperArmorCold",
            "CopperHelmet",
            "Glider_Good",
            "GrapplingGun",
            "FishingRod_01_1",
            "AutoMealPouch_Tier2",
            "Cement",
            "Cloth2",
        ],
    ),
    (SPHERERY, &["PalSphere_Mega", "PalSphere_Giga"]),
    ("CookingStove", &["Cake", "Pancake", "Salad", "JamBun", "Omelet"]),
    ("FlourMill", &["Flour"]),
];

/// What comes straight from the land, and what is gathered to get it (fiber comes with a tree's wood, seeds with
/// berries). Wool and leather are not here: they come with the Pals that are caught.
pub const RAW: [(&str, &str); 7] =
    [("Wood", "Wood"), ("Stone", "Stone"), ("Pal_crystal_S", "Pal_crystal_S"), ("Berries", "Berries"), ("CopperOre", "CopperOre"), ("Fiber", "Wood"), ("BerrySeeds", "Berries")];
/// What comes from Pals when they are caught or beaten, and from which.
pub const SHED: [(&str, &[&str]); 9] = [
    ("bone", &["CuteFox", "Boar"]),
    ("PalFluid", &["Ganesha", "FlyingManta", "KendoFrog", "BluePlatypus"]),
    ("FireOrgan", &["Kitsunebi", "FlameBambi"]),
    ("Leather", &["Kitsunebi", "Boar", "Deer", "CuteFox", "LeafMomonga"]),
    ("IceOrgan", &["Penguin"]),
    ("ElectricOrgan", &["Hedgehog"]),
    ("Venom", &["DreamDemon", "NightFox"]),
    ("WheatSeeds", &["LeafMomonga", "WindChimes", "Carbunclo", "DandelionGirl"]),
    ("PalOil", &["NaughtyCat", "SweetsSheep", "LazyCatfish"]),
];
/// What the items that Pals wear begin with, and the bench where they are made.
pub const GEAR: (&str, &str) = ("SkillUnlock_", "WorkBench_SkillUnlock");

/// The materials that may lie in the camp's chests.
pub fn materials() -> Vec<&'static str> {
    RAW.iter()
        .map(|(what, _)| *what)
        .chain(MADE.iter().map(|(what, _)| *what))
        .chain(SHED.iter().map(|(what, _)| *what))
        .chain(["Wool", "PalCrystal_Ex", "AncientParts3", "Mushroom", "CaveMushroom", "Poppy", "Herbs", "Coal", "Sulfur"])
        .chain(REMEDIES)
        .chain(bake::materials())
        .collect()
}

/// Everything the plan makes and builds, and whether it is built (for looking up what it costs).
pub fn things() -> impl Iterator<Item = (&'static str, bool)> {
    let wanted = PLAN.iter().filter_map(|(want, _)| match want {
        Want::Built(what) | Want::Each(what) => Some((*what, true)),
        Want::Kept(what, ..) => Some((*what, false)),
        Want::Got(..) => None,
    });
    wanted.chain(MADE.iter().map(|(what, _)| *what).chain(gear::things()).map(|what| (what, false))).chain([(MENDS, true), (bake::FLOUR, false)])
}

/// Where an item is made: what Pals wear has a bench of its own, and so has much else.
pub fn place_for(item: &str) -> &'static str {
    if item.starts_with(GEAR.0) {
        return GEAR.1;
    }
    ELSEWHERE.iter().find(|(_, all)| all.contains(&item)).map_or(BENCH, |(place, _)| place)
}

/// The next thing in the plan that can be done where the character is; else, when that is worth the walk, at the camp;
/// else gathering what anything in the plan is short of, so that one round brings home what several things take.
pub fn plan(sight: &Sight, chores: usize) -> Goal {
    let known = PLAN.iter().filter(|(_, technology)| technology.is_empty() || sight.lore.known.contains(*technology));
    let (mut by, mut short, mut home, mut later) = (HashMap::new(), Vec::new(), Vec::new(), 0);
    for (want, _) in known {
        // (What comes later in the plan is got in the next round.)
        let full = !short.is_empty() && HEAVY.0.iter().filter_map(|item| by.get(*item)).sum::<i64>() > HEAVY.1;
        // (Nor is a walk to the camp worth the saddle alone: it is made when there is something else to do there.)
        if matches!(want, Want::Kept(item, ..) if *item == STEED.1) && away(sight).is_some() {
            continue;
        }
        // (What the camp's buildings take is got at the camp, not carried there from all over the world.)
        if matches!(want, Want::Built(what) | Want::Each(what) if *what != BENCH) && away(sight).is_some() {
            match towards(sight, *want, &mut by.clone()) {
                Some(Goal::Gather(_)) => later += 1,
                Some(goal) => home.push(goal),
                None => {}
            }
            continue;
        }
        let Some(goal) = towards(sight, *want, &mut by).filter(|goal| !full || !matches!(goal, Goal::Gather(_))) else { continue };
        match goal {
            Goal::Gather(what) => what.into_iter().for_each(|item| {
                if !short.contains(&item) {
                    short.push(item)
                }
            }),
            Goal::Make(what, n, at) if sight.me.at.flat(at.at) > AT_HAND => home.push(Goal::Make(what, n, at)),
            goal => return goal,
        }
    }
    let errands = home.len() + later + chores;
    if let Some(goal) = home.into_iter().next().filter(|_| worth_it(sight, errands) || short.is_empty() && sight.me.load > LADEN) {
        return goal;
    }
    if let Some(camp) = sight.home.filter(|_| later > 0 && worth_it(sight, errands) && !(sight.aside)("Home")) {
        return Goal::Home(camp);
    }
    let heavy = |item: &str| HEAVY.0.iter().any(|heavy| item.eq_ignore_ascii_case(heavy));
    if sight.me.load > LADEN {
        // (Only what the first thing is short of that could be made: that takes more off its back than it puts there.
        // Without even that it would carry the rest about for ever.)
        let last = short.iter().copied().find(|item| heavy(item)).filter(|_| sight.me.load < FULL);
        short.retain(|item| !heavy(item) || Some(*item) == last);
    }
    let keys = LOCKED.iter().filter(|(.., key)| sight.bag.count(key) > 0).map(|(_, chest, _)| *chest);
    Goal::Gather(short.into_iter().chain(EXTRA).chain(keys).collect())
}

/// Putting up what the plan has for the camp when all that it takes lies there, or making what is missing of it, while the character is
/// there: that takes a moment, and left until no mission waits it would never be done.
pub fn handy(sight: &Sight) -> Option<Goal> {
    let here = sight.home.is_some_and(|home| sight.me.at.flat(home) < AT_CAMP);
    let built = PLAN.iter().filter(|(want, technology)| here && matches!(want, Want::Built(what) if *what != BENCH) && (technology.is_empty() || sight.lore.known.contains(*technology)));
    built.filter_map(|(want, _)| towards(sight, *want, &mut HashMap::new())).find(|goal| matches!(goal, Goal::Build(_) | Goal::Make(..)))
}

/// What is still to be done for something the plan wants; none when it is there, or cannot be had now. What it takes
/// is set `by`, so that what comes later in the plan does not use it up.
pub fn towards(sight: &Sight, want: Want, by: &mut HashMap<String, i64>) -> Option<Goal> {
    match want {
        Want::Built(what) if (sight.aside)(what) || sight.buildings.iter().any(|b| b.what == what) => None,
        Want::Each(what) if (sight.aside)(what) || lacking(sight, what) == 0 => None,
        Want::Built(what) | Want::Each(what) => with_materials(sight, what, 1, Goal::Build(what), by),
        Want::Kept(what, least, _) if (sight.aside)(what) || sight.bag.count(what) >= least || gear::outdone(sight.bag, what) => None,
        Want::Kept(what, _, more) => make(sight, what, more, place_for(what), by),
        Want::Got(what, least) if sight.bag.count(what) >= least => None,
        Want::Got(what, _) => Some(Goal::Gather(vec![what])),
    }
}

/// How many of a building are missing at the camp for each who works there to have one.
pub fn lacking(sight: &Sight, what: &str) -> usize {
    let there = sight.home.map_or(0, |home| sight.buildings.iter().filter(|b| b.what == what && home.flat(b.at) < GROUNDS).count());
    (sight.camp.workers as usize).saturating_sub(there)
}

/// Making `n` of an item at a bench (or another building: `place`), or first getting what it takes. With no bench at hand
/// one is put up on the spot: it takes less than the walk. Nothing else is: what is made there waits for its building.
pub fn make(sight: &Sight, what: &'static str, n: i64, place: &'static str, by: &mut HashMap<String, i64>) -> Option<Goal> {
    // (What takes nothing is made nowhere, for all that the game has a recipe for it: the key spheres are won from bosses.)
    if sight.lore.costs.get(what).is_some_and(|cost| cost.needs.is_empty()) {
        return None;
    }
    // (Near the camp its own benches are at hand, with what is in its chests: none is put up a hundred metres from there.)
    let base = |b: &Building| sight.home.is_some_and(|home| sight.me.at.flat(home) < ERRAND && home.flat(b.at) < GROUNDS);
    let at_hand = |b: &&Building| sight.me.at.flat(b.at) < AT_HAND || base(b);
    let mut places = sight.buildings.iter().filter(|b| b.what == place && b.done);
    let found = if place == BENCH { places.find(at_hand) } else { places.next() };
    // (One it has put up but not finished yet has taken its materials already, and one that is at something has taken those of
    // what it makes: that is finished first, or it would go and get them all again.)
    let begun = |b: &&Building| b.making != Making::Nothing || !b.done && found.is_none();
    if let Some(begun) = sight.buildings.iter().filter(|b| b.what == place && (place != BENCH || at_hand(b)) && !(sight.aside)(&b.id)).find(begun) {
        // (A furnace is at it without the character, which does something else meanwhile.)
        return match begun {
            _ if by_itself(sight.me, begun) => None,
            _ if place == FURNACE && begun.making == Making::Made && mines_on(sight, begun) => Some(Goal::Gather(vec![ORE.0])),
            _ => Some(Goal::Work(begun.clone())),
        };
    }
    if found.is_none() && place == GEAR.1 && !(sight.aside)(place) {
        // (What the thing itself takes is got first, and the bench put up where it has all of it.)
        let bench = with_materials(sight, place, 1, Goal::Build(place), by)?;
        return with_materials(sight, what, n, bench, by);
    }
    let found = if place == BENCH { found } else { Some(found?) };
    let n = if place == FURNACE { n.max(ingots(sight).min(ORE.1 / 2)) } else { n };
    let n = sight.lore.costs.get(what).map_or(n, |cost| cost.goes(n));
    // (With as much on its back as it can run with it smelts what it has got, and comes again with the rest.)
    let has = sight.lore.costs.get(what).and_then(|cost| cost.needs.iter().map(|(item, each)| sight.bag.stock(item) / (*each).max(1)).min());
    let n = has.filter(|has| place == FURNACE && sight.me.load > BURDEN.1 && *has >= SMELTS).map_or(n, |has| n.min(has));
    let n = if what == PLANKS { n.min(has.unwrap_or(0).max(AT_ONCE)) } else { n };
    let goal = with_materials(sight, what, n, found.map_or(Goal::Build(BENCH), |bench| Goal::Make(what, n, bench.clone())), by)?;
    match goal {
        Goal::Build(BENCH) if (sight.aside)(BENCH) => None,
        Goal::Build(BENCH) => with_materials(sight, BENCH, 1, Goal::Build(BENCH), by),
        goal => Some(goal),
    }
}

/// `then`, when the materials for `n` of `what` are there, besides those set `by`; else getting the ones that are not.
/// None when one of them can be neither gathered nor made.
pub fn with_materials(sight: &Sight, what: &str, n: i64, then: Goal, by: &mut HashMap<String, i64>) -> Option<Goal> {
    let (mut short, mut make_first) = (Vec::new(), None);
    for (item, each) in &sight.lore.costs.get(what)?.needs {
        let set = by.entry(item.to_lowercase()).or_insert(0);
        *set += each * n;
        let missing = *set - sight.has(item, &then);
        if missing <= 0 {
            continue;
        }
        if let Some((made, place)) = MADE.iter().find(|(made, _)| made.eq_ignore_ascii_case(item)) {
            make_first.get_or_insert((*made, missing, *place));
            continue;
        }
        if let Some((_, kinds)) = SHED.iter().find(|(part, _)| part.eq_ignore_ascii_case(item)) {
            return (sight.bag.spheres() > 0).then(|| hunt(sight, kinds))?;
        }
        let (_, from) = RAW.iter().find(|(raw, _)| raw == item)?;
        if !short.contains(from) {
            short.push(from);
        }
    }
    match make_first {
        // (What would not be made just now would not be now either: it walked up to the same furnace over and over for it.)
        Some((made, ..)) if (sight.aside)(made) => None,
        Some((made, missing, place)) => make(sight, made, missing, place, by),
        None => Some(if short.is_empty() { then } else { Goal::Gather(short) }),
    }
}
