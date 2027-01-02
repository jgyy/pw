//! What matters most, given how the character is, what it carries and knows, and what is about it: a plan of things to
//! make and build in order, with eating, learning and catching Pals in between.

mod gear;
pub mod missions;
pub mod pack;
pub mod raise;

use std::collections::HashMap;

use super::camp::{palbox, Building, Camp, Making, BED, MENDS};
use super::gather::LOCKED;
use super::lore::Lore;
use super::roads::Roads;
use super::senses::{Bag, Me, Other, Slot};
use super::wilds::chiefs::{self, Chief};
use super::wilds::{self, Haunt};
use crate::bridge::model::Place;
use missions::{Mission, Task};
use pack::{lighten, stow, stray, unload, BURDEN};
use raise::{by_itself, ingots, mines_on, raised, raising, ORE, SMELTS};

/// Something to be done.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// eat what is in this place of the pack
    Eat(String),
    /// give what is in this place of the pack to a Pal that goes with the character
    Feed(String, String),
    /// use up an item in this place of the pack: on the character itself, or on a Pal that goes with it
    Use(String, String, Option<String>),
    /// put what is in this place of the pack to use instead of what is in that one: something better (its name)
    Wear(String, String, String),
    /// have what is worn repaired
    Repair(Building),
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
    /// see to the Pals at the Palbox: who goes with the character, who works, and who has to come round
    Station(Building, Option<&'static str>),
    /// raise the camp's level
    Upgrade(Building),
    /// get back what was dropped where the character died
    Fetch(Place),
    /// catch a Pal
    Catch(Other),
    /// fight off one of those who raid the base
    Defend(Other),
    /// look for a kind of Pal where it lives
    Seek(String, Place),
    /// go to an area of the world (its name) where it never was
    Visit(String, Place),
    /// go where a boss out in the land is (the name of its place), and beat it
    Boss(String, Place),
    /// gather whatever is nearest of these
    Gather(Vec<&'static str>),
    /// go to where a mission (its name) leads, and talk to who is there
    Go(&'static str, Place),
    /// open the survival guide
    Guide,
    /// jump, and open the glider
    Glide,
    /// go back to the camp, where there is enough to do
    Home(Place),
    /// put what there is too much of (the places in the pack, and how many of each) into a chest
    Store(Building, Vec<(String, i64)>),
    /// take what is of use back out of a chest that the base does not reach: nothing there is made of what lies in it
    Regain(Building),
    /// throw away what there is too much of
    Shed(Vec<(String, i64)>),
}

impl Goal {
    /// Where it leads, when it is a walk.
    pub fn leads(&self) -> Option<Place> {
        match self {
            Self::Defend(foe) => Some(foe.at),
            Self::Go(_, to) | Self::Home(to) | Self::Fetch(to) | Self::Seek(_, to) | Self::Visit(_, to) | Self::Boss(_, to) => Some(*to),
            _ => self.at().map(|building| building.at),
        }
    }

    /// The building it is done at, when it is at one.
    pub fn at(&self) -> Option<&Building> {
        match self {
            Self::Repair(at) | Self::Work(at) | Self::Make(.., at) | Self::Station(at, _) | Self::Upgrade(at) | Self::Store(at, _) | Self::Regain(at) => Some(at),
            _ => None,
        }
    }
}

impl std::fmt::Display for Goal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Goal::Eat(_) => write!(f, "eating"),
            Goal::Feed(..) => write!(f, "feeding a Pal"),
            Goal::Use(_, item, _) => write!(f, "using a {item}"),
            Goal::Wear(_, _, item) => write!(f, "taking the {item} instead of what it had"),
            Goal::Repair(_) => write!(f, "repairing what is worn"),
            Goal::Grow => write!(f, "growing stronger"),
            Goal::Learn(what) => write!(f, "learning {what}"),
            Goal::Work(at) => write!(f, "working at the {}", at.what),
            Goal::Make(what, n, _) => write!(f, "making {n} {what}"),
            Goal::Build(what) => write!(f, "building a {what}"),
            Goal::Station(_, None) => write!(f, "seeing to the Pals at the Palbox"),
            Goal::Station(_, Some(kind)) => write!(f, "getting a {kind} from the Palbox to go along"),
            Goal::Upgrade(_) => write!(f, "raising the camp's level"),
            Goal::Fetch(_) => write!(f, "getting back what was dropped"),
            Goal::Catch(pal) => write!(f, "catching a {} of level {}", pal.kind, pal.level),
            Goal::Defend(foe) => write!(f, "defending the base against a {}", foe.kind),
            Goal::Seek(kind, _) => write!(f, "looking for a {kind} where it lives"),
            Goal::Visit(area, _) => write!(f, "going to see {area}"),
            Goal::Boss(name, _) => write!(f, "going after the {name}"),
            Goal::Gather(what) => write!(f, "gathering {}", what.join(", ")),
            Goal::Go(mission, _) => write!(f, "going where {mission} leads"),
            Goal::Guide => write!(f, "opening the survival guide"),
            Goal::Glide => write!(f, "opening its glider"),
            Goal::Home(_) => write!(f, "going back to the camp"),
            Goal::Store(..) => write!(f, "putting into a chest what there is too much of"),
            Goal::Regain(_) => write!(f, "taking what is of use out of a chest that the base does not reach"),
            Goal::Shed(_) => write!(f, "throwing away what there is too much of"),
        }
    }
}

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
const FURNACE: &str = "BlastFurnace";
/// What it makes of ore.
const INGOT: &str = "CopperIngot";
/// What is made of ingots, and goes into much of what a base has.
const PARTS: &str = "MachineParts";

/// What is made of wood for the better buildings, and how many at a time: each takes ten pieces of wood.
const PLANKS: &str = "Processed_Wood";
/// See [`PLANKS`].
const AT_ONCE: i64 = 5;

/// The plan, each with the technology it takes (empty: none). (What is better than the plain things it begins with is seen to in
/// [`gear`].)
const PLAN: [(Want, &str); 29] = [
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
    (Want::Built("Lab"), "Lab"),
    (Want::Built("Expedition"), "Expedition"),
    (Want::Built("BaseCampWorkHard"), "BaseCampWorkHard"),
    (Want::Built("HatchingPalEgg"), "Special_HatchingPalEgg"),
    (Want::Built("CharacterRankUp"), "Special_PalRankUp"),
    (Want::Built("BreedFarm"), "BreedFarm"),
];
/// The kind of Pal that the character rides, and what it has to have for that.
pub const STEED: (&str, &str) = ("Boar", "SkillUnlock_Boar");
/// Materials that are made of others, and where: at a bench, or in a building of their own.
const MADE: [(&str, &str); 5] = [("cloth", BENCH), (INGOT, FURNACE), (PARTS, BENCH), (PLANKS, BENCH), ("Cement", FACTORY)];
/// The better bench, and the one for spheres.
const FACTORY: &str = "Factory_Hard_01";
/// See [`FACTORY`].
const SPHERERY: &str = "SphereFactory_Black_01";
/// What is made at a plain bench nowhere, by the game's own lists of what each of them makes, and where it is.
const ELSEWHERE: [(&str, &[&str]); 4] = [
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
const RAW: [(&str, &str); 7] =
    [("Wood", "Wood"), ("Stone", "Stone"), ("Pal_crystal_S", "Pal_crystal_S"), ("Berries", "Berries"), ("CopperOre", "CopperOre"), ("Fiber", "Wood"), ("BerrySeeds", "Berries")];
/// What comes from Pals when they are caught or beaten, and from which.
const SHED: [(&str, &[&str]); 9] = [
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
/// How many levels above the character's own a Pal it looks for may be, and with how many spheres it looks for new kinds.
const ABOVE: i64 = 1;
/// See [`ABOVE`].
const READY: i64 = 5;
/// How many Pals in good health go with the character before it goes after a boss.
const BACKED: usize = 3;
/// What the way to where it is going already counts for, of its length, against the ways to other missions.
const UNDER_WAY: f64 = 0.6;
/// How many times as far as the base the place may be where a mission leads, for that to come first while the character is out: home and
/// out again is a longer way than on from here.
const FIRST: f64 = 2.0;
/// What is worth a stop whenever something is being gathered.
const EXTRA: [&str; 7] = ["Chest", "Relic", "Statue", "Egg", "Note", "Gift", "PalSphere"];
/// How much food, by what it fills of a stomach of a hundred, is enough to carry: with less, berries are worth a stop.
const LARDER: i64 = 150;
/// What the Pals that go with the character are fed, the first there is: what the character would rather not eat itself.
const FODDER: [&str; 6] = ["Meat_SheepBall", "Meat_ChickenPal", "Mushroom", "Egg", "BakedBerries", "Berries"];
/// The share of a full stomach under which the character eats, and under which food comes before all else.
const HUNGRY: (f64, f64) = (0.7, 0.3);
/// The heart of the camp.
const PALBOX: &str = "PalBoxV2";
/// Where things are made.
const BENCH: &str = "Workbench";
/// The load, as a share of what can be carried, over which no more materials are gathered.
const LADEN: f64 = 0.6;
/// The load over which nothing heavy at all is gathered: over the whole of it the character cannot run.
const FULL: f64 = 0.7;
/// The materials that weigh the most, and how many of them are got in one round at the most: with more the character
/// can hardly walk, and cannot run from anybody.
const HEAVY: ([&str; 4], i64) = (["wood", "stone", "pal_crystal_s", "copperore"], 50);
/// How worn something is when it is repaired: at a bench that is near by, and for a bench to be put up for it (broken, it
/// does nothing).
const WORN: (f64, f64) = (0.4, 0.9);
/// How the names of the items begin that do some good for ever once they are used, and whether it is a Pal that uses them: books
/// that give technology points, remedies that make the character stronger, and manuals that a Pal learns from.
const USED: [(&str, bool); 3] = [("TechnologyBook_", false), ("Elixir_", false), ("ExpBoost_", true)];
/// What the names of things begin with that people give the character for a mission.
const GIVEN: &str = "QuestItem_";
/// How far off what was dropped may be to be fetched before anything else.
const DETOUR: f64 = 90_000.0;
/// How far from the camp is still near by, and how far off a bench is used rather than another put up.
const NEARBY: f64 = 9000.0;
/// How far an area never seen may be for a mission to wait for it, and how far it goes for one otherwise.
const SIGHTS: (f64, f64) = (30_000.0, 120_000.0);
/// How much longer going aside may make the walk to where a mission leads, as a share of how far off it may be.
const ROUND: f64 = 0.6;
/// How far about its Palbox the Pals of the camp get about.
pub const GROUNDS: f64 = 4000.0;
/// See [`NEARBY`].
const AT_HAND: f64 = 7000.0;
/// How far from the camp its own missions come before others: a hunt for something that is missing there leads away from it.
const HUNTED: f64 = 90_000.0;
/// How long a walk to the camp one errand there is worth.
const ERRAND: f64 = 15000.0;
/// How many levels above the boss of a tower it goes in to it: the boss has some thirty times as much health as the character.
const MATCH: i64 = 5;
/// The health the character needs to go back to where it died.
const WELL: f64 = 0.7;

/// All that is weighed.
pub struct Sight<'a> {
    /// the Pal it is out to catch and is fighting right now
    pub fights: Option<&'a Other>,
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
    /// where the camp is, when there is one
    pub home: Option<Place>,
    /// where it can travel from and to
    pub roads: &'a Roads,
    /// the Pals it could catch, the nearest first
    pub pals: &'a [Other],
    /// the nearest of them that is of a kind never caught, when it is close by
    pub new: Option<&'a Other>,
    /// all that could be caught near by, those too of kinds there are enough of
    pub wild: &'a [Other],
    /// the Pals it could catch that are to be seen further off
    pub afar: &'a [Other],
    /// where wild Pals live
    pub haunts: &'a [Haunt],
    /// the bosses out in the land
    pub chiefs: &'a [Chief],
    /// the nearest area it never was in
    pub area: Option<&'a (String, Place)>,
    /// whether a kind was never caught
    pub fresh: &'a dyn Fn(&str) -> bool,
    /// the missions under way
    pub missions: &'a [Mission],
    /// those who raid the base
    pub raiders: &'a [Other],
    /// where what was dropped at the last death lies
    pub grave: Option<Place>,
    /// what the last repair was short of
    pub lacks: &'a [(String, i64)],
    /// where it has set out for: what it was last on its way to
    pub now: Option<&'a Goal>,
    /// what did not go well lately, left aside for a while
    pub aside: &'a dyn Fn(&str) -> bool,
}

impl Sight<'_> {
    /// How far off a place is, as centimetres of way: on foot, or by the statues it can travel between where that is shorter.
    fn off(&self, place: Place) -> f64 {
        self.roads.far(self.me.at, place)
    }
}

/// The materials that may lie in the camp's chests.
pub fn materials() -> Vec<&'static str> {
    RAW.iter().map(|(what, _)| *what).chain(MADE.iter().map(|(what, _)| *what)).chain(SHED.iter().map(|(what, _)| *what)).chain(["Wool", "PalCrystal_Ex"]).collect()
}

/// What to eat next with so much of the stomach empty, of a hundred: what fills the most of it without going to waste.
fn meal<'a>(bag: &'a Bag, lore: &Lore, empty: f64) -> Option<&'a Slot> {
    let food = bag.slots.iter().filter_map(|slot| lore.fills.get(&slot.item).filter(|fills| **fills > 0 && slot.count > 0).map(|fills| (slot, *fills)));
    food.min_by_key(|(_, fills)| if *fills as f64 <= empty { (0, -fills) } else { (1, *fills) }).map(|(slot, _)| slot)
}

/// What is worth turning aside for on a long walk: what counts for the achievements, what spheres are made of while there
/// is little of it, and berries while there is little to eat.
pub fn besides(bag: &Bag, lore: &Lore) -> Vec<&'static str> {
    let larder: i64 = bag.slots.iter().map(|slot| lore.fills.get(&slot.item).copied().unwrap_or(0) * slot.count).sum();
    let berries = (larder < LARDER).then_some("Berries");
    let keys = LOCKED.iter().filter(|(.., key)| bag.count(key) > 0).map(|(_, chest, _)| *chest);
    let crystal = ["Pal_crystal_S"].into_iter().filter(|item| bag.count(item) < 10);
    EXTRA.into_iter().chain(keys).chain(crystal).chain(berries).collect()
}

/// Everything the plan makes and builds, and whether it is built (for looking up what it costs).
pub fn things() -> impl Iterator<Item = (&'static str, bool)> {
    let wanted = PLAN.iter().filter_map(|(want, _)| match want {
        Want::Built(what) | Want::Each(what) => Some((*what, true)),
        Want::Kept(what, ..) => Some((*what, false)),
        Want::Got(..) => None,
    });
    wanted.chain(MADE.iter().map(|(what, _)| *what).chain(gear::things()).map(|what| (what, false))).chain([(MENDS, true)])
}

/// What in the pack does some good for ever once it is used: a book, a remedy, or a manual for a Pal to read.
fn used(sight: &Sight) -> Option<Goal> {
    sight.bag.slots.iter().filter(|slot| slot.count > 0 && !(sight.aside)(&slot.item)).find_map(|slot| {
        let (_, by_pal) = USED.iter().find(|(begin, _)| slot.item.starts_with(begin))?;
        let pal = if *by_pal { Some(sight.camp.pupil.clone()?) } else { None };
        Some(Goal::Use(slot.id.clone(), slot.item.clone(), pal))
    })
}

/// What to do next.
pub fn next(sight: &Sight) -> Goal {
    let Sight { me, bag, lore, .. } = sight;
    // (In the middle of a fight nobody is fed and nothing is learnt: all that can wait until it is over.)
    if let Some(pal) = sight.fights.filter(|_| bag.spheres() > 0) {
        return Goal::Catch(pal.clone());
    }
    let food = meal(bag, lore, (1.0 - me.food) * 100.0);
    if let Some(slot) = food.filter(|_| me.food < HUNGRY.0 && !(sight.aside)("Eat")) {
        return Goal::Eat(slot.id.clone());
    }
    let fodder = FODDER.iter().find_map(|item| bag.slots.iter().find(|s| s.item == *item)).or(food);
    if let (Some(pal), Some(slot), false) = (&sight.camp.hungry, fodder, (sight.aside)("Feed")) {
        return Goal::Feed(slot.id.clone(), pal.clone());
    }
    if let Some(goal) = raise::defend(sight) {
        return goal;
    }
    if let Some(goal) = used(sight) {
        return goal;
    }
    if let Some(goal) = gear::wear(sight) {
        return goal;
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
    // (What weighs it down is thrown off before it sets out for anything: that takes a moment, and all that it runs, climbs and
    // fights afterwards goes the better for it.)
    if let Some(goal @ Goal::Shed(_)) = unload(sight) {
        return goal;
    }
    // (With no room in the pack nothing is picked up any more, and nothing made is taken.)
    let stows = stow(sight);
    let full = sight.bag.free.is_some_and(|free| free <= 1);
    if let Some(goal) = stows.clone().filter(|_| full) {
        return goal;
    }
    // (What is begun where it stands is finished before it sets out for anything, even for the chest with a few places left; first of all
    // what a mission wants: cloth left lying on a bench keeps nobody warm, and nobody sleeps in half a bed.)
    let begun = |chore: &Goal| matches!(chore, Goal::Work(at) if me.at.flat(at.at) < NEARBY / 3.0);
    let wanted = |chore: &Goal| matches!(chore, Goal::Work(at) if sight.missions.iter().any(|m| matches!(m.task, Task::Build(what, _) if what == at.what)));
    if let Some(goal) = chores(sight).into_iter().filter(begun).min_by_key(|chore| !wanted(chore)).or_else(|| gear::warm(sight)) {
        return goal;
    }
    // (Nor does it go on with a heavy pack past a chest: with what it gets besides it could only crawl.)
    if let Some(goal) = stows.or_else(|| lighten(sight, false)).or_else(|| stray(sight)) {
        return goal;
    }
    // (And what is worn is repaired where there is a bench for it, before it sets out; what is broken anywhere, when it has what that
    // takes: with an axe a rock takes five times as long as with a pickaxe.)
    let bench = sight.buildings.iter().any(|b| b.what == MENDS && b.done && me.at.flat(b.at) < NEARBY);
    // (For a bench without the wood for it there is the camp, with what its chests hold: nobody fells a tree with a broken axe.)
    let camp = sight.home.map(|home| (home, sight.off(home))).filter(|(_, far)| *far < HUNTED);
    let mends = mend(sight).and_then(|goal| match (&goal, camp) {
        (Goal::Gather(_), None) if !bench => None,
        (Goal::Gather(_), Some((home, far))) if !bench && far > super::AT_CAMP * 0.6 => Some(Goal::Home(home)),
        _ => Some(goal),
    });
    if let Some(goal) = mends {
        return goal;
    }
    // (Where a mission leads is gone to first when it is close by, before the long walk to what was dropped.)
    let close = |m: &&Mission| matches!(m.task, Task::Go(place) | Task::Meet(place) if me.at.flat(place) < NEARBY) && !(sight.aside)(m.id);
    if let Some(Mission { id, task: Task::Go(place) | Task::Meet(place), .. }) = sight.missions.iter().find(close) {
        return Goal::Go(id, *place);
    }
    // (So is somebody close by who wants to see, or to have, a Pal that goes along: it came here for them.)
    let brings = |m: &&Mission| matches!(m.task.place(), Some(place) if me.at.flat(place) < NEARBY && !m.task.asks().is_empty()) && !(sight.aside)(m.id);
    if let Some(goal) = sight.missions.iter().filter(brings).filter_map(|m| on_mission(sight, m, None)).find(|goal| matches!(goal, Goal::Go(..))) {
        return goal;
    }
    // (Nothing that leads far off is set out for without the best it can have to fight with and to wear. What lies where it died is
    // fetched first when that is the nearer.)
    let fetches = sight.grave.zip(sight.home).is_some_and(|(grave, home)| me.health > WELL && !(sight.aside)("Fetch") && sight.off(grave) < sight.off(home));
    if let Some(goal) = gear::kit(sight).filter(|_| !fetches) {
        return goal;
    }
    let mission = sight.missions.iter().filter(|m| !(sight.aside)(m.id)).find_map(|m| on_mission(sight, m, food.map(|slot| slot.id.as_str())));
    let mission = mission.map(|first| nearest(sight, first));
    // (Once it is on its way to where one leads, nothing that has to be done at the base first for another turns it round.)
    let bound = match sight.now {
        Some(Goal::Go(id, _)) if sight.home.is_some_and(|home| sight.off(home) > super::AT_CAMP) => sight.missions.iter().find(|m| m.id == *id && !(sight.aside)(m.id)),
        _ => None,
    };
    let bound = bound.and_then(|m| on_mission(sight, m, None)).filter(|goal| matches!(goal, Goal::Go(..)) && matches!(mission, Some(Goal::Station(..)) | None));
    let mission = bound.or(mission);
    // (It is a long walk back to the camp for one that somebody asks for: another that is asked for as well is caught first, when it
    // lives no further off than that.)
    let mission = match mission {
        Some(Goal::Station(palbox, kind)) if sight.off(palbox.at) > ERRAND => {
            let near = |goal: &Goal| matches!(goal, Goal::Seek(_, at) if sight.off(*at) < sight.off(palbox.at)) || matches!(goal, Goal::Catch(_));
            let others = sight.missions.iter().filter(|m| !(sight.aside)(m.id) && !m.task.asks().is_empty());
            others.filter_map(|m| on_mission(sight, m, None)).find(near).or(Some(Goal::Station(palbox, kind)))
        }
        mission => mission,
    };
    // (The base comes first as long as the character is there, or nearer to it than to where a mission leads. But what it has set out
    // for it goes through with: for something that turns up at the base meanwhile, such as ingots that are ready, or a building there was
    // no room for, it would run to and fro between the two. The one a mission asks for is what it set out for as well.)
    let under_way = mission.as_ref().is_some_and(|goal| matches!(goal, Goal::Catch(_)) || sight.now.is_some_and(|now| now.to_string() == goal.to_string()));
    // (Nor is a hunt for something the base needs broken off half-way for a mission that happens to be nearer by then. One for somebody
    // who asks for a Pal is over when that is not to be had any more, as by day, and goes on to the next mission.)
    let hunts = matches!(sight.now, Some(Goal::Seek(kind, _)) if !sight.missions.iter().any(|m| m.task.asks().contains(&kind.as_str())));
    let nearer = match &mission {
        Some(Goal::Go(_, place) | Goal::Boss(_, place)) if !hunts => sight.home.is_some_and(|home| sight.off(*place) < sight.off(home) * if sight.off(home) > super::AT_CAMP { FIRST } else { 1.0 }),
        _ => false,
    };
    let reach = if under_way || nearer { super::AT_CAMP } else { HUNTED };
    // (With hardly anybody left to fight for it, it does turn back.)
    let cares = reach == HUNTED || sight.home.is_some_and(|home| sight.off(home) < reach) || sight.camp.fainted > 0 && sight.camp.going.len() < BACKED;
    if let Some(goal) = caring(sight).filter(|_| cares).or_else(|| raising(sight, reach)) {
        // (Nor does such a hunt come before an errand at the base.)
        let errand = mission.clone().filter(|errand| matches!(errand, Goal::Station(..)) && matches!(goal, Goal::Seek(..)));
        return errand.unwrap_or(goal);
    }
    if let Some(grave) = sight.grave.filter(|_| me.health > WELL && !(sight.aside)("Fetch")) {
        // (A Pal the mission is after that shows itself on the way there is not run past.)
        // (Far off it waits: what it holds is not worth running there and back again for, with something else to do here.)
        if sight.off(grave) > DETOUR && mission.is_some() {
            return mission.unwrap_or(Goal::Fetch(grave));
        }
        let shows = |at: Place| me.at.flat(at) < SIGHTS.0 / 4.0 && sight.afar.iter().any(|pal| pal.at == at);
        return mission.filter(|goal| matches!(goal, Goal::Catch(_)) || matches!(goal, Goal::Seek(_, at) if shows(*at))).unwrap_or(Goal::Fetch(grave));
    }
    let chores = chores(sight);
    // (Of one that the mission wants and one of a new kind, the nearer comes first: either may run away meanwhile.)
    let sought = match &mission {
        Some(Goal::Catch(pal)) => Some(pal),
        _ => None,
    };
    let nearer = |pal: &&Other| sought.is_none_or(|sought| me.at.far(pal.at) < me.at.far(sought.at));
    if let Some(pal) = sight.new.filter(|_| bag.spheres() > 0).filter(nearer) {
        return Goal::Catch(pal.clone());
    }
    // (One of a kind it never caught that is to be seen, and an area it never saw, count for the achievements: they are worth
    // going round by when they are close. What it has set out for it goes through with, or it would go back and forth.)
    let now = sight.now.map(Goal::to_string);
    let on = |goal: &Goal| now.as_ref().is_some_and(|now| *now == goal.to_string());
    // (Nor does what a mission has it make, build or get wait for more than what is all but in its way.)
    let bound = mission.as_ref().is_some_and(|goal| matches!(goal, Goal::Catch(_) | Goal::Make(..) | Goal::Build(_) | Goal::Gather(_) | Goal::Station(..)) || on(goal));
    let fit = me.health > WELL && me.load < 1.0;
    // (Near is not enough on the way to somewhere: from one to the next, each of them near, it would get ever further from
    // where the mission leads, and have to come all the way back. What going aside adds to the walk is what counts.)
    let to = match &mission {
        Some(Goal::Go(_, place) | Goal::Seek(_, place) | Goal::Boss(_, place)) => Some(*place),
        _ => None,
    };
    let adds = |at: Place| to.map_or(0.0, |to| sight.off(at) + sight.roads.far(at, to) - sight.off(to));
    let close = |goal: &Goal, at: Place, most: f64| {
        let most = if on(goal) {
            most * 1.5
        } else if bound {
            most / 4.0
        } else {
            most
        };
        sight.off(at) < most && adds(at) < most * ROUND
    };
    let seek = kept_to(sight, &|kind| (sight.fresh)(kind))
        .or_else(|| wilds::sighted(sight.afar, me.at, |kind| (sight.fresh)(kind)))
        .filter(|_| fit && bag.spheres() > 1)
        .map(|pal| (Goal::Seek(pal.kind.clone(), pal.at), pal.at));
    let seek = seek.filter(|(goal, at)| close(goal, *at, SIGHTS.0 / 4.0)).map(|(goal, _)| goal);
    let area = |most: f64| {
        let goal = sight.area.filter(|(name, _)| fit && !(sight.aside)(name)).map(|(name, at)| (Goal::Visit(name.clone(), *at), *at));
        goal.filter(|(goal, at)| close(goal, *at, most)).map(|(goal, _)| goal)
    };
    // (An area it is on its way to is seen first, as long as it is the nearer: a mission that is thought of again half-way there
    // would have it turn round.)
    let set_out = sight.area.filter(|(name, at)| fit && !(sight.aside)(name) && to.is_none_or(|to| me.at.flat(*at) < me.at.flat(to)));
    if let Some(goal) = set_out.map(|(name, at)| Goal::Visit(name.clone(), *at)).filter(|goal| on(goal) && !bound) {
        return goal;
    }
    // (The Pal a mission asks for is right there: another new one a little further off is none to run to from it.)
    if let Some(goal) = mission.clone().filter(|goal| matches!(goal, Goal::Catch(_))) {
        return goal;
    }
    // (The mission it is on does not wait for an area that is a long way off.)
    let mut aside: Vec<Goal> = seek.into_iter().chain(area(if mission.is_some() { SIGHTS.0 / 2.0 } else { SIGHTS.0 })).collect();
    aside.sort_by_key(|goal| !on(goal));
    if let Some(goal) = aside.into_iter().next() {
        return goal;
    }
    if let Some(goal) = mission {
        // (Before a long walk it makes what it has the materials for: spheres, above all.)
        if matches!(goal, Goal::Go(_, place) | Goal::Seek(_, place) | Goal::Boss(_, place) if me.at.flat(place) > AT_HAND) {
            let bench = |chore: &&Goal| matches!(chore, Goal::Work(at) if at.what == BENCH && me.at.flat(at.at) < AT_HAND);
            // (At a bench that is at hand: it does not go back for that.)
            let here = |goal: &Goal| matches!(goal, Goal::Make(.., at) if me.at.flat(at.at) < AT_HAND);
            let made = chores.iter().find(bench).cloned().or_else(|| Some(plan(sight, 0)).filter(here));
            if let Some(made) = made {
                return made;
            }
        }
        // (A building or a bench it has begun for it is finished first, or it would begin another.)
        let own = |chore: &&Goal| match (chore, &goal) {
            (Goal::Work(at), Goal::Build(what)) => !at.done && at.what == *what,
            (Goal::Work(at), Goal::Make(.., bench)) => at.id == bench.id,
            _ => false,
        };
        // (Nor does it turn back to the chest once it is under way, unless it can carry no more.)
        let light = |rid: &Goal| !(under_way && me.load < LADEN + 0.1 && matches!(rid, Goal::Store(chest, _) if me.at.flat(chest.at) > super::AT_CAMP / 2.0));
        let leaving = matches!(goal, Goal::Go(_, place) | Goal::Seek(_, place) | Goal::Boss(_, place) if me.at.flat(place) > super::AT_CAMP);
        let rid = lighten(sight, true).filter(|_| leaving).or_else(|| unload(sight));
        return rid.filter(light).or_else(|| chores.iter().find(own).cloned()).unwrap_or(goal);
    }
    // (What is begun on the way is finished there and then, or the next step would begin the same again.)
    let begun = |chore: &&Goal| matches!(chore, Goal::Work(at) if sight.me.at.flat(at.at) < AT_HAND);
    if let Some(chore) = chores.iter().find(begun).or(chores.first().filter(|_| worth_it(sight, chores.len()))) {
        return chore.clone();
    }
    if let Some(goal) = unload(sight) {
        return goal;
    }
    if let Some(goal) = mend(sight) {
        return goal;
    }
    if let Some(pal) = sight.pals.first().filter(|_| bag.spheres() > 0) {
        return Goal::Catch(pal.clone());
    }
    if let Some(goal) = area(SIGHTS.1) {
        return goal;
    }
    // (Each new kind counts for the achievements: as long as there are spheres they are looked for.)
    if bag.spheres() >= READY && me.health > WELL && me.load < LADEN + 0.1 {
        if let Some(goal) = look_for(sight, |kind| (sight.fresh)(kind)) {
            return goal;
        }
    }
    plan(sight, chores.len())
}

/// Having what is worn repaired: at a repair bench near by, or, when something is broken, at one put up on the spot. What
/// the last repair was short of is got first.
fn mend(sight: &Sight) -> Option<Goal> {
    let near = sight.buildings.iter().any(|b| b.what == MENDS && b.done && sight.me.at.flat(b.at) < NEARBY);
    if !sight.bag.worn(if near { WORN.0 } else { WORN.1 }) || (sight.aside)("Repair") || (sight.aside)(MENDS) || !sight.lore.known.contains(MENDS) {
        return None;
    }
    if let Some((item, n)) = sight.lacks.iter().find(|(item, n)| sight.bag.stock(item) < *n) {
        let missing = n - sight.bag.stock(item);
        if let Some((made, place)) = MADE.iter().find(|(made, _)| made.eq_ignore_ascii_case(item)) {
            return make(sight, made, missing, place, &mut HashMap::new());
        }
        return RAW.iter().find(|(raw, _)| raw.eq_ignore_ascii_case(item)).map(|(_, from)| Goal::Gather(vec![from]));
    }
    let bench = sight.buildings.iter().find(|b| b.what == MENDS && b.done && sight.off(b.at) < ERRAND);
    match bench {
        Some(bench) => Some(Goal::Repair(bench.clone())),
        None => with_materials(sight, MENDS, 1, Goal::Build(MENDS), &mut HashMap::new()),
    }
}

/// Whether the character is a match for the boss of a tower: some levels above it, and with a full party that is well.
fn ready(sight: &Sight, level: i64) -> bool {
    sight.me.level >= level + MATCH && sight.camp.room <= missions::asked(sight.missions) && sight.camp.fainted == 0 && sight.me.health > WELL
}

/// Whether the character and its Pals are well enough, and as well armed as they can be, to go after a boss out in the land. (Those who fainted at work at the camp are
/// of no matter for that.)
fn fit_for(sight: &Sight) -> bool {
    sight.me.health > WELL && sight.camp.going.len() >= BACKED && !gear::poorly_armed(sight)
}

/// What a mission takes next; none when that is being done anyway, or cannot be done now.
fn on_mission(sight: &Sight, mission: &Mission, food: Option<&str>) -> Option<Goal> {
    let by = &mut HashMap::new();
    let goal = match &mission.task {
        Task::Statue if !(sight.aside)("Statue") => Goal::Gather(vec!["Statue"]),
        Task::Build(what, _) if !(sight.aside)(what) => with_materials(sight, what, 1, Goal::Build(what), by)?,
        Task::Craft(what, n) if !(sight.aside)(what) => make(sight, what, *n, place_for(what), by)?,
        Task::Have(items) => {
            let (what, n) = items.iter().find(|(what, n)| sight.bag.count(what) < *n && !(sight.aside)(what))?;
            if what.starts_with(GIVEN) {
                // (What somebody gave it is made nowhere: when it is not in the pack it lies where the character died.)
                let fetches = |_: &Place| sight.me.health > WELL && !(sight.aside)("Fetch");
                return sight.grave.filter(fetches).map(Goal::Fetch);
            }
            match RAW.iter().find(|(raw, _)| raw == what) {
                Some((_, from)) => Goal::Gather(vec![from]),
                None => make(sight, what, n - sight.bag.count(what), place_for(what), by)?,
            }
        }
        // (Something that is not gathered but made is picked up as it comes off the bench.)
        Task::Pick(what, n) => match RAW.iter().find(|(raw, _)| raw.eq_ignore_ascii_case(what)) {
            Some((_, from)) => Goal::Gather(vec![from]),
            None => make(sight, what, *n, place_for(what), by)?,
        },
        Task::Catch(Some(kind)) if sight.bag.spheres() > 0 => hunt(sight, &[kind])?,
        Task::Catch(None) if sight.bag.spheres() > 0 => Goal::Catch(sight.pals.first()?.clone()),
        Task::Man if !(sight.aside)("Station") && sight.camp.posts > 0 && (sight.camp.spare > 0 || sight.camp.going.len() > 1) => {
            Goal::Station(sight.buildings.iter().find(|b| b.what == PALBOX && b.done)?.clone(), None)
        }
        Task::Eat => Goal::Eat(food?.to_string()),
        Task::Guide => Goal::Guide,
        Task::Glide if sight.me.glides && !(sight.aside)("Glide") => Goal::Glide,
        Task::Glide if !sight.me.glides => make(sight, "Glider_Old", 1, BENCH, by)?,
        Task::Go(place) | Task::Meet(place) => Goal::Go(mission.id, *place),
        // (Who wants to see a Pal is shown it before it is given away to somebody else.)
        Task::Give(kinds, _) if sight.missions.iter().any(|m| !(sight.aside)(m.id) && matches!(&m.task, Task::Show(shown, _) if shown.iter().any(|kind| kinds.contains(kind)))) => return None,
        // (What somebody is to be given, or shown, has to go with the character.)
        Task::Give(kinds, place) | Task::Show(kinds, place) | Task::Bring(kinds, place) => match kinds.iter().any(|kind| sight.camp.goes(kind)) {
            true => Goal::Go(mission.id, *place),
            false => match companion(sight).filter(|kind| kinds.contains(kind)) {
                Some(kind) => Goal::Station(sight.buildings.iter().find(|b| b.what == PALBOX && b.done && !(sight.aside)("Station"))?.clone(), Some(kind)),
                // (One that it has not got it catches first, where they live.)
                None if sight.bag.spheres() > 0 && !matches!(mission.task, Task::Bring(..)) => hunt(sight, kinds)?,
                None => return None,
            },
        },
        // (Who is beaten in there dies, and it is not let out again before: until it is a match for the boss it does the rest.)
        Task::Bosses => chiefs::next(sight.chiefs, sight.me.level, |at| sight.off(at), |name| (sight.aside)(name)).filter(|_| fit_for(sight)).map(|one| Goal::Boss(one.name.clone(), one.at))?,
        Task::Tower(place, level) if ready(sight, *level) => Goal::Go(mission.id, *place),
        _ => return None,
    };
    // (Only where there is a camp, and the character can get there with what it takes.)
    (!matches!(goal, Goal::Build(what) if ![BENCH, PALBOX, GEAR.1].contains(&what)) || sight.home.is_some()).then_some(goal)
}

/// Of the places that missions lead to the nearest, by the roads there are, when the first of them leads somewhere. (The one it is on
/// its way to counts as nearer than it is, or it would turn round half-way between two.)
fn nearest(sight: &Sight, first: Goal) -> Goal {
    let now = sight.now.map(Goal::to_string);
    let under_way = |goal: &Goal| if now.as_ref().is_some_and(|now| *now == goal.to_string()) { UNDER_WAY } else { 1.0 };
    let cost = |goal: &Goal| match goal {
        Goal::Go(_, place) | Goal::Boss(_, place) => Some(sight.off(*place) * under_way(goal)),
        _ => None,
    };
    if cost(&first).is_none() {
        return first;
    }
    let all = sight.missions.iter().filter(|m| !(sight.aside)(m.id)).filter_map(|m| on_mission(sight, m, None));
    let best = all.filter_map(|goal| Some((cost(&goal)?, goal))).min_by(|a, b| a.0.total_cmp(&b.0));
    best.map_or(first, |(_, goal)| goal)
}

/// Going after one of these kinds: one that is near, or else where they live.
fn hunt(sight: &Sight, kinds: &[&str]) -> Option<Goal> {
    if let Some(pal) = sight.wild.iter().find(|pal| kinds.contains(&pal.kind.as_str())) {
        return Some(Goal::Catch(pal.clone()));
    }
    look_for(sight, |kind| kinds.contains(&kind))
}

/// The live Pal it is on its way to already, when it is still there: with two of them in sight now the one and now the other
/// is the nearer, and it would run to and fro between them.
fn kept_to<'a>(sight: &Sight<'a>, wanted: &dyn Fn(&str) -> bool) -> Option<&'a Other> {
    let Some(Goal::Seek(kind, place)) = sight.now else { return None };
    let same = |pal: &&Other| pal.kind == *kind && wanted(kind) && pal.at.far(*place) < GROUNDS / 2.0;
    sight.afar.iter().filter(same).min_by(|a, b| a.at.far(*place).total_cmp(&b.at.far(*place)))
}

/// Going where kinds live that are wanted.
fn look_for(sight: &Sight, wanted: impl Fn(&str) -> bool) -> Option<Goal> {
    if sight.me.health < WELL {
        return None;
    }
    // (The one it is after already comes first, and then the place it is on its way to: another may be a step nearer at any
    // moment, and it would run to and fro between them.)
    let held = match sight.now {
        Some(Goal::Seek(kind, place)) if wanted(kind) && !(sight.aside)(&wilds::name(*place)) => Some((kind, *place)),
        _ => None,
    };
    if let Some(pal) = kept_to(sight, &wanted).or_else(|| wilds::sighted(sight.afar, sight.me.at, &wanted)) {
        return Some(Goal::Seek(pal.kind.clone(), pal.at));
    }
    if let Some((kind, place)) = held.filter(|(_, place)| wilds::lives(sight.haunts, sight.me.at, *place)) {
        return Some(Goal::Seek(kind.clone(), place));
    }
    let most = (sight.me.level + ABOVE) as f64;
    wilds::seek(sight.haunts, (sight.me.at, sight.me.view[0]), most, wanted, |name| (sight.aside)(name)).map(|(kind, at)| Goal::Seek(kind, at))
}

/// Where an item is made: what Pals wear has a bench of its own, and so has much else.
fn place_for(item: &str) -> &'static str {
    if item.starts_with(GEAR.0) {
        return GEAR.1;
    }
    ELSEWHERE.iter().find(|(_, all)| all.contains(&item)).map_or(BENCH, |(place, _)| place)
}

/// How far from the camp the character is, when there is one and it is out of the way.
fn away(sight: &Sight) -> Option<f64> {
    sight.home.filter(|home| sight.me.at.flat(*home) > NEARBY).map(|home| sight.off(home))
}

/// Whether so many errands are worth the walk to the camp.
fn worth_it(sight: &Sight, errands: usize) -> bool {
    errands > 0 && away(sight).is_none_or(|far| far < ERRAND * errands as f64)
}

/// The kind of Pal that should go with the character, does not, and waits in the Palbox: one that somebody is to be given, or one
/// to ride.
fn companion(sight: &Sight) -> Option<&'static str> {
    sight.missions.iter().filter(|m| !(sight.aside)(m.id)).find_map(|m| match &m.task {
        Task::Give(kinds, _) | Task::Show(kinds, _) | Task::Bring(kinds, _) if !kinds.iter().any(|kind| sight.camp.goes(kind)) => kinds.iter().copied().find(|kind| sight.camp.has_waiting(kind)),
        _ => None,
    })
}

/// What there is to do with the buildings there are, those at hand first: finishing them, taking what they made, and
/// what is done at the Palbox.
fn chores(sight: &Sight) -> Vec<Goal> {
    let left = |b: &&Building| !(sight.aside)(&b.id);
    let mut all: Vec<Goal> = sight.buildings.iter().filter(left).filter(|b| (!b.done || b.making != Making::Nothing) && !by_itself(sight.me, b)).map(|b| Goal::Work(b.clone())).collect();
    if let Some(palbox) = sight.buildings.iter().filter(left).find(|b| b.what == PALBOX && b.done) {
        let Camp { room, posts, spare, fainted, .. } = sight.camp;
        let along = companion(sight);
        let most = palbox::PARTY - missions::asked(sight.missions);
        let helps = palbox::helper(sight.camp, most as usize, sight.camp.going.iter().filter(|kind| sight.missions.iter().any(|m| m.task.asks().contains(&kind.as_str()))).count());
        let room = (room - missions::asked(sight.missions)).max(0);
        if !(sight.aside)("Station") && (*fainted > 0 || along.is_some() || helps.is_some() || *spare > 0 && room + posts > 0) {
            // (Each that fainted is worth a walk.)
            all.extend(std::iter::repeat_n(Goal::Station(palbox.clone(), along), (*fainted).max(1) as usize));
        }
        if (sight.camp.ready || raised(sight)) && !(sight.aside)("Upgrade") {
            all.push(Goal::Upgrade(palbox.clone()));
        }
    }
    all
}

/// The next thing in the plan that can be done where the character is; else, when that is worth the walk, at the camp;
/// else gathering what anything in the plan is short of, so that one round brings home what several things take.
fn plan(sight: &Sight, chores: usize) -> Goal {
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

/// What is still to be done for something the plan wants; none when it is there, or cannot be had now. What it takes
/// is set `by`, so that what comes later in the plan does not use it up.
fn towards(sight: &Sight, want: Want, by: &mut HashMap<String, i64>) -> Option<Goal> {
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
fn lacking(sight: &Sight, what: &str) -> usize {
    let there = sight.home.map_or(0, |home| sight.buildings.iter().filter(|b| b.what == what && home.flat(b.at) < GROUNDS).count());
    (sight.camp.workers as usize).saturating_sub(there)
}

/// What its Pals need, before all that it sets out to do itself, when that is worth the walk: who fainted comes round, and
/// each who works at the camp has a bed (on the bare ground they are soon at the end of their strength).
fn caring(sight: &Sight) -> Option<Goal> {
    sight.home?;
    let bed = if sight.lore.known.contains("Infra_PalBed_Grade_01") && !(sight.aside)(BED) { lacking(sight, BED) } else { 0 };
    let pals = chores(sight).into_iter().filter(|chore| matches!(chore, Goal::Station(..)));
    let pals: Vec<Goal> = pals.collect();
    if !worth_it(sight, bed + pals.len()) {
        return None;
    }
    pals.into_iter().next().or_else(|| (bed > 0).then(|| towards(sight, Want::Each(BED), &mut HashMap::new()))?)
}

/// Making `n` of an item at a bench (or another building: `place`), or first getting what it takes. With no bench at hand
/// one is put up on the spot: it takes less than the walk. Nothing else is: what is made there waits for its building.
fn make(sight: &Sight, what: &'static str, n: i64, place: &'static str, by: &mut HashMap<String, i64>) -> Option<Goal> {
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
fn with_materials(sight: &Sight, what: &str, n: i64, then: Goal, by: &mut HashMap<String, i64>) -> Option<Goal> {
    let (mut short, mut make_first) = (Vec::new(), None);
    for (item, each) in &sight.lore.costs.get(what)?.needs {
        let set = by.entry(item.to_lowercase()).or_insert(0);
        *set += each * n;
        let missing = *set - sight.bag.stock(item);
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
        Some((made, missing, place)) => make(sight, made, missing, place, by),
        None => Some(if short.is_empty() { then } else { Goal::Gather(short) }),
    }
}

#[cfg(test)]
mod tests;
