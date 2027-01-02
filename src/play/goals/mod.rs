//! What matters most, given how the character is, what it carries and knows, and what is about it: a plan of things to
//! make and build in order, with eating, learning and catching Pals in between.

pub mod bake;
pub mod course;
mod craft;
mod gear;
mod goal;
pub mod missions;
pub mod pack;
mod prizes;
pub mod raise;

use std::collections::HashMap;

use super::camp::eggs::{Nest, NEST};
use super::camp::lab::LAB;
use super::camp::trips::{Trip, STATION};
use super::camp::{palbox, Building, Camp, Making, ANYWHERE, BED, MENDS};
use super::fight::realm::Realm;
use super::gather::LOCKED;
use super::lore::Lore;
use super::roads::Roads;
use super::senses::{Bag, Me, Other, Slot};
use super::wilds::chiefs::{self, Chief};
use super::wilds::prizes::Prize;
use super::wilds::{self, Haunt};
use crate::bridge::model::Place;
use craft::{lacking, make, place_for, plan, towards, with_materials, Want, FURNACE, INGOT, MADE, PARTS, PLAN, PLANKS, RAW, SHED};
pub use craft::{materials, things, GEAR};
pub use goal::Goal;
use missions::{Mission, Task};
pub use pack::REMEDY;
use pack::{lighten, stow, stray, unload, BURDEN};
use raise::{at_base, by_itself, ingots, raised, raising, BASE, ORE};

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
/// What something to eat that grows about it is called among what is left aside, when there is none.
pub const FOOD: &str = "Food";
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
/// How the names of the missions begin that tell the story, as how many times as far off as it is the place counts where one of them leads,
/// and where a boss out in the land is.
const STORY: (&str, f64, f64) = ("Main_", 0.5, 1.5);
/// How far from its Palbox the character is at the most for what is put up anywhere to go up at the camp.
const ON_THE_SPOT: f64 = 6000.0;
/// How far about its Palbox the Pals of the camp get about.
pub const GROUNDS: f64 = 4000.0;
/// See [`NEARBY`].
const AT_HAND: f64 = 7000.0;
/// How far from the camp its own missions come before others: a hunt for something that is missing there leads away from it.
const HUNTED: f64 = 90_000.0;
/// How many Pals wait in the Palbox at the least for some of them to be sent out: few bring hardly anything back.
const SENDS: i64 = 15;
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
    /// the nearest effigies and notes it never took
    pub prizes: &'a [Prize],
    /// the sealed realm it is in
    pub realm: Option<&'a Realm>,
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
    /// The boss out in the land that it is on its way to already.
    fn bound_for(&self) -> Option<&str> {
        match self.now {
            Some(Goal::Boss(name, _)) => Some(name),
            _ => None,
        }
    }

    /// How far off a place is, as centimetres of way: on foot, or by the statues it can travel between where that is shorter.
    fn off(&self, place: Place) -> f64 {
        self.roads.far(self.me.at, place)
    }

    /// How many of an item there are for this. What is made and built at the camp takes what lies in its chests, and that is known out in
    /// the land as well: forgotten there, it would be hunted for again. What is put up or made out there takes what the character carries.
    fn has(&self, item: &str, then: &Goal) -> i64 {
        let out = |at: Place, reach: f64| self.home.is_none_or(|home| home.flat(at) > reach);
        let carried = match then {
            Goal::Build(what) if ANYWHERE.contains(what) => out(self.me.at, ON_THE_SPOT),
            Goal::Make(.., bench) => out(bench.at, BASE),
            _ => false,
        };
        if carried {
            self.bag.count(item)
        } else {
            self.bag.stock(item)
        }
    }
}

/// What to eat next with so much of the stomach empty, of a hundred: what fills the most of it without going to waste. (Cakes take too
/// much to be eaten: they are for who asks for them.)
fn meal<'a>(bag: &'a Bag, lore: &Lore, empty: f64) -> Option<&'a Slot> {
    let food = bag.slots.iter().filter(|slot| slot.item != bake::CAKE).filter_map(|slot| lore.fills.get(&slot.item).filter(|fills| **fills > 0 && slot.count > 0).map(|fills| (slot, *fills)));
    food.min_by_key(|(_, fills)| if *fills as f64 <= empty { (0, -fills) } else { (1, *fills) }).map(|(slot, _)| slot)
}

/// How much food is in the pack, by what it fills of a stomach of a hundred.
fn larder(bag: &Bag, lore: &Lore) -> i64 {
    bag.slots.iter().map(|slot| lore.fills.get(&slot.item).copied().unwrap_or(0) * slot.count).sum()
}

/// Getting something to eat with nothing left in the pack: out of the base's chests when it is there, what grows about it, and where
/// nothing does it goes home to those chests. With nothing there either it goes on with what it was at, and comes by some on the way.
fn hungry(sight: &Sight) -> Option<Goal> {
    let wild = (!(sight.aside)(FOOD)).then(|| Goal::Gather(vec!["Berries", "Mushroom"]));
    let home = sight.home.filter(|home| pack::stocked(sight) && sight.me.at.flat(*home) > super::AT_CAMP).map(Goal::Home);
    pack::provisions(sight).or(wild).or(home)
}

/// What is worth turning aside for on a long walk: what counts for the achievements, what spheres are made of while there
/// is little of it, and berries while there is little to eat.
pub fn besides(bag: &Bag, lore: &Lore) -> Vec<&'static str> {
    let berries = (larder(bag, lore) < LARDER).then_some("Berries");
    let keys = LOCKED.iter().filter(|(.., key)| bag.count(key) > 0).map(|(_, chest, _)| *chest);
    let crystal = ["Pal_crystal_S"].into_iter().filter(|item| bag.count(item) < 10);
    EXTRA.into_iter().chain(keys).chain(crystal).chain(berries).collect()
}

/// What in the pack does some good for ever once it is used: a book, a remedy, or a manual for a Pal to read.
fn used(sight: &Sight) -> Option<Goal> {
    sight.bag.slots.iter().filter(|slot| slot.count > 0 && !(sight.aside)(&slot.item)).find_map(|slot| {
        let (_, by_pal) = USED.iter().find(|(begin, _)| slot.item.starts_with(begin))?;
        let pal = if *by_pal { Some(sight.camp.pupil.clone()?) } else { None };
        Some(Goal::Use(slot.id.clone(), slot.item.clone(), pal))
    })
}

/// What it does in a sealed realm: it catches the boss of it, or beats it, and goes out again.
fn within(sight: &Sight, realm: &Realm) -> Goal {
    match &realm.boss {
        Some(boss) if sight.bag.spheres() > 0 && (sight.fresh)(&boss.kind) && !(sight.aside)(&boss.id) => Goal::Catch(boss.clone()),
        Some(boss) => Goal::Boss(boss.kind.clone(), boss.at),
        None => Goal::Leave(realm.out),
    }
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
    if let Some(goal) = pack::tend(sight) {
        return goal;
    }
    if let Some(goal) = raise::defend(sight).filter(|_| sight.realm.is_none()) {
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
    if let Some(realm) = sight.realm {
        return within(sight, realm);
    }
    if let Some(goal) = hungry(sight).filter(|_| me.food < HUNGRY.1) {
        return goal;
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
    if let Some(goal) = stows.or_else(|| lighten(sight, false)).or_else(|| stray(sight)).or_else(|| pack::remedies(sight)).or_else(|| pack::provisions(sight)) {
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
    // (Once it is on its way there a little further off is close by as well, or it would turn round for the next best thing every few steps.)
    let under_way = |m: &Mission| matches!(sight.now, Some(Goal::Go(id, _)) if *id == m.id);
    let close = |m: &&Mission| matches!(m.task, Task::Go(place) | Task::Meet(place) if me.at.flat(place) < NEARBY * if under_way(m) { 1.5 } else { 1.0 }) && !(sight.aside)(m.id);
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
    let mission = mission.or_else(|| bake::next(sight, true));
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
    // (Where the story goes on is but a walk, and what the base takes for its next level may be hours of digging: that waits.)
    let story = matches!(&mission, Some(Goal::Go(id, _)) if id.starts_with(STORY.0));
    let reach = if under_way || nearer || story { super::AT_CAMP } else { HUNTED };
    // (With hardly anybody left to fight for it, it does turn back; and for one that fainted beside it: that comes round nowhere else.)
    let cares = reach == HUNTED || sight.home.is_some_and(|home| sight.off(home) < reach) || sight.camp.down > 0 || sight.camp.fainted > 0 && sight.camp.going.len() < BACKED;
    // (To begin with something at the lab takes a moment, and the Pals are at it for long: that waits for nothing else there.)
    let begins = || research(sight).filter(|goal| matches!(goal, Goal::Research(..))).or_else(|| expeditions(sight)).or_else(|| hatching(sight)).or_else(|| craft::handy(sight));
    if let Some(goal) = caring(sight).filter(|_| cares).or_else(begins).or_else(|| raising(sight, reach).filter(|goal| !story || !stocks_up(goal))).or_else(|| research(sight)) {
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
    // (Nor do effigies and notes have it leave what it makes or builds.)
    let prize = if mission.is_none() || to.is_some() { prizes::next(sight, to, SIGHTS.0) } else { None };
    let mut aside: Vec<Goal> = seek.into_iter().chain(area(if mission.is_some() { SIGHTS.0 / 2.0 } else { SIGHTS.0 })).chain(prize).collect();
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
        let light = |rid: &Goal| !(under_way && me.load < pack::CRAWLS && matches!(rid, Goal::Store(chest, _) if me.at.flat(chest.at) > super::AT_CAMP / 2.0));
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
    if let Some(goal) = prizes::next(sight, None, SIGHTS.1).or_else(|| area(SIGHTS.1)) {
        return goal;
    }
    // (Each new kind counts for the achievements: as long as there are spheres they are looked for.)
    if bag.spheres() >= READY && me.health > WELL && me.load < LADEN + 0.1 {
        if let Some(goal) = look_for(sight, |kind| (sight.fresh)(kind)) {
            return goal;
        }
    }
    if let Some(goal) = prizes::next(sight, None, f64::MAX) {
        return goal;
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
    // (At the camp's own bench it is repaired with what lies in the chests there.)
    let own = sight.buildings.iter().any(|b| b.what == MENDS && b.done && sight.home.is_some_and(|home| home.flat(b.at) < BASE));
    let has = |item: &str| if own { sight.bag.stock(item) } else { sight.has(item, &Goal::Build(MENDS)) };
    if let Some((item, n)) = sight.lacks.iter().find(|(item, n)| has(item) < *n) {
        let missing = n - has(item);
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

/// The boss out in the land that it goes after next. (Its strongest Pal does the most of the fight: as long as that one is no match for a
/// boss, or has yet to come round, an easier one is gone to.)
fn prey<'a>(sight: &Sight<'a>) -> Option<&'a Chief> {
    chiefs::next(sight.chiefs, sight.me.level.min(sight.camp.best), |at| sight.off(at), |name| (sight.aside)(name), sight.bound_for())
}

/// What a mission takes next; none when that is being done anyway, or cannot be done now.
fn on_mission(sight: &Sight, mission: &Mission, food: Option<&str>) -> Option<Goal> {
    let by = &mut HashMap::new();
    let goal = match &mission.task {
        Task::Statue if !(sight.aside)("Statue") => Goal::Gather(vec!["Statue"]),
        Task::Build(what, _) if !(sight.aside)(what) => with_materials(sight, what, 1, Goal::Build(what), by)?,
        Task::Craft(what, n) if !(sight.aside)(what) => make(sight, what, *n, place_for(what), by)?,
        // (What goes into a cake others see to, for the most part.)
        Task::Have(items) if items.iter().any(|(what, _)| *what == bake::CAKE) => bake::next(sight, false)?,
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
        Task::Bosses => prey(sight).filter(|_| fit_for(sight)).map(|one| Goal::Boss(one.name.clone(), one.at))?,
        Task::Tower(place, level) if ready(sight, *level) => Goal::Go(mission.id, *place),
        _ => return None,
    };
    // (Only where there is a camp, and the character can get there with what it takes.)
    (!matches!(goal, Goal::Build(what) if ![BENCH, PALBOX, GEAR.1].contains(&what)) || sight.home.is_some()).then_some(goal)
}

/// Of the places that missions lead to the nearest, by the roads there are, when the first of them leads somewhere. (The one it is on
/// its way to counts as nearer than it is, or it would turn round half-way between two. So does where the story goes on; and a boss
/// out in the land as further off, for there is always another, and one of them is always the nearest.)
fn nearest(sight: &Sight, first: Goal) -> Goal {
    let now = sight.now.map(Goal::to_string);
    let under_way = |goal: &Goal| if now.as_ref().is_some_and(|now| *now == goal.to_string()) { UNDER_WAY } else { 1.0 };
    let cost = |goal: &Goal| match goal {
        Goal::Go(id, place) => Some(sight.off(*place) * under_way(goal) * if id.starts_with(STORY.0) { STORY.1 } else { 1.0 }),
        Goal::Boss(_, place) => Some(sight.off(*place) * under_way(goal) * STORY.2),
        _ => None,
    };
    // (A hunt has no end that is known: where the story goes on comes before that.)
    let hunts = matches!(first, Goal::Seek(..) | Goal::Catch(_));
    if cost(&first).is_none() && !hunts {
        return first;
    }
    let all = sight.missions.iter().filter(|m| !(sight.aside)(m.id)).filter_map(|m| on_mission(sight, m, None));
    let best = all.filter_map(|goal| Some((cost(&goal)?, goal))).min_by(|a, b| a.0.total_cmp(&b.0));
    let on = |goal: &Goal| !hunts || matches!(goal, Goal::Go(id, _) if id.starts_with(STORY.0));
    best.map(|(_, goal)| goal).filter(on).unwrap_or(first)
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
    // (Nor for one that it has looked for in vain: what it needs that one for waits.)
    let wanted = |kind: &str| wanted(kind) && !(sight.aside)(&super::pals::hunt(kind));
    // (The one it is after already comes first, and then the place it is on its way to: another may be a step nearer at any
    // moment, and it would run to and fro between them.)
    let held = match sight.now {
        Some(Goal::Seek(kind, place)) if wanted(kind) && !(sight.aside)(&wilds::name(*place)) => Some((kind, *place)),
        _ => None,
    };
    if let Some(pal) = kept_to(sight, &wanted).or_else(|| wilds::sighted(sight.afar, sight.me.at, wanted)) {
        return Some(Goal::Seek(pal.kind.clone(), pal.at));
    }
    if let Some((kind, place)) = held.filter(|(_, place)| wilds::lives(sight.haunts, sight.me.at, *place)) {
        return Some(Goal::Seek(kind.clone(), place));
    }
    let most = (sight.me.level + ABOVE) as f64;
    wilds::seek(sight.haunts, (sight.me.at, sight.me.view[0]), most, wanted, |name| (sight.aside)(name)).map(|(kind, at)| Goal::Seek(kind, at))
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
        if !(sight.aside)("Station") && (*fainted > 0 || sight.camp.better || along.is_some() || helps.is_some() || *spare > 0 && room + posts > 0) {
            // (Each that fainted is worth a walk.)
            all.extend(std::iter::repeat_n(Goal::Station(palbox.clone(), along), (*fainted).max(1) as usize));
        }
        if (sight.camp.ready || raised(sight)) && !(sight.aside)("Upgrade") {
            all.push(Goal::Upgrade(palbox.clone()));
        }
    }
    all
}

/// What there is to do for the lab, when it is at the base: beginning with the next that can be researched, as soon as nothing is; or making
/// and gathering what that takes, when it is to be had there. (Once it is begun the Pals of the base see to it.)
fn research(sight: &Sight) -> Option<Goal> {
    let here = sight.home.is_some_and(|home| sight.me.at.flat(home) < super::AT_CAMP);
    let lab = at_base(sight, LAB).find(|b| b.done && !(sight.aside)(&b.id)).filter(|_| here && sight.camp.lab.idle)?;
    let all = sight.camp.lab.open.iter().filter(|what| !(sight.aside)(what));
    let goals: Vec<Goal> = all.filter_map(|what| with_materials(sight, what, 1, Goal::Research(lab.clone(), what), &mut HashMap::new())).collect();
    let begins = goals.iter().find(|goal| matches!(goal, Goal::Research(..)));
    let gets = |goal: &&Goal| match goal {
        Goal::Make(what, ..) => !(sight.aside)(what),
        Goal::Gather(all) => all.iter().all(|what| !(sight.aside)(what)),
        _ => false,
    };
    begins.or_else(|| goals.iter().find(gets)).cloned()
}

/// Sending out those who wait in the Palbox as soon as nobody is out, or taking what they brought, while it is at the base.
fn expeditions(sight: &Sight) -> Option<Goal> {
    let here = sight.home.is_some_and(|home| sight.me.at.flat(home) < super::AT_CAMP);
    let due = match sight.camp.trip {
        Trip::Ready => sight.camp.spare >= SENDS,
        Trip::Back => true,
        Trip::None | Trip::Away => false,
    };
    at_base(sight, STATION).find(|b| b.done && !(sight.aside)(&b.id)).filter(|_| here && due).cloned().map(Goal::Expedite)
}

/// Putting an egg that it has found into the incubator as soon as there is none in it, or taking out who has hatched, while it is at the
/// base.
fn hatching(sight: &Sight) -> Option<Goal> {
    let here = sight.home.is_some_and(|home| sight.me.at.flat(home) < super::AT_CAMP);
    let egg = || sight.bag.slots.iter().any(|slot| slot.count > 0 && slot.item.starts_with(pack::EGG));
    let due = match sight.camp.nest {
        Nest::Empty => egg(),
        Nest::Hatched => true,
        Nest::None | Nest::Warm => false,
    };
    at_base(sight, NEST).find(|b| b.done && !(sight.aside)(&b.id)).filter(|_| here && due && !(sight.aside)(NEST)).cloned().map(Goal::Hatch)
}

/// Whether a goal is to get hold of something that is made something of, and not yet to make it.
fn stocks_up(goal: &Goal) -> bool {
    matches!(goal, Goal::Gather(_) | Goal::Seek(..) | Goal::Catch(_))
}

/// What its Pals need, before all that it sets out to do itself, when that is worth the walk: who fainted comes round (for one of those who
/// go along it goes a long way), and each who works at the camp has a bed (on the bare ground they are soon at the end of their strength).
fn caring(sight: &Sight) -> Option<Goal> {
    sight.home?;
    let bed = if sight.lore.known.contains("Infra_PalBed_Grade_01") && !(sight.aside)(BED) { lacking(sight, BED) } else { 0 };
    let pals = chores(sight).into_iter().filter(|chore| matches!(chore, Goal::Station(..)));
    let pals: Vec<Goal> = pals.collect();
    let down = !pals.is_empty() && sight.camp.down > 0 && away(sight).is_none_or(|far| far < HUNTED);
    if !down && !worth_it(sight, bed + pals.len()) {
        return None;
    }
    pals.into_iter().next().or_else(|| (bed > 0).then(|| towards(sight, Want::Each(BED), &mut HashMap::new()))?)
}

#[cfg(test)]
mod tests;
