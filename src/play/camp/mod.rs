//! The camp: what is built about the character, putting up more, and making things at a bench. All of it through the
//! menus and keys a player uses: the build menu, the bench's list of recipes, and the key held down while working.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

pub mod eggs;
mod guests;
pub mod lab;
pub mod level;
pub mod palbox;
pub mod trips;

use super::goals::{raise::BASE, GEAR, GROUNDS};
use super::senses::Me;
use super::talk::TALKS;
use super::walk::{self, Progress, Way};
use super::weigh::done;
use super::{soon, until, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Widget};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.camp");

/// The heart of the camp.
const PALBOX: &str = "PalBoxV2";
/// Where things are made.
const BENCH: &str = "Workbench";
/// How far about a place the ground must be level for the camp, and how level.
const LEVEL: (f64, f64) = (420.0, 70.0);
/// How long a building waits for which there was no room.
const ELSEWHERE: Duration = Duration::from_secs(45);
/// Where a Pal sleeps.
pub const BED: &str = "MedicalPalBed_02";
/// Where what is worn is repaired.
pub const MENDS: &str = "RepairBench";
/// What is put up wherever it is needed.
pub const ANYWHERE: [&str; 3] = [BENCH, MENDS, GEAR.1];
/// The build menu's list.
pub(super) const MENU: &str = "WBP_IngameMenu_Construction_Menu_C";
/// A bench's list of recipes.
const RECIPES: &str = "WBP_IngameMenu_WorkSpace_C";
/// The Palbox's list of Pals.
const BOX: &str = "WBP_BoxPalList_C";
/// How much work is done on what a bench is making, in its model.
const WORK: &str = "ConcreteModel.WorkeeModuleCache.TargetWork.CurrentWorkAmount";
/// What stands over the camp's missions on screen.
const MISSIONS: &str = "Current Base Missions";
/// What is on the button that raises the camp's level.
const RAISE: [&str; 3] = ["Base Upgrade", "Upgrade", "Level Up"];
/// How long the Palbox's window for the camp's level takes to open at the most.
const OPENS: Duration = Duration::from_millis(1300);
/// How often it is looked whether a menu was left open.
const CLEAR: Duration = Duration::from_millis(1500);
/// How far ahead of the character a building comes up.
const AHEAD: f64 = 330.0;
/// How far within the edge of the base a building goes up at the least.
const EDGE: f64 = 150.0;
/// For how long a building is left alone that there is no room for at the camp, and that its next level does not take.
const NO_ROOM: Duration = Duration::from_secs(3600);
/// How near a building the character is at the least to use it.
const AT_IT: f64 = 330.0;

/// How far above the foot of a building the character stands when it has got on top of it (its own middle is 90 up).
const ATOP: f64 = 190.0;
/// How far from other buildings the character stands to put one up (it comes up some 3 m ahead).
const ROOM: f64 = 750.0;
/// The shares of that which will do in turn, where the camp has filled up: whether it fits there the game tells. Beds are small.
const TIGHT: [&[f64]; 2] = [&[1.0, 0.75, 0.55], &[0.6, 0.5]];
/// From how near the ground about a place for a building is known, and how many such places it chooses from.
const KNOWN: f64 = 5000.0;
/// See [`KNOWN`].
const CHOICE: usize = 24;
/// What the game answers while there is nothing in hand to be placed.
const UNREADY: &str = "FailedNotReady";
/// How far above and below the Palbox the ground of a camp may be: it may lie on a slope.
const DEEP: f64 = 1000.0;
/// How uneven the ground may be where a building goes up.
const SLOPES: f64 = 150.0;

/// What a bench is at.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Making {
    /// nothing (or it is no bench)
    #[default]
    Nothing,
    /// something is waiting to be worked on
    Something,
    /// something is made and waits to be taken
    Made,
}

/// Something built, or being built.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Building {
    /// the building
    pub id: String,
    /// what it is (`Workbench`)
    pub what: String,
    /// where it stands
    pub at: Place,
    /// whether it is finished
    pub done: bool,
    /// what it is at, for a bench
    pub making: Making,
    /// how far the work on it has come, in the game's measure: on the building, or on what is being made
    pub worked: f64,
    /// how many of what it makes are ready to be taken, and how many are still to be made
    pub pieces: (i64, i64),
}

/// The buildings within `reach` of a place, the nearest first.
pub fn buildings(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Building>, BridgeError> {
    let model = |name: &str| format!("MapObjectModel.{name}");
    let paths = [
        "RootComponent.RelativeLocation".to_string(),
        model("BuildObjectId"),
        model("BuildProcess.State"),
        model("ConcreteModel"),
        model("BuildProcess.BuildWork.CurrentWorkAmount"),
        model(WORK),
        model("ConcreteModel.RemainProductNum"),
    ];
    let paths: Vec<&str> = paths.iter().map(String::as_str).collect();
    let found = bridge.find("PalBuildObject", &paths, Some([at.x, at.y, at.z, reach]))?;
    let benches: Vec<Option<String>> = found.iter().map(|t| reference(t.value(3)).filter(|_| t.value(3)["class"].s().contains("ConvertItem"))).collect();
    let ask = |id: &String| [Ask::call(id, "GetRemainCreateNum", Value::Null), Ask::call(id, "GetProductSlot", Value::Null)];
    let told = bridge.ask(&benches.iter().flatten().flat_map(ask).collect::<Vec<_>>())?;
    let slots = bridge.ask(&told.iter().skip(1).step_by(2).map(|v| Ask::get(&reference(&v["return"]).unwrap_or_default(), &["StackCount"])).collect::<Vec<_>>())?;
    let mut making = told.chunks(2).zip(slots).map(|(bench, slot)| match (bench[0]["return"].int(), slot[0].int()) {
        (left, ready @ 1..) => (Making::Made, (ready, left)),
        (left @ 1.., _) => (Making::Something, (0, left)),
        _ => (Making::Nothing, (0, 0)),
    });
    let mut all: Vec<Building> = found
        .iter()
        .zip(&benches)
        .filter_map(|(t, bench)| {
            let (making, pieces) = bench.as_ref().and_then(|_| making.next()).unwrap_or_default();
            let done = t.value(2).s() == "Completed";
            // (Every item made counts for more than all the work on the one in hand.)
            let worked = if done { t.value(5).float() - 1.0e6 * t.value(6).float() } else { t.value(4).float() };
            Some(Building { id: t.id.clone(), what: t.value(1).s().to_string(), at: Place::read(t.value(0))?, done, making, worked, pieces })
        })
        .collect();
    all.sort_by(|a, b| at.far(a.at).total_cmp(&at.far(b.at)));
    Ok(all)
}

/// How the camp stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Camp {
    /// how many more Pals could go with the character
    pub room: i64,
    /// how many Pals work at the camp
    pub workers: i64,
    /// how many more could
    pub posts: i64,
    /// how many that go with the character or work have fainted
    pub fainted: i64,
    /// how many of those who go with the character have
    pub down: i64,
    /// how it stands at the expedition station
    pub trip: trips::Trip,
    /// how it stands at the incubator
    pub nest: eggs::Nest,
    /// the numbers of one of these
    pub fallen: Option<String>,
    /// the numbers of the one that is hurt the most of those who go with the character, when that is a good deal
    pub hurt: Option<String>,
    /// whether one waits in the Palbox, healthy, that is a good deal stronger than all who go with the character
    pub better: bool,
    /// how many wait in the Palbox, healthy
    pub spare: i64,
    /// the kinds of those, and of those who go with the character, all healthy
    pub waits: Vec<String>,
    /// see `waits`
    pub going: Vec<String>,
    /// the level of the strongest of those who go with the character, healthy
    pub best: i64,
    /// the kinds of those who work at the camp, healthy
    pub works: Vec<String>,
    /// the passive skills of those who wait, and of those who go with the character
    pub skills: [Vec<String>; 2],
    /// whether all that its next level asks for is done, by what is on screen
    pub ready: bool,
    /// what its next level asks for
    pub aim: Option<level::Aim>,
    /// how it stands at the lab
    pub lab: lab::Lab,
    /// the hungriest Pal that goes with the character (its numbers), when one should eat
    pub hungry: Option<String>,
    /// the Pal that goes with the character and learns from what there is to read (its numbers)
    pub pupil: Option<String>,
}

impl Camp {
    /// Whether one of this kind, or with this passive skill, goes with the character.
    pub fn goes(&self, what: &str) -> bool {
        self.going.iter().chain(&self.skills[1]).any(|one| one == what)
    }

    /// Whether one of this kind, or with this passive skill, waits in the Palbox.
    pub fn has_waiting(&self, what: &str) -> bool {
        self.waits.iter().chain(&self.skills[0]).any(|one| one == what)
    }
}

/// Under what share of its health a Pal is hurt enough to be given something for it.
const HURT: f64 = 0.5;
/// By how many levels one that waits has to be stronger than all who go along for it to be fetched.
const BETTER: i64 = 4;

/// The component that holds the Pals that go with the character.
pub(super) fn party(bridge: &Bridge) -> Result<Option<String>, BridgeError> {
    let holders = bridge.find("PalOtomoHolderComponentBase", &[], None)?;
    // (A stranger's holder is no player's: the player's is on its controller.)
    let ask: Vec<Ask> = holders.iter().map(|h| Ask::call(&h.id, "IsControlledByPlayer", Value::Null)).collect();
    let told = bridge.ask(&ask)?;
    Ok(holders.into_iter().zip(told).find(|(_, v)| v["return"].flag()).map(|(h, _)| h.id))
}

/// Whether every line under the camp's missions on screen tells of so many done of as many (`Build a chest.(1/1)`).
fn missions_done(ui: &[Widget]) -> bool {
    let done = |text: &str| {
        let (left, right) = text.trim_end().strip_suffix(')')?.rsplit_once('(')?.1.split_once('/')?;
        Some(left.trim().parse::<i64>().ok()? >= right.trim().parse::<i64>().ok()?)
    };
    let mut lines = ui.iter().map(|w| w.text.as_str()).filter(|t| !t.is_empty()).skip_while(|t| *t != MISSIONS).skip(1).map_while(done).peekable();
    lines.peek().is_some() && lines.all(|d| d)
}

/// How the camp stands now.
pub fn camp(bridge: &Bridge) -> Result<Camp, BridgeError> {
    // (Side by side: each answer takes until the game's next frame.)
    let (own, working, waiting, ui) = std::thread::scope(|threads| {
        let (working, waiting, ui) = (threads.spawn(|| palbox::working(bridge)), threads.spawn(|| palbox::waiting(bridge)), threads.spawn(|| bridge.ui()));
        let own = party(bridge).and_then(|holder| {
            let Some(holder) = holder else { return Ok((vec![palbox::Own::default(); palbox::PARTY as usize], Vec::new(), (None, None))) };
            let hungry = threads.spawn({
                let holder = holder.clone();
                move || super::care::hungry(bridge, &holder)
            });
            let going = palbox::going(bridge, &holder)?;
            let shares = palbox::shares(bridge, &going)?;
            Ok((going, shares, done(hungry)?))
        });
        (own, done(working), done(waiting), done(ui))
    });
    let ((going, shares, (hungry, pupil)), (working, posts), waiting) = (own?, working?, waiting?);
    let best = going.iter().filter(|pal| !pal.out).map(|pal| pal.level).max().unwrap_or(0);
    let better = waiting.iter().any(|pal| pal.level > best + BETTER);
    let hurt = going.iter().zip(&shares).filter(|(pal, share)| !pal.out && **share < HURT).min_by(|a, b| a.1.total_cmp(b.1));
    let skills = |pals: &[palbox::Own]| pals.iter().filter(|pal| !pal.out).flat_map(|pal| pal.skills.clone()).collect::<Vec<_>>();
    Ok(Camp {
        skills: [skills(&waiting), skills(&going)],
        room: palbox::PARTY - going.len() as i64,
        workers: working.len() as i64,
        works: working.iter().filter(|pal| !pal.out).map(|pal| pal.kind.clone()).collect(),
        posts,
        fainted: going.iter().chain(&working).filter(|pal| pal.out).count() as i64,
        spare: waiting.len() as i64,
        waits: waiting.into_iter().map(|pal| pal.kind).collect(),
        best,
        down: going.iter().filter(|pal| pal.out).count() as i64,
        fallen: going.iter().find(|pal| pal.out).map(|pal| pal.numbers.clone()),
        hurt: hurt.map(|(pal, _)| pal.numbers.clone()),
        better,
        going: going.into_iter().filter(|pal| !pal.out).map(|pal| pal.kind).collect(),
        ready: missions_done(&ui?),
        aim: None,
        lab: lab::Lab::default(),
        trip: trips::Trip::default(),
        nest: eggs::Nest::default(),
        hungry,
        pupil,
    })
}

/// How uneven the ground is over which these heights were measured; none where some of it is not known.
fn uneven(heights: &[Option<f64>]) -> Option<f64> {
    let known: Vec<f64> = heights.iter().copied().collect::<Option<_>>()?;
    let (least, most) = known.iter().fold((f64::MAX, f64::MIN), |(least, most), z| (least.min(*z), most.max(*z)));
    Some(most - least)
}

/// So many places about another, so far from it.
fn around(at: Place, far: f64, n: u32) -> impl Iterator<Item = Place> {
    (0..n).map(move |i| {
        let (sin, cos) = (f64::from(i) * 360.0 / f64::from(n)).to_radians().sin_cos();
        Place { x: at.x + cos * far, y: at.y + sin * far, z: at.z }
    })
}

/// A clearing for the camp: the nearest level place without trees and rocks that a way leads to.
fn clearing(bridge: &Bridge, me: &Me) -> Result<Option<Place>, BridgeError> {
    let spots: Vec<Place> = std::iter::once(me.at).chain([700.0, 1400.0, 2200.0, 3200.0, 4500.0].into_iter().flat_map(|far| around(me.at, far, 14))).collect();
    let heights = walk::ground(bridge, me, &spots.iter().flat_map(|at| std::iter::once(*at).chain(around(*at, LEVEL.0, 8))).collect::<Vec<_>>(), DEEP / 2.0)?;
    let blocks: Vec<Place> = super::gather::about(bridge, me.at, 5200.0, &[])?.into_iter().filter(|f| f.how == super::gather::How::Strike).map(|f| f.at).collect();
    let mut fit: Vec<Place> = Vec::new();
    for (at, heights) in spots.iter().zip(heights.chunks(9)) {
        if uneven(heights).is_some_and(|most| most < LEVEL.1) && blocks.iter().all(|b| b.flat(*at) > LEVEL.0 * 1.3) {
            fit.push(Place { z: heights[0].unwrap_or(at.z), ..*at });
        }
    }
    fit.truncate(12);
    let ways = walk::ways(bridge, me, &fit)?;
    Ok(fit.into_iter().zip(ways).filter(|(at, way)| me.at.far(*at) < 300.0 || way.whole).min_by(|a, b| a.1.length.total_cmp(&b.1.length)).map(|(at, _)| at))
}

/// The places about the camp from which a building goes up clear of the others, by so much `room`, the nearest first: where the
/// character is, if that will do. (It does not where it was tried in vain, nor does what is next to one of these `unfit` places.)
fn roomy(at: Place, camp: Place, all: &[Building], room: f64, unfit: &[Place]) -> Vec<Place> {
    let clear = |p: &Place| all.iter().all(|b| b.at.flat(*p) > room) && unfit.iter().all(|bad| bad.flat(*p) > ROOM / 2.0);
    // (No further out: the camp ends there, and the building comes up some way ahead of who puts it up. And what lies in the chests is
    // there for nobody who stands outside of it.)
    let ring = (3..10).map(|i| ROOM * f64::from(i) * 0.5).filter(|far| far + AHEAD < BASE - EDGE).flat_map(|far| around(camp, far, 24));
    let near = at.flat(camp) < ROOM * 3.0;
    let mut places: Vec<Place> = std::iter::once(at).filter(|_| near).chain(ring).filter(clear).collect();
    places.sort_by(|a, b| at.flat(*a).total_cmp(&at.flat(*b)));
    places
}

/// The first of some places that a way leads to, by the ways there.
fn led_to(places: &[Place], ways: &[Way]) -> Option<Place> {
    places.iter().zip(ways).find(|(_, way)| way.whole).map(|(at, _)| *at)
}

/// The one of these places for a building to go to: the first on level ground that a way leads to from the `camp`; if there is none,
/// the first that a way leads to at all. (Not by the ways from where the character is: it may stand where none begins.)
fn fit(bridge: &Bridge, me: &Me, camp: Place, places: &[Place]) -> Result<Option<Place>, BridgeError> {
    let heights = walk::ground(bridge, me, &places.iter().flat_map(|at| std::iter::once(*at).chain(around(*at, LEVEL.0 * 0.7, 8))).collect::<Vec<_>>(), DEEP)?;
    let mut known: Vec<(bool, Place)> = places.iter().zip(heights.chunks(9)).filter_map(|(at, z)| Some((uneven(z).is_none_or(|most| most > SLOPES), Place { z: z[0]?, ..*at }))).collect();
    known.sort_by_key(|(steep, _)| *steep);
    let grounds: Vec<Place> = known.into_iter().map(|(_, at)| at).take(CHOICE).collect();
    let found = led_to(&grounds, &walk::ways(bridge, &Me { at: camp, ..me.clone() }, &grounds)?);
    log_debug!(LOG, "{} places with room, {} on known ground, {}", places.len(), grounds.len(), found.map_or("no way to any".to_string(), |at| format!("one {:.0} m off", me.at.far(at) / 100.0)));
    Ok(found)
}

impl Player {
    /// Whether the game offers the character to use this building. (Of two next to each other the key goes to one: it has to be this one.)
    fn offers(&self, id: &str) -> Result<bool, BridgeError> {
        let offered = self.bridge.get("first:PalPlayerCharacter", &["InteractComponent.TargetInteractiveObject"])?;
        let whose = reference(&offered[0]).map(|id| self.bridge.call(&id, "GetOwner", Value::Null)).transpose().unwrap_or_default();
        Ok(whose.is_some_and(|v| reference(&v["return"]).as_deref() == Some(id)))
    }

    /// Walks up to a building until the game offers to use it: whether the character is at it.
    pub(super) fn at_it(&mut self, me: &Me, at: &Building) -> Result<bool, BridgeError> {
        self.at_side(me, at, at.at)
    }

    /// The same for one so large that it is used from a place beside it.
    fn at_side(&mut self, me: &Me, at: &Building, side: Place) -> Result<bool, BridgeError> {
        let look = Input::Look([me.at.yaw(at.at), -10.0]);
        // (A large one is offered from many places about it: any of them will do.)
        if me.at.flat(side) <= AT_IT.max(side.flat(at.at)) {
            if self.bridge.shown(RECIPES)?.is_some() {
                self.close()?;
            }
            if self.offers(&at.id)? {
                // (Its hands stay at the work: letting go of the key each time would stop that for a moment.)
                self.walker.stand(&self.bridge)?;
                self.bridge.input(&[look])?;
                return Ok(true);
            }
        }
        // (Near it, and then about it: what is offered depends on its shape and its side. On top of it, down again.)
        if me.at.flat(side) <= AT_IT && me.at.z - side.z > ATOP {
            self.walker.stop(&self.bridge)?;
            self.bridge.input(&[look, Input::Hold("S", 600)])?;
            soon(350, || self.offers(&at.id))?;
            self.tried(&at.id, 45, "it is not offered");
            return Ok(false);
        }
        match self.walker.to(&self.bridge, me, side, if self.tries.contains_key(&at.id) { 90.0 } else { 190.0 })? {
            Progress::Walking => {}
            Progress::Stuck if me.at.flat(side) > AT_IT => self.put_aside(&at.id, "it cannot be got to"),
            Progress::There | Progress::Stuck => {
                let key = if self.tries.get(&at.id).is_some_and(|n| n.is_multiple_of(2)) { "A" } else { "D" };
                self.bridge.input(&[look, Input::Hold(key, 500)])?;
                soon(300, || self.offers(&at.id))?;
                self.tried(&at.id, 45, "it is not offered");
            }
        }
        Ok(false)
    }

    /// Works on a building until it is up, or at a bench until what it makes is made, and takes that.
    pub(super) fn work(&mut self, me: &Me, at: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, at)? {
            return Ok(Step::Acted);
        }
        let now = || Ok::<_, BridgeError>(buildings(&self.bridge, at.at, 50.0)?.into_iter().find(|one| one.id == at.id));
        if at.done && at.making == Making::Made {
            self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
            soon(500, || Ok(now()?.is_none_or(|one| one.making != Making::Made)))?;
        } else {
            // (Held anew before it runs out, so that the work goes on without a gap; and it goes on as soon as the work is done.)
            self.bridge.input(&[Input::Hold("F", 2500)])?;
            soon(900, || Ok(now()?.is_none_or(|one| one.done != at.done || one.making != at.making)))?;
            // (What has just been put up may be of use at once, before it sets out again.)
            if !at.done && now()?.is_some_and(|one| one.done) {
                (self.camp.1, self.weighed) = (None, None);
            }
        }
        // (As long as it comes on it may take its time: some things take minutes.)
        if self.worked.as_ref().is_none_or(|(id, worked)| *id != at.id || *worked != at.worked) {
            self.tries.remove(&at.id);
        }
        self.worked = Some((at.id.clone(), at.worked));
        self.tried(&at.id, 12, "nothing comes of the work");
        Ok(Step::Acted)
    }

    /// Raises the camp's level, in the window its Palbox opens for it.
    pub(super) fn upgrade(&mut self, me: &Me, palbox: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, palbox)? {
            return Ok(Step::Acted);
        }
        let had = level::level(&self.bridge, palbox.at)?;
        self.bridge.input(&[Input::Stop, Input::Tap("V")])?;
        let bridge = self.bridge.clone();
        let (mut shows, mut tapped): (Vec<String>, Instant) = (Vec::new(), Instant::now());
        let pressed = until(Duration::from_secs(4), || {
            // (The key is lost now and then, and then no window comes.)
            if tapped.elapsed() > OPENS {
                bridge.input(&[Input::Tap("V")])?;
                tapped = Instant::now();
            }
            let ui = bridge.ui()?;
            shows = ui.iter().map(|w| w.text.clone()).filter(|text| !text.is_empty()).collect();
            for text in RAISE {
                if super::menus::press(&bridge, &ui, text)? {
                    return Ok(Some(text));
                }
            }
            Ok(None)
        })?;
        if let Some(text) = pressed {
            log_info!(LOG, "raising the camp's level ({text})");
            if soon(1500, || Ok(level::level(&self.bridge, palbox.at)? != had))? {
                self.tries.remove("Upgrade");
            } else {
                let now: Vec<String> = self.bridge.ui()?.iter().map(|w| w.text.clone()).filter(|text| !text.is_empty()).collect();
                log_debug!(LOG, "pressed, the camp is at level {had:?} as before: {:?}", &now[now.len().saturating_sub(40)..]);
            }
        } else {
            let end = shows.len().saturating_sub(40);
            log_debug!(LOG, "nothing to raise the camp's level with: {:?}", &shows[end..]);
        }
        self.close()?;
        self.camp.1 = None;
        if level::level(&self.bridge, palbox.at)? == had {
            self.tried("Upgrade", 3, "the camp's level does not rise");
        }
        Ok(Step::Acted)
    }

    /// Has a bench make `n` of an item.
    pub(super) fn make(&mut self, me: &Me, what: &'static str, n: i64, bench: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, bench)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        // (The key held for the work before brings them up by itself as that ends.)
        let mut recipes = until(Duration::from_millis(100), || bridge.shown(RECIPES))?;
        if recipes.is_none() {
            self.bridge.input(&[Input::Tap("F")])?;
            recipes = until(Duration::from_secs(2), || bridge.shown(RECIPES))?;
        }
        let Some(recipes) = recipes else {
            log_debug!(LOG, "no recipes at the {} ({:?}, {:?}): {}", bench.what, bench.making, bench.pieces, self.hands()?);
            self.tried(what, 2, "the bench's recipes do not come up");
            return Ok(Step::Acted);
        };
        // (What can be chosen is there a moment after the window.)
        let chosen = until(Duration::from_millis(600), || {
            let model = reference(&bridge.get(&recipes, &["Convert Item Model"])?[0]);
            let choice = model.as_ref().map(|model| bridge.get(model, &["ProductSettingModel"])).transpose()?.and_then(|v| reference(&v[0]));
            Ok(model.zip(choice))
        })?;
        let (model, choice) = chosen.unwrap_or_default();
        self.bridge.call(&choice, "SelectRecipe", json!({ "RecipeID": what }))?;
        self.bridge.call(&choice, "SetProductNumByInput", json!({ "InputNum": n }))?;
        let can = self.bridge.call(&model, "CanStartProduction", Value::Null)?["return"].s().to_string();
        if can == "Enable" {
            self.bridge.call(&recipes, "StartProduce", Value::Null)?;
            log_info!(LOG, "making {n} {what}");
            soon(500, || Ok(bridge.shown(RECIPES)?.is_none()))?;
        } else {
            // (What has only just been put into a chest it does not know of yet.)
            self.tried(what, 3, &format!("the bench says {can}"));
        }
        self.close()?;
        Ok(Step::Acted)
    }

    /// The menu that is open, by its class; none while the world has the keys.
    pub(super) fn menu(&self) -> Result<Option<String>, BridgeError> {
        let all = self.bridge.raw(&json!([{ "find": { "class": "PalUserWidgetStackableUI", "ask": ["IsActivated"] } }]))?;
        let classes = all.first().map(Value::list).unwrap_or_default().iter().filter(|w| w["ask"][0].flag()).map(|w| w["class"].s());
        Ok(classes.filter(|class| !class.contains("InputListener")).map(String::from).next())
    }

    /// Closes a menu that is open though nothing is being done in it. (The key held at a bench brings up its recipes when
    /// the work runs out under it; with them up the character does not move, whatever else is pressed.)
    pub(super) fn clear(&mut self) -> Result<bool, BridgeError> {
        if self.cleared.is_some_and(|at| at.elapsed() < CLEAR) {
            return Ok(false);
        }
        self.cleared = Some(Instant::now());
        let Some(menu) = self.menu()? else { return self.hangs() };
        log_debug!(LOG, "closing the {menu} left open");
        self.bridge.input(&[Input::Stop])?;
        self.close()?;
        Ok(true)
    }

    /// Closes whatever menu is open, with the key for it.
    pub(super) fn close(&mut self) -> Result<(), BridgeError> {
        for _ in 0..4 {
            if self.menu()?.is_none() && !self.placing()? {
                break;
            }
            // (A question stays until it is answered.)
            if !self.answer(false)? {
                self.bridge.input(&[Input::Tap("Escape")])?;
            }
            soon(500, || Ok(self.menu()?.is_none() && !self.placing()?))?;
        }
        // (A talk is not closed with a key.)
        if self.menu()?.is_some_and(|menu| menu.contains(TALKS)) {
            self.leave_talk()?;
        }
        Ok(())
    }

    /// What is in the character's hands, which menu is open and what the screen says: for the log, when something does not come to be
    /// placed.
    fn hands(&self) -> Result<String, BridgeError> {
        let told = self.bridge.get("first:PalPlayerCharacter", &["ShooterComponent.HasWeapon", "BuilderComponent", "ActionComponent.CurrentActionType"])?;
        let texts: Vec<String> = self.bridge.ui()?.into_iter().map(|w| w.text).filter(|text| !text.is_empty()).collect();
        Ok(format!("{} in hand, building mode {}, at {}, the menu {:?} open, on screen {:?}", told[0]["class"].s(), self.placing()?, told[2], self.menu()?, &texts[texts.len().saturating_sub(25)..]))
    }

    /// Whether something is being placed.
    fn placing(&self) -> Result<bool, BridgeError> {
        let builder = reference(&self.bridge.get("first:PalPlayerCharacter", &["BuilderComponent"])?[0]).unwrap_or_default();
        Ok(self.bridge.call(&builder, "IsInBuildingMode", Value::Null).is_ok_and(|v| v["return"].flag()))
    }

    /// Puts up a building where there is room: goes where nothing stands too near, chooses it in the build menu, turns
    /// until it fits, and places it.
    pub(super) fn build(&mut self, me: &Me, what: &'static str, all: &[Building]) -> Result<Step, BridgeError> {
        // (The Palbox makes the camp: it takes a clearing. The rest goes up about it.)
        if what == PALBOX && self.site.is_none() {
            self.site = clearing(&self.bridge, me)?;
            log_debug!(LOG, "a clearing for the camp: {:?}", self.site.map(|at| format!("{:.0} m away", me.at.far(at) / 100.0)));
        }
        // (Some things stand on nothing but a foundation: before the one that is free, and looking at the middle of it.)
        let floor = self.lore.costs.get(what).is_some_and(|cost| cost.floor).then_some(self.memory.camp).flatten().and_then(|home| level::floor(all, home)).map(|b| b.at);
        let before_it = floor.map(|at| {
            let far = me.at.flat(at).max(1.0);
            Place { x: at.x + (me.at.x - at.x) / far * AHEAD, y: at.y + (me.at.y - at.y) / far * AHEAD, z: at.z }
        });
        let shares = TIGHT[usize::from(what == BED)];
        // (A bench is put up wherever it is needed.)
        let camp = self.memory.camp.filter(|camp| !ANYWHERE.contains(&what) || me.at.flat(*camp) < ROOM * 8.0);
        let spots = |share: f64| roomy(me.at, camp.unwrap_or(me.at), all, ROOM * share, &self.unfit);
        let places = before_it.or(self.site.filter(|_| what == PALBOX)).map(|at| vec![at]).unwrap_or_else(|| {
            // (One for a bench, which is put up anywhere, holds only near by.)
            let near = |at: Place| !ANYWHERE.contains(&what) || me.at.flat(at) < ROOM * 2.0;
            let kept = self.spot.filter(|(of, at, known)| *of == what && near(*at) && (*known || me.at.flat(*at) > KNOWN) && all.iter().all(|b| b.at.flat(*at) > ROOM * 0.5));
            kept.map_or_else(|| spots(shares[0]), |(_, at, _)| vec![at])
        });
        // (From afar nothing is known of the ground there. Once it is, one is chosen that a way leads to: a camp may have ledges.)
        let known = places.first().is_none_or(|at| me.at.flat(*at) < KNOWN);
        let first = places.first().copied().unwrap_or(me.at);
        let home = self.memory.camp.unwrap_or(me.at);
        let mut place = if known && places.len() > 1 && me.at.flat(first) > 1.0 { fit(&self.bridge, me, home, &places)? } else { Some(first) };
        for share in &shares[1..] {
            if place.is_none() {
                place = fit(&self.bridge, me, home, &spots(*share))?;
            }
        }
        let Some(place) = place else {
            // (To set out for one of them all the same is to run about below a ledge.)
            self.put_aside(what, "no way leads to where there is room for it");
            self.unfit.clear();
            return Ok(Step::Acted);
        };
        self.spot = Some((what, place, known));
        if me.at.flat(place) > if floor.is_some() { 60.0 } else { 150.0 } && !(floor.is_some() && self.tried(level::FLOOR.0, 40, "it is not got to")) {
            match self.walker.to(&self.bridge, me, place, if floor.is_some() { 50.0 } else { 120.0 })? {
                Progress::Walking => return Ok(Step::Acted),
                Progress::There => {}
                // (It may have got to where there is room as well.)
                Progress::Stuck if floor.is_none() && all.iter().all(|b| b.at.flat(me.at) > ROOM) => {}
                Progress::Stuck => {
                    log_debug!(LOG, "no way leads to where there is room for the {what}, {:.0} m off: another place", me.at.far(place) / 100.0);
                    self.spot = None;
                    self.unfit.push(place);
                    if self.tried(what, 3, "no way leads to where there is room for it") {
                        self.unfit.clear();
                        self.leave_for(what, ELSEWHERE);
                    }
                    return Ok(Step::Acted);
                }
            }
        }
        self.walker.stop(&self.bridge)?;
        let before = buildings(&self.bridge, me.at, 2000.0)?.len();
        let tab = self.lore.costs.get(what).map(|c| c.tab.clone()).unwrap_or_default();
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Tap("B")])?;
        let Some(menu) = until(Duration::from_secs(3), || bridge.shown(MENU))? else {
            self.close()?;
            self.tried(what, 3, "the build menu does not come up");
            return Ok(Step::Acted);
        };
        // (What is in it is there a moment after the menu itself.)
        let button = until(Duration::from_millis(1500), || {
            bridge.call(&menu, "SelectCategoryByTypeA", json!({ "TypeA": tab }))?;
            let entry = reference(&bridge.call(&menu, "GetWidgetByBuildObjectId", json!({ "BuildObjectId": what }))?["Widget"]);
            Ok(entry.map(|entry| bridge.get(&entry, &["WBP_PalInvisibleButton"])).transpose()?.and_then(|v| reference(&v[0])))
        })?;
        let Some(button) = button else {
            self.close()?;
            self.put_aside(what, "it is not in the build menu");
            return Ok(Step::Acted);
        };
        self.bridge.call(&button, "HandleButtonClicked", Value::Null)?;
        let builder = me.builder.clone();
        if until(Duration::from_secs(2), || Ok(bridge.call(&builder, "IsInBuildingMode", Value::Null)?["return"].flag().then_some(())))?.is_none() {
            // (That says nothing of the place: it is tried again there.)
            log_debug!(LOG, "the {what} does not come to hand: {}", self.hands()?);
            self.close()?;
            self.tried(what, 2, "it does not come to be placed");
            return Ok(Step::Acted);
        }
        let mut reasons: Vec<String> = Vec::new();
        for turn in 0..10 {
            // (Not with somebody at its throat: they come first.)
            if self.attacked(me)? {
                self.close()?;
                return Ok(Step::Acted);
            }
            // (By turns nearer and further; on a foundation a little to this side and to that, and from a step nearer each time.)
            let pitch = if turn % 2 == 0 { -14.0 } else { -24.0 };
            let look = floor.map_or([36.0 * f64::from(turn), pitch], |at| [me.at.yaw(at) + [0.0, 8.0, -8.0][turn as usize % 3], pitch]);
            self.bridge.input(&[Input::Look(look)])?;
            if floor.is_some() && turn % 3 == 2 {
                self.bridge.input(&[Input::Hold("W", 130)])?;
            }
            let mut told = String::new();
            soon(450, || {
                told = bridge.call(&builder, "IsEnableBuild", Value::Null)?["return"].s().to_string();
                Ok(told == "Success")
            })?;
            if told != "Success" {
                if !reasons.contains(&told) {
                    reasons.push(told);
                }
                // (It does not hold anything up to be placed: that says nothing of the place, and turning about does not help.)
                if turn == 2 && reasons == [UNREADY] {
                    log_debug!(LOG, "the {what} is not held up to be placed: {}", self.hands()?);
                    self.close()?;
                    self.tried(what, 2, "it does not come to be placed");
                    return Ok(Step::Acted);
                }
                continue;
            }
            self.bridge.input(&[Input::Tap("LeftMouseButton")])?;
            if soon(700, || Ok(buildings(&bridge, me.at, 2000.0)?.len() > before))? {
                log_info!(LOG, "placed a {what}");
                self.tries.remove(what);
                self.spot = None;
                // (What is next is chosen at once: gone on with as it was, it would put up one after the other.)
                self.weighed = None;
                if what == PALBOX {
                    self.memory.camp = Some(me.at);
                    self.memory.save();
                }
                self.close()?;
                return Ok(Step::Acted);
            }
        }
        self.close()?;
        (self.site, self.spot) = (None, None);
        self.unfit.push(me.at);
        let why = format!("it cannot stand here: {}", reasons.join(", "));
        if ANYWHERE.contains(&what) {
            // (Somewhere else it can: it is tried again as soon as something else has led the character on.)
            self.put_aside(what, &why);
            self.leave_for(what, ELSEWHERE);
        } else {
            // (At the camp it is tried some more there and then, rather than gone away from and come back to.)
            log_debug!(LOG, "{what}: {why}");
            // (What the base's next level does not ask for does not have it look for room over and over.)
            let asked = level::things(&self.camp.0).into_iter().any(|(one, _)| one == what);
            if self.tried(what, 3, &why) && !asked {
                self.leave_for(what, NO_ROOM);
            }
        }
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camp_s_missions_are_read_off_the_screen() {
        let screen = |texts: &[&str]| crate::bridge::model::widgets(&json!(texts.iter().map(|t| json!({"ref": "1.1.1", "kind": "text", "text": t})).collect::<Vec<_>>()));
        assert!(!missions_done(&screen(&["1/1", MISSIONS, "Build Wooden Chest.(0/1)", "Build Primitive Workbench.(1/1)", "0"])));
        assert!(missions_done(&screen(&[MISSIONS, "Build Wooden Chest.(1/1)", "Deploy a work Pal to the base.(3/2)", "0", "x (0/1)"])));
        assert!(!missions_done(&screen(&[MISSIONS, "0"])) && !missions_done(&screen(&["Build.(1/1)"])));
    }

    #[test]
    fn buildings_are_put_up_clear_of_each_other() {
        let camp = Place::default();
        let at = |x: f64, y: f64| Building { at: Place { x, y, z: 0.0 }, ..Building::default() };
        assert_eq!(roomy(camp, camp, &[], ROOM, &[])[0], camp);
        assert!(roomy(camp, camp, &[], ROOM, &[camp])[0].flat(camp) > ROOM / 2.0, "it was tried there");
        let all = [at(300.0, 0.0), at(0.0, 300.0)];
        let place = roomy(camp, camp, &all, ROOM, &[])[0];
        assert!(all.iter().all(|b| b.at.flat(place) > ROOM) && place.flat(camp) < ROOM * 2.0, "{place:?}");
        let away = Place { x: 9000.0, y: 0.0, z: 0.0 };
        assert!(roomy(away, camp, &all, ROOM, &[])[0].flat(camp) < ROOM * 4.6, "it goes up at the camp");
        assert!(roomy(away, camp, &[], ROOM, &[]).iter().all(|at| at.flat(camp) + AHEAD < BASE), "within its bounds: outside of them nothing is at hand that lies in the chests");
    }

    #[test]
    fn a_building_goes_where_a_way_leads() {
        let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
        let way = |whole: bool| Way { corners: Vec::new(), length: 0.0, whole, known: true };
        assert_eq!(led_to(&[at(1.0), at(2.0), at(3.0)], &[way(false), way(true), way(true)]), Some(at(2.0)), "not up on the ledge next to it");
        assert_eq!((led_to(&[at(1.0)], &[way(false)]), led_to(&[], &[])), (None, None));
    }

    #[test]
    fn a_clearing_is_level_and_known_all_over() {
        assert_eq!(uneven(&[Some(10.0), Some(60.0), Some(25.0)]), Some(50.0));
        assert_eq!(uneven(&[Some(10.0), None]), None);
    }
}
