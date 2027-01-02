//! The lie of the land: how high the ground is about the character and as far as its goal, felt out by lines down through
//! the world, and the best way over it for somebody who not only walks (which is all the game's navigation knows of) but
//! climbs walls, drops down ledges and swims, each at what it costs in time and breath.

mod bad;
pub(super) mod route;

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::LOG;
use crate::base::laps::Laps;
use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::log_debug;
use bad::{about, across, Bad, Cells, PerCell, Steps};

/// How far apart the places are whose height is felt, and how many of them a tile has each way.
pub const CELL: f64 = 300.0;
/// See [`CELL`].
const TILE: i32 = 16;
/// How many lines are drawn at a time (the game draws them between two frames; twice as many as that take twice as long).
const LINES: usize = 1024;
/// How many tiles that are.
const AT_A_TIME: usize = LINES / (TILE * TILE) as usize;
/// How many tiles to each side of the straight line to the goal are felt out at once, and looked for a way in first.
const STRIP: i32 = 2;
/// How near its goal a way ends that needs no looking further afield for a better one: along the ground, and in height.
const ARRIVES: (f64, f64) = (1200.0, 400.0);
/// For how long at the most ground further afield is felt out for one way: the character stands there meanwhile.
const AFIELD: Duration = Duration::from_millis(2000);
/// For how long at the most ground is felt out on the straight line to the goal, and for how long it goes on looking for a better way with
/// what it knows then: of a long way the rest is found as it comes nearer. (It took eleven seconds once, with somebody beating it.)
const PLANS: (Duration, Duration) = (Duration::from_millis(1000), Duration::from_millis(1800));
/// From how long on it is told what took so long about finding a way.
const SLOW: Duration = Duration::from_millis(700);
/// From how far above the character the lines lead down, and how far below it.
const DEPTH: (f64, f64) = (30_000.0, 20_000.0);
/// How long a tile in which some ground was not loaded is taken as it is, and how many tiles are kept.
const STALE: (Duration, usize) = (Duration::from_secs(15), 3000);
/// From how near on the game has the ground there as it is, in two steps: from further off there is only the bare land, without the
/// cliffs and rocks that stand on it, and what was felt then was up to seventy metres off.
const SHARP: [f64; 2] = [28_000.0, 46_000.0];
/// How much nearer than that it is for what was felt from further off to be felt anew.
const NEARER: f64 = 0.95;
/// How far ahead its way is looked over for ground that has become another since it was found, and by how much that is.
const ANOTHER: (f64, f64) = (15_000.0, 150.0);
/// What the game calls water, among what a line meets: what lakes and the sea are of, and what rivers are made with (they are
/// of no stuff of their own).
const WATER: (&str, &str) = ("PM_Pal_Water", "River");
/// How steep ground is at the most to stand on, as height by width (50 degrees).
pub const STANDS: f64 = 1.19;
/// How much higher than its slope makes it the next place may be for one still to walk there, as a share and besides.
const EVEN: (f64, f64) = (1.3, 60.0);
/// From how high a step on a way is looked at closely, in how many bits, and how much higher than a slope to stand on makes it
/// each bit may be (it is a wall otherwise); and how often a way is looked for anew because of that.
const CLOSELY: (f64, usize, f64, usize) = (110.0, 6, 50.0, 6);
/// How high a wall is climbed at the most, and how deep it drops at the most.
pub const LEAP: (f64, f64) = (850.0, 1300.0);
/// What a metre counts for against one on the level: swum (there it can neither fight nor get away from who lives in the water), where nothing is known, along a slope too steep to stand on,
/// and up a wall.
const DEAR: (f64, f64, f64, f64) = (3.0, 1.5, 4.0, 6.0);
/// What getting out of the water counts for, in centimetres on the level: it takes a jump and a climb.
const OUT: f64 = 1500.0;
/// What beginning to climb counts for, and to drop, in centimetres on the level. (A wall takes breath, and time to get it back,
/// and now and then it does not get up: a slope a good bit round is the quicker way. And a ledge took seven seconds, over 145 of
/// them, where five metres on the level take one.)
const BEGIN: (f64, f64) = (2500.0, 2500.0);
/// How deep a drop is that it takes in its stride, and what each centimetre beyond that counts for against one on the level: a deep
/// one hurts when the glider does not open in time, and a way about it is mostly the better one.
const FALLS: (f64, f64) = (600.0, 8.0);
/// How far about a place where it got stuck it keeps away from, and what each step there counts for all the same.
pub const SPOILT: (f64, f64) = (450.0, 8000.0);
/// How many places it looks at at the most for one way, and how much nearer one must come that does not lead there.
const LOOKS: (usize, f64) = (240_000, 1500.0);
/// How much more what is left to the goal counts for than it is straight on, in looking for a way: one that is longer by that at the most
/// is found several times as soon, and before it gives up it gets round what it would only have come to the foot of.
const EAGER: f64 = 1.2;
/// How often the ground that a way leads over is felt out, where it was not, and the way looked for anew.
const UNFELT: usize = 24;
/// How far below the goal still counts as there, how much nearer a way must bring it for each bit it ends lower than that, and how
/// many more places are looked at once it has come to the foot of where the goal is.
const FOOT: (f64, f64, usize) = (300.0, 3.0, 12_000);
/// By how much ground is at the goal's own height; how far about the goal there may be some, in places of the grid; and how much
/// nearer than that a place under it or over it must be to be worth as much.
const LEVEL: (f64, i32, f64) = (170.0, 4, 500.0);
/// How many steps of a way are pulled straight at a time, and how much dearer the straight line may be.
const TAUT: (usize, f64) = (64, 1.02);
/// How high the middle of the character is above the ground.
pub const MIDDLE: f64 = 90.0;
/// What the game calls a place with a draught of air, and by how much whoever it throws up is slowed on the way, in
/// centimetres a second each second.
const DRAUGHTS: (&str, f64) = ("PalLevelGimmickJumpSpot", 1568.0);
/// What being thrown up counts for, and a metre on the glider, against one on the level.
const FLIGHT: (f64, f64) = (6000.0, 1.1);
/// How long it is on its way up and until its glider carries it, in seconds, and how far it has come down again by then; how
/// fast it sinks from there on, and by how much faster each second (all as it was measured).
const GLIDE: (f64, f64, f64, f64) = (2.8, 250.0, 155.0, 47.0);
/// How far it flies at the most, how high above the ground it must come by, and how fast it is over the ground, in centimetres
/// a second.
const FLIES: (f64, f64, f64) = (14_000.0, 200.0, 500.0);
/// How deep it jumps with a glider.
const DEEP: f64 = 6000.0;

/// A place of the grid.
pub type Cell = (i32, i32);

/// The ground at a place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// how high it is
    pub z: f64,
    /// how steep, as height by width
    pub slope: f64,
    /// whether it is water
    pub water: bool,
}

impl Spot {
    /// Whether one can stand there, or swim.
    pub fn stands(&self) -> bool {
        self.water || self.slope <= STANDS
    }
}

/// How one gets to a place from the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// on foot
    Walk,
    /// swimming
    Swim,
    /// up a wall
    Climb,
    /// down a ledge
    Drop,
    /// up on a draught of air, and from there on the glider
    Fly,
}

impl How {
    /// Whether it is up a wall, down a ledge or through the air, where there is no ground to walk on.
    pub fn leaps(self) -> bool {
        matches!(self, How::Climb | How::Drop | How::Fly)
    }
}

/// A bit of a way.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    /// where to
    pub at: Place,
    /// how
    pub how: How,
}

/// What was reached of a way, while it is looked for.
#[derive(Debug, Clone, Copy)]
struct Node {
    /// what it costs to get there
    cost: f64,
    /// how high it is
    z: f64,
    /// how far it has climbed or dropped since it last stood
    leapt: f64,
    /// where it comes from, and how
    from: (Cell, How),
    /// whether one stands there
    stands: bool,
}

/// A place where a draught of air throws whoever steps into it up high.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Draught {
    /// where it is, on the ground
    pub at: Place,
    /// how high it throws
    pub up: f64,
    /// how fast it is over the ground then, in centimetres a second
    pub pace: f64,
}

impl Draught {
    /// How far about its middle it reaches: there are small ones and large ones.
    pub fn wide(&self) -> f64 {
        if self.pace > 700.0 {
            250.0
        } else {
            150.0
        }
    }
}

/// The ground that was felt out.
#[derive(Debug, Default)]
pub struct Land {
    /// the draughts of air of the world (they stay where they are), once they were looked for
    draughts: Option<Vec<Draught>>,
    /// the steps from one cell to the next that looked like slopes, and are walls
    sheer: Steps,
    /// the steps that were looked at closely
    sure: Steps,
    /// the steps on which something was found to stand in the way
    barred: Steps,
    /// the tiles
    tiles: PerCell<Tile>,
}

/// The ground of a tile, as it was felt.
#[derive(Debug, Default)]
struct Tile {
    /// that of each of its cells, where there was any
    spots: Vec<Option<Spot>>,
    /// when that was, if some of its ground was not there
    missing: Option<Instant>,
    /// from how far off
    off: f64,
}

impl Tile {
    /// Whether it was felt from so far off that the ground there was not yet as it is, and is for somebody `off` it now.
    fn blurred(&self, off: f64) -> bool {
        SHARP.iter().any(|sharp| self.off > *sharp && off < sharp * NEARER)
    }
}

/// Whether the ground at a place is another one than it was: so much higher or lower, or water where there was none.
fn another(old: Option<Spot>, new: Option<Spot>) -> bool {
    match (old, new) {
        (Some(old), Some(new)) => (old.z - new.z).abs() > ANOTHER.1 || old.water != new.water,
        (old, new) => old.is_some() != new.is_some(),
    }
}

/// How far the middle of a tile is from a place.
fn off(at: Place, tile: Cell) -> f64 {
    middle((tile.0 * TILE + TILE / 2, tile.1 * TILE + TILE / 2), 0.0).flat(at)
}

/// The cell a place is in.
fn cell(at: Place) -> Cell {
    ((at.x / CELL).round() as i32, (at.y / CELL).round() as i32)
}

/// The place in the middle of a cell, so high up.
fn middle(at: Cell, z: f64) -> Place {
    Place { x: f64::from(at.0) * CELL, y: f64::from(at.1) * CELL, z }
}

/// The tile a cell is in.
fn tile(at: Cell) -> Cell {
    (at.0.div_euclid(TILE), at.1.div_euclid(TILE))
}

/// The tile a cell is in and the three that it is nearest to: as many as are felt out at a time, and the way goes on into one of them
/// more often than not.
fn beside(at: Cell) -> [Cell; 4] {
    let t = tile(at);
    let side = |c: i32| if c.rem_euclid(TILE) * 2 < TILE { -1 } else { 1 };
    let (dx, dy) = (side(at.0), side(at.1));
    [t, (t.0 + dx, t.1), (t.0, t.1 + dy), (t.0 + dx, t.1 + dy)]
}

/// The cells of a tile, in the order they are kept.
fn cells(tile: Cell) -> impl Iterator<Item = Cell> {
    (0..TILE * TILE).map(move |i| (tile.0 * TILE + i % TILE, tile.1 * TILE + i / TILE))
}

/// The line down through the world at a place.
pub fn line(body: &str, at: Place) -> Ask {
    between(body, Place { z: at.z + DEPTH.0, ..at }, Place { z: at.z - DEPTH.1, ..at })
}

/// The line through the world from one place to another: it meets the water as well as the ground.
pub fn between(body: &str, from: Place, to: Place) -> Ask {
    Ask::call(
        "default:KismetSystemLibrary",
        "LineTraceSingle",
        json!({ "WorldContextObject": body, "Start": from.vector(), "End": to.vector(), "TraceChannel": "TraceTypeQuery1", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true }),
    )
}

/// What a line met.
pub fn spot(v: &Value) -> Option<Spot> {
    let hit = &v["OutHit"];
    let up = hit["ImpactNormal"]["Z"].float().clamp(0.02, 1.0);
    let at = Place::read(&hit["Location"]).filter(|_| v["return"].flag())?;
    let water = hit["PhysMaterial"]["name"].s() == WATER.0 || hit["HitObjectHandle"]["Actor"]["class"].s().contains(WATER.1);
    Some(Spot { z: at.z, slope: (1.0 - up * up).sqrt() / up, water })
}

/// The dry ground at these places that one can stand on, each so high up as it is; the others are left out.
pub fn dry(bridge: &Bridge, body: &str, places: &[Place]) -> Result<Vec<Place>, BridgeError> {
    let met = bridge.ask(&places.iter().map(|at| line(body, *at)).collect::<Vec<_>>())?;
    Ok(places.iter().zip(&met).filter_map(|(at, v)| spot(v).filter(|s| s.slope <= STANDS && !s.water).map(|s| Place { z: s.z + MIDDLE, ..*at })).collect())
}

impl Land {
    /// Feels out these tiles, but for those that were.
    fn feel(&mut self, bridge: &Bridge, body: &str, at: Place, tiles: &[Cell]) -> Result<(), BridgeError> {
        if self.tiles.len() > STALE.1 {
            self.tiles.clear();
        }
        let known = |land: &Land, tile: &Cell| land.tiles.get(tile).is_some_and(|old| old.missing.is_none_or(|at| at.elapsed() < STALE.0) && !old.blurred(off(at, *tile)));
        let new: Vec<Cell> = tiles.iter().filter(|tile| !known(self, tile)).copied().collect();
        let mut anew = Cells::default();
        for some in new.chunks(AT_A_TIME) {
            let lines: Vec<Ask> = some.iter().flat_map(|tile| cells(*tile)).map(|c| line(body, middle(c, at.z))).collect();
            let met: Vec<Option<Spot>> = bridge.ask(&lines)?.iter().map(spot).collect();
            for (tile, spots) in some.iter().zip(met.chunks((TILE * TILE) as usize)) {
                let missing = spots.iter().any(Option::is_none).then(Instant::now);
                let old = self.tiles.insert(*tile, Tile { spots: spots.to_vec(), missing, off: off(at, *tile) });
                if old.is_some_and(|old| old.spots != *spots) {
                    anew.insert(*tile);
                }
            }
        }
        // (What was looked at closely there was other ground.)
        if !anew.is_empty() {
            let stays = |(a, b): &(Cell, Cell)| !anew.contains(&tile(*a)) && !anew.contains(&tile(*b));
            self.sure.retain(stays);
            self.sheer.retain(stays);
        }
        Ok(())
    }

    /// The ground at a cell, felt out if it was not.
    fn at(&mut self, bridge: &Bridge, body: &str, at: Place, c: Cell) -> Result<Option<Spot>, BridgeError> {
        let t = tile(c);
        if self.tiles.get(&t).is_none_or(|old| old.blurred(off(at, t))) {
            self.feel(bridge, body, at, &beside(c))?;
        }
        Ok(self.felt(c))
    }

    /// The ground at a place of the grid as far as it was felt out already.
    fn felt(&self, c: Cell) -> Option<Spot> {
        let i = c.1.rem_euclid(TILE) * TILE + c.0.rem_euclid(TILE);
        self.tiles.get(&tile(c)).and_then(|tile| tile.spots.get(i as usize).copied().flatten())
    }

    /// Where the draughts of air are.
    pub fn draughts(&mut self, bridge: &Bridge) -> Result<Vec<Draught>, BridgeError> {
        if let Some(known) = &self.draughts {
            return Ok(known.clone());
        }
        let found = bridge.find(DRAUGHTS.0, &["RootComponent.RelativeLocation", "JumpZVelocity", "JumpFowardVelocity"], None)?;
        let draught =
            |thing: &crate::bridge::model::Thing| Some(Draught { at: Place::read(thing.value(0))?, up: thing.value(1).float().powi(2) / (2.0 * DRAUGHTS.1), pace: thing.value(2).float().max(500.0) });
        let all: Vec<Draught> = found.iter().filter_map(draught).filter(|d| d.up > 300.0).collect();
        // (None at all are told of while the world still loads.)
        self.draughts = Some(all.clone()).filter(|all| !all.is_empty());
        Ok(all)
    }

    /// The ground at a place, and whether it is water; none where none is known.
    pub fn ground(&mut self, bridge: &Bridge, body: &str, at: Place) -> Result<Option<Spot>, BridgeError> {
        self.at(bridge, body, at, cell(at))
    }

    /// The way over the land from `from` to `goal`, away from what is `spoilt`, each so far about; through the air as well for
    /// one that `glides`. A climb is `dear` times as dear as usual.
    pub fn way(&mut self, bridge: &Bridge, body: &str, (from, goal): (Place, Place), (spoilt, dear): (&[(Place, f64)], f64), glides: bool) -> Result<Vec<Leg>, BridgeError> {
        let draughts = if glides { self.draughts(bridge)? } else { Vec::new() };
        // (What lies between is felt out many lines at a time; what else the way comes by, as it does.)
        let (a, b) = (tile(cell(from)), tile(cell(goal)));
        let far = f64::from((a.0 - b.0).abs().max((a.1 - b.1).abs()).max(1));
        let between = (0..=far as i32).flat_map(|i| {
            let along = |a: i32, b: i32| a + (f64::from(b - a) * f64::from(i) / far).round() as i32;
            let (x, y) = (along(a.0, b.0), along(a.1, b.1));
            (-STRIP..=STRIP).flat_map(move |dx| (-STRIP..=STRIP).map(move |dy| (x + dx, y + dy)))
        });
        let mut tiles: Vec<Cell> = between.collect();
        tiles.sort_unstable();
        tiles.dedup();
        tiles.sort_by(|a, b| off(from, *a).total_cmp(&off(from, *b)));
        let mut laps = Laps::start();
        for some in tiles.chunks(AT_A_TIME) {
            if laps.took() > PLANS.0 {
                break;
            }
            self.feel(bridge, body, from, some)?;
        }
        laps.lap("ground between");
        let (known, mut times) = (self.tiles.len(), 0);
        let (mut legs, spoilt) = (Vec::new(), about(spoilt));
        // (Each tile besides is a question of its own, and the character stands there meanwhile: that is for when there is no way
        // through what was felt out already.)
        for afield in [false, true] {
            let (mut walled, mut unfelt) = (0, 0);
            let until = Instant::now() + AFIELD;
            while walled < CLOSELY.3 && unfelt < UNFELT {
                times += 1;
                let (sheer, barred) = (std::mem::take(&mut self.sheer), std::mem::take(&mut self.barred));
                let air = Air { draughts: &draughts, glides };
                let found = route((from, goal), Bad { spoilt: &spoilt, sheer: &sheer, barred: &barred, dear }, air, |c| {
                    if afield && (self.tiles.contains_key(&tile(c)) || Instant::now() < until) {
                        self.at(bridge, body, from, c)
                    } else {
                        Ok(self.felt(c))
                    }
                });
                (self.sheer, self.barred) = (sheer, barred);
                legs = found?;
                laps.lap("way");
                // (Ground that was not felt out may be anything: before it is taken for a way it is, and only as much of it as one leads over.)
                let mut new: Vec<Cell> = self.over(from, &legs).into_iter().flat_map(|c| beside(c).into_iter().take(if unfelt < UNFELT / 2 { 1 } else { 4 })).collect();
                new.sort_unstable();
                new.dedup();
                if !new.is_empty() && laps.took() < PLANS.1 {
                    self.feel(bridge, body, from, &new)?;
                    laps.lap("ground besides");
                    unfelt += 1;
                    continue;
                }
                let walls = self.look_closely(bridge, body, from, &legs)?;
                laps.lap("steps");
                if !walls || laps.took() > PLANS.1 + AFIELD {
                    break;
                }
                walled += 1;
            }
            if legs.last().is_some_and(|leg| leg.at.flat(goal) < ARRIVES.0 && (leg.at.z - goal.z).abs() < ARRIVES.1) {
                break;
            }
        }
        level(from, &mut legs);
        if laps.took() > SLOW {
            log_debug!(LOG, "the way over land took {laps}; {} tiles between and {} besides, looked for {times} times", tiles.len(), self.tiles.len().saturating_sub(known));
        }
        Ok(legs)
    }

    /// The cells of a way in tiles that were not felt out, one of each tile.
    fn over(&self, from: Place, legs: &[Leg]) -> Vec<Cell> {
        let mut all: PerCell<Cell> = PerCell::default();
        let starts = std::iter::once(cell(from)).chain(legs.iter().map(|leg| cell(leg.at)));
        for (a, leg) in starts.zip(legs) {
            for c in std::iter::once(cell(leg.at)).chain(line_of(a, cell(leg.at))) {
                if !self.tiles.contains_key(&tile(c)) {
                    all.entry(tile(c)).or_insert(c);
                }
            }
        }
        all.into_values().collect()
    }

    /// Feels out anew what of the next part of a way was felt from afar; whether some of the ground it leads over is another than it was
    /// when the way was found.
    pub fn changed(&mut self, bridge: &Bridge, body: &str, at: Place, legs: &[Leg]) -> Result<bool, BridgeError> {
        let mut on: Vec<Cell> = Vec::new();
        let (mut last, mut far) = (at, 0.0);
        for leg in legs {
            far += last.flat(leg.at);
            if far > ANOTHER.0 {
                break;
            }
            // (Through the air it does not matter what lies below.)
            if leg.how != How::Fly {
                on.extend(line_of(cell(last), cell(leg.at)));
                on.push(cell(leg.at));
            }
            last = leg.at;
        }
        on.retain(|c| self.tiles.get(&tile(*c)).is_none_or(|old| old.blurred(off(at, tile(*c)))));
        if on.is_empty() {
            return Ok(false);
        }
        let old: Vec<Option<Spot>> = on.iter().map(|c| self.felt(*c)).collect();
        let mut tiles: Vec<Cell> = on.iter().map(|c| tile(*c)).collect();
        tiles.sort_unstable();
        tiles.dedup();
        self.feel(bridge, body, at, &tiles)?;
        Ok(on.iter().zip(old).any(|(c, old)| another(old, self.felt(*c))))
    }

    /// Notes that something at `met` stands in the way straight on from one place to another: ways lead about it from now on.
    pub fn bar(&mut self, from: Place, to: Place, met: Place) {
        self.barred.extend(across(from, to, met));
    }

    /// Looks closely at the steps of a way that go up a good bit, for a bank between two places looks like a slope from one to
    /// the other. Whether there was a wall among them.
    fn look_closely(&mut self, bridge: &Bridge, body: &str, from: Place, legs: &[Leg]) -> Result<bool, BridgeError> {
        let starts = std::iter::once(Place { z: from.z, ..middle(cell(from), 0.0) }).chain(legs.iter().map(|leg| leg.at));
        let up = |(a, leg): &(Place, &Leg)| leg.how == How::Walk && leg.at.z - a.z > CLOSELY.0 && leg.at.flat(*a) < CELL * 1.5;
        let steps: Vec<(Place, Place)> = starts.zip(legs).filter(up).map(|(a, leg)| (a, leg.at)).filter(|(a, b)| self.sure.insert((cell(*a), cell(*b)))).collect();
        let share = |n: usize| n as f64 / CLOSELY.1 as f64;
        let between = |(a, b): &(Place, Place), n: usize| Place { x: a.x + (b.x - a.x) * share(n), y: a.y + (b.y - a.y) * share(n), z: from.z };
        let mut walls = false;
        for some in steps.chunks(LINES / CLOSELY.1) {
            let lines: Vec<Ask> = some.iter().flat_map(|step| (1..CLOSELY.1).map(|n| line(body, between(step, n)))).collect();
            let met: Vec<Option<Spot>> = bridge.ask(&lines)?.iter().map(spot).collect();
            for ((a, b), felt) in some.iter().zip(met.chunks(CLOSELY.1 - 1)) {
                let heights: Vec<f64> = [a.z - MIDDLE].into_iter().chain(felt.iter().flatten().map(|s| s.z)).chain([b.z - MIDDLE]).collect();
                if is_sheer(&heights, a.flat(*b) / CLOSELY.1 as f64) {
                    self.sheer.insert((cell(*a), cell(*b)));
                    walls = true;
                }
            }
        }
        Ok(walls)
    }
}

/// Over a hump too steep to stand on, a way that ends no higher than it began is no climb: it goes straight on there, when it can.
fn level(from: Place, legs: &mut [Leg]) {
    let mut last = from.z;
    for leg in legs {
        if leg.how == How::Climb && leg.at.z - last < EVEN.1 {
            leg.how = How::Walk;
        }
        last = leg.at.z;
    }
}

/// Whether there is a wall among these heights, each so far from the one before: somewhere they rise by more than a slope to
/// stand on and one stair. (Bit by bit a bank may look like stairs that is too steep as a whole.)
fn is_sheer(heights: &[f64], wide: f64) -> bool {
    let steep = |from: usize, to: usize| heights[to] - heights[from] > (to - from) as f64 * wide * STANDS + CLOSELY.2;
    (1..heights.len()).any(|to| (0..to).any(|from| steep(from, to)))
}

/// What a step from one cell to the next costs, how high that is, and how far it has climbed or dropped then; none when it
/// cannot be done.
fn step(a: &Node, b: Option<Spot>, wide: f64, (slope, sheer, wet): (f64, bool, bool), (deep, dear): (f64, f64)) -> Option<(f64, Node)> {
    let node = |cost: f64, z: f64, leapt: f64, how: How, stands: bool| (cost, Node { cost: a.cost + cost, z, leapt, from: ((0, 0), how), stands });
    let Some(b) = b else { return Some(node(wide * DEAR.1, a.z, 0.0, How::Walk, true)) };
    let up = b.z - a.z;
    // (Upwards it is the whole step that must not be too steep: both ends of it may be less so than what lies between, and
    // slantwise a bank is as steep as straight on.)
    let even = if up > 0.0 { up <= (wide * (slope + b.slope) / 2.0 * EVEN.0 + EVEN.1).min(CELL * STANDS) } else { -up <= wide * slope.max(b.slope) * EVEN.0 + EVEN.1 };
    if b.stands() && even && a.stands && !sheer {
        let dear = if b.water { DEAR.0 } else { 1.0 + (up / wide).max(0.0) };
        let out = if wet && !b.water { OUT } else { 0.0 };
        return Some(node(out + wide.hypot(up) * dear, b.z, 0.0, if b.water { How::Swim } else { How::Walk }, true));
    }
    let leapt = if a.stands { 0.0 } else { a.leapt };
    // (Up and down are counted apart: a wall half climbed is not dropped down.)
    if up >= 0.0 || leapt > 0.0 && up > -EVEN.1 {
        let high = leapt.max(0.0) + up.max(0.0);
        let begin = if a.stands { BEGIN.0 * dear } else { 0.0 };
        return (high <= LEAP.0 && leapt >= 0.0).then(|| node(begin + wide * if b.stands() { 1.0 } else { DEAR.2 } + up.max(0.0) * DEAR.3 * dear, b.z, high, How::Climb, b.stands()));
    }
    let fell = leapt.min(0.0) + up;
    let begin = if a.stands { BEGIN.1 } else { 0.0 };
    let beyond = |fell: f64| (-fell - FALLS.0).max(0.0) * FALLS.1;
    (-fell <= deep && leapt <= 0.0).then(|| node(begin + wide + beyond(fell) - beyond(leapt), b.z, fell, How::Drop, b.stands()))
}

/// What of the air can be used on a way.
#[derive(Debug, Clone, Copy)]
pub struct Air<'a> {
    /// the draughts of air
    pub draughts: &'a [Draught],
    /// whether the character has a glider
    pub glides: bool,
}

/// Where one can land that is thrown up at a cell to `top`: the cells it gets to on its glider, each with how high the ground
/// there is and how far off it is.
fn landings<E>(at: Cell, top: f64, spot: &mut impl FnMut(Cell) -> Result<Option<Spot>, E>) -> Result<Vec<(Cell, f64, f64)>, E> {
    let mut all = Vec::new();
    for i in 0..16 {
        let (sin, cos) = (f64::from(i) * std::f64::consts::TAU / 16.0).sin_cos();
        // (It is thrown forwards as well: it does not come down right beside.)
        for far in (3..).map(|n| f64::from(n) * CELL).skip_while(|far| *far < FLIES.2 * GLIDE.0 * 0.8).take_while(|far| *far <= FLIES.0) {
            let to = (at.0 + (cos * far / CELL).round() as i32, at.1 + (sin * far / CELL).round() as i32);
            let time = (far / FLIES.2 - GLIDE.0).max(0.0);
            let high = top - GLIDE.1 - GLIDE.2 * time - GLIDE.3 * time * time / 2.0;
            let Some(ground) = spot(to)? else { continue };
            if ground.z + FLIES.1 > high {
                break;
            }
            if !ground.water && ground.stands() {
                all.push((to, ground.z, far));
            }
        }
    }
    Ok(all)
}

/// The cells on the straight line from one to another, without the first.
fn line_of(a: Cell, b: Cell) -> impl Iterator<Item = Cell> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let n = dx.abs().max(dy.abs());
    let part = move |d: i32, i: i32| (f64::from(d) * f64::from(i) / f64::from(n)).round() as i32;
    (1..=n).map(move |i| (a.0 + part(dx, i), a.1 + part(dy, i)))
}

/// A way made of steps in eight directions pulled straight wherever that is as good: of many that are as long the search finds one
/// that goes slantwise first and straight on then, which looks like a zigzag.
fn taut<E>(start: (Cell, Node), steps: &[(Cell, Node)], bad: Bad, deep: f64, mut spot: impl FnMut(Cell) -> Result<Option<Spot>, E>) -> Result<Vec<(Cell, Node)>, E> {
    let (mut all, mut last, mut i) = (Vec::with_capacity(steps.len()), start, 0);
    while i < steps.len() {
        let walks = steps[i..].iter().take(TAUT.0).take_while(|(_, node)| node.from.1 == How::Walk && node.stands).count();
        let mut pulled = None;
        for n in (2..=walks).rev() {
            let (end, goal) = steps[i + n - 1];
            let most = (goal.cost - last.1.cost) * TAUT.1 + 1.0;
            let (mut at, mut line) = (last, Vec::with_capacity(n));
            for next in line_of(last.0, end) {
                let (slope, wet) = spot(at.0)?.map_or((0.0, false), |s| (if s.water { 0.0 } else { s.slope }, s.water));
                let wide = f64::from(next.0 - at.0 .0).hypot(f64::from(next.1 - at.0 .1)) * CELL;
                let Some((_, mut to)) = step(&at.1, spot(next)?, wide, (slope, bad.sheer.contains(&(at.0, next)), wet), (deep, bad.dear)) else { break };
                if to.from.1 != How::Walk || !to.stands || bad.shuns(at.0, next) || to.cost - last.1.cost > most {
                    break;
                }
                to.from.0 = at.0;
                at = (next, to);
                line.push(at);
            }
            if at.0 == end {
                pulled = Some((n, line));
                break;
            }
        }
        // (What it cost is counted from where the steps come from, as it was.)
        let (n, mut line) = pulled.unwrap_or_else(|| (1, vec![steps[i]]));
        i += n;
        if let Some(end) = line.last_mut() {
            end.1.cost = steps[i - 1].1.cost;
            last = *end;
        }
        all.append(&mut line);
    }
    Ok(all)
}

/// The best way over the land from `from` to `goal`, by what `spot` tells of the ground at each cell, away from what is
/// `bad`; where none leads there, to where it comes nearest; none when that is no nearer than here.
pub fn route<E>((from, goal): (Place, Place), bad: Bad, air: Air, mut spot: impl FnMut(Cell) -> Result<Option<Spot>, E>) -> Result<Vec<Leg>, E> {
    let deep = if air.glides { DEEP } else { LEAP.1 };
    let (start, end) = (cell(from), cell(goal));
    let left = |c: Cell| f64::from(c.0 - end.0).hypot(f64::from(c.1 - end.1)) * CELL;
    // (At the foot of a cliff it is not with who stands on top of it. What is high above all ground there flies, or hangs.)
    let (feet, high) = (goal.z - MIDDLE, goal.z - MIDDLE - FOOT.0);
    let (mut tops, mut even) = (false, None);
    for (dx, dy) in (-LEVEL.1..=LEVEL.1).flat_map(|dx| (-LEVEL.1..=LEVEL.1).map(move |dy| (dx, dy))) {
        let (off, Some(s)) = (dx.abs().max(dy.abs()), spot((end.0 + dx, end.1 + dy))?) else { continue };
        tops |= off <= 1 && s.z >= high;
        // (Somebody may be in the water, but only right where they are.)
        if (s.z - feet).abs() < LEVEL.0 && (!s.water || off == 0) {
            even = Some(even.map_or(off, |least: i32| least.min(off)));
        }
    }
    // (Nor on the roof over somebody, or under the platform they stand on, as long as there is ground at their height close by.)
    let short = |z: f64| match even {
        Some(_) if (z - feet).abs() > LEVEL.0 => (z - feet).abs() - LEVEL.0 + LEVEL.2,
        None if tops => (high - z).max(0.0),
        _ => 0.0,
    };
    let reach = even.unwrap_or(1).max(1);
    let mut most = LOOKS.0;
    let mut nodes: PerCell<Node> = PerCell::default();
    let mut open = BinaryHeap::new();
    nodes.insert(start, Node { cost: 0.0, z: from.z - MIDDLE, leapt: 0.0, from: (start, How::Walk), stands: true });
    open.push(Reverse(((left(start) * EAGER) as u64, 0_u64, start)));
    let (mut best, mut looks) = ((left(start) + short(from.z - MIDDLE) * FOOT.1 - LOOKS.1, None), 0);
    while let Some(Reverse((_, cost, at))) = open.pop() {
        let Some(node) = nodes.get(&at).copied() else { continue };
        if cost > node.cost as u64 {
            continue;
        }
        let off = left(at) + short(node.z) * FOOT.1;
        if node.stands && off < best.0 {
            best = (off, Some(at));
        }
        looks += 1;
        let near = (at.0 - end.0).abs().max((at.1 - end.1).abs());
        if near <= reach && node.stands && short(node.z) <= 0.0 {
            break;
        }
        if near <= 1 && node.stands {
            most = most.min(looks + FOOT.2);
        }
        if looks > most {
            break;
        }
        if let Some(draught) = air.draughts.iter().find(|d| node.stands && air.glides && cell(d.at) == at && (d.at.z - node.z).abs() < 400.0) {
            for (next, z, far) in landings(at, node.z + draught.up, &mut spot)? {
                let to = Node { cost: node.cost + FLIGHT.0 + far * FLIGHT.1, z, leapt: 0.0, from: (at, How::Fly), stands: true };
                if nodes.get(&next).is_none_or(|old| to.cost < old.cost - 1.0) {
                    nodes.insert(next, to);
                    open.push(Reverse(((to.cost + left(next) * EAGER) as u64, to.cost as u64, next)));
                }
            }
        }
        let (slope, wet) = spot(at)?.map_or((0.0, false), |s| (if s.water { 0.0 } else { s.slope }, s.water));
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let next = (at.0 + dx, at.1 + dy);
            let wide = f64::from(dx).hypot(f64::from(dy)) * CELL;
            let Some((_, mut to)) = step(&node, spot(next)?, wide, (slope, bad.sheer.contains(&(at, next)), wet), (deep, bad.dear)) else { continue };
            if bad.shuns(at, next) {
                to.cost += SPOILT.1;
            }
            to.from.0 = at;
            if nodes.get(&next).is_none_or(|old| to.cost < old.cost - 1.0) {
                nodes.insert(next, to);
                open.push(Reverse(((to.cost + left(next) * EAGER) as u64, to.cost as u64, next)));
            }
        }
    }
    let Some(mut at) = best.1 else { return Ok(Vec::new()) };
    let mut steps = Vec::new();
    while at != start && steps.len() < nodes.len() {
        let Some(node) = nodes.get(&at) else { break };
        steps.push((at, *node));
        at = node.from.0;
    }
    steps.reverse();
    if let Some(first) = nodes.get(&start) {
        steps = taut((start, *first), &steps, bad, deep, &mut spot)?;
    }
    // (A wall or a ledge is one leg, from where it stands to where it stands again.)
    let (mut legs, mut leap) = (Vec::new(), None);
    for (at, node) in steps {
        let how = node.from.1;
        // (A draught of air is a small thing: to the middle of it.)
        if let Some(draught) = air.draughts.iter().find(|d| how == How::Fly && cell(d.at) == node.from.0) {
            legs.push(Leg { at: Place { z: draught.at.z + MIDDLE, ..draught.at }, how: How::Walk });
        }
        if how.leaps() {
            leap = Some(how);
        }
        if node.stands {
            legs.push(Leg { at: middle(at, node.z + MIDDLE), how: leap.take().unwrap_or(how) });
        }
    }
    Ok(legs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Level ground so high.
    fn flat(z: f64) -> Option<Spot> {
        Some(Spot { z, slope: 0.0, water: false })
    }

    /// The way from the origin to a place 20 cells on, over ground told of by `spot`: how it goes, and how far aside.
    fn over(spoilt: &[(Place, f64)], z: f64, spot: impl Fn(Cell) -> Option<Spot>) -> (Vec<How>, i32, Option<Place>) {
        let start = spot((0, 0)).map_or(0.0, |s| s.z) + MIDDLE;
        let ends = (Place { x: 0.0, y: 0.0, z: start }, Place { x: 20.0 * CELL, y: 0.0, z });
        let legs = route(ends, Bad { spoilt: &about(spoilt), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: false }, |c| Ok::<_, ()>(spot(c))).unwrap();
        let aside = legs.iter().map(|leg| cell(leg.at).1.abs()).max().unwrap_or(0);
        let mut how: Vec<How> = legs.iter().map(|leg| leg.how).collect();
        how.dedup();
        (how, aside, legs.last().map(|leg| leg.at))
    }

    #[test]
    fn the_tiles_felt_out_together_lie_about_the_cell() {
        assert_eq!(beside((0, 0)), [(0, 0), (-1, 0), (0, -1), (-1, -1)]);
        assert_eq!(beside((-1, 20)), [(-1, 1), (0, 1), (-1, 0), (0, 0)]);
    }

    #[test]
    fn ground_that_was_felt_from_afar_is_felt_anew_from_near_by() {
        let tile = |off: f64| Tile { off, ..Tile::default() };
        assert!(tile(90_000.0).blurred(40_000.0) && tile(90_000.0).blurred(20_000.0) && tile(40_000.0).blurred(20_000.0));
        assert!(!tile(90_000.0).blurred(60_000.0) && !tile(40_000.0).blurred(35_000.0), "no nearer yet than it has to be");
        assert!(!tile(20_000.0).blurred(5_000.0) && !tile(20_000.0).blurred(90_000.0), "what was felt from near by stays");
        let spot = |z: f64, water: bool| Some(Spot { z, slope: 0.1, water });
        assert!(another(spot(-200.0, false), spot(5300.0, false)) && another(spot(0.0, true), spot(0.0, false)) && another(None, spot(0.0, false)));
        assert!(!another(spot(0.0, false), spot(100.0, false)) && !another(None, None));
    }

    #[test]
    fn a_river_is_water_as_a_lake_is() {
        let met = |stuff: &str, class: &str| {
            let hit = json!({"Location": {"X": 1.0, "Y": 2.0, "Z": 3.0}, "ImpactNormal": {"Z": 1.0}, "PhysMaterial": {"name": stuff}, "HitObjectHandle": {"Actor": {"class": class}}});
            spot(&json!({"return": true, "OutHit": hit})).unwrap().water
        };
        assert!(met("PM_Pal_Water", "InstancedFoliageActor") && met("DefaultPhysicalMaterial", "BP_UltimateRiverTool_C"));
        assert!(!met("DefaultPhysicalMaterial", "Landscape"));
    }

    #[test]
    fn after_climbs_that_failed_it_goes_about_the_cliff() {
        // (A cliff 6 m high right across, with a ramp up to its top a good way aside.)
        let land = |c: Cell| if c.0 < 10 && c.1 < 60 { flat(0.0) } else { flat(if c.1 >= 60 { f64::from(c.0.clamp(0, 10)) * 60.0 } else { 600.0 }) };
        let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 20.0 * CELL, y: 0.0, z: 600.0 });
        let climbs = |dear: f64| {
            let legs =
                route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear }, Air { draughts: &[], glides: false }, |c| Ok::<_, ()>(land(c))).unwrap();
            assert!(legs.last().is_some_and(|leg| leg.at.flat(ends.1) <= CELL * 1.5), "it gets there: {:?}", legs.last());
            legs.iter().any(|leg| leg.how == How::Climb)
        };
        assert!(climbs(1.0), "up it goes as long as that works");
        assert!(!climbs(9.0));
    }

    #[test]
    fn a_bank_that_looks_like_a_slope_is_gone_round() {
        // (The bank by the pond, as it was measured: 2.1 m sheer between two places 4.2 m apart.)
        assert!(is_sheer(&[3770.0, 3770.0, 3770.0, 3982.0, 4008.0, 4010.0, 4012.0], 70.0));
        assert!(!is_sheer(&[3770.0, 3811.0, 3852.0, 3893.0, 3934.0, 3975.0, 4016.0], 70.0), "as high, but even");
        assert!(is_sheer(&[400.0, 410.0, 493.0, 576.0, 660.0, 665.0, 670.0], 50.0), "2.5 m within a metre and a half");
        let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 3600.0, y: 0.0, z: 240.0 + MIDDLE });
        let bank = |c: Cell| Some(Spot { z: if c.0 > 2 { 240.0 } else { 0.0 }, slope: if c.0 == 3 { 1.0 } else { 0.0 }, water: false });
        let sheer: Steps = (-6..4).flat_map(|y| [-1, 0, 1].map(|dy| ((2, y), (3, y + dy)))).collect();
        let way = |sheer: &Steps| route(ends, Bad { spoilt: &Cells::default(), sheer, barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: false }, |c| Ok::<_, ()>(bank(c))).unwrap();
        assert!(!way(&Steps::default()).is_empty() && way(&Steps::default()).iter().all(|leg| leg.at.y == 0.0), "straight up as long as nothing is known of it");
        let round = way(&sheer);
        assert!(round.iter().all(|leg| leg.how == How::Walk) && round.iter().any(|leg| leg.at.y >= 900.0), "{round:?}");
    }

    #[test]
    fn it_goes_straight_over_level_ground_and_about_what_is_spoilt() {
        let (how, aside, end) = over(&[], 0.0, |_| flat(0.0));
        assert!(how == [How::Walk] && aside == 0 && end.unwrap().x >= 19.0 * CELL);
        let (_, aside, end) = over(&[(Place { x: 10.0 * CELL, y: 0.0, z: 0.0 }, SPOILT.0)], 0.0, |_| flat(0.0));
        assert!(aside >= 2 && end.unwrap().x >= 19.0 * CELL);
    }

    #[test]
    fn it_gets_to_who_stands_on_a_platform_under_a_roof() {
        // (A house on stilts on level ground: the roof 8 m up over the platform 3.5 m up, which sticks out at the far side, by the hill.)
        let land = |c: Cell| {
            let high = match c {
                (9..=11, -1..=1) => 800.0,
                (12..=13, -1..=1) => 350.0,
                (14.., _) => 500.0,
                _ => 0.0,
            };
            Ok::<_, ()>(flat(high))
        };
        let way = |from: (i32, f64), z: f64| {
            let ends = (Place { x: f64::from(from.0) * CELL, y: 0.0, z: from.1 + MIDDLE }, Place { x: 10.0 * CELL, y: 0.0, z: z + MIDDLE });
            route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: false }, land).unwrap()
        };
        let ends = |legs: &[Leg]| legs.last().map(|leg| (leg.at.x / CELL, leg.at.z - MIDDLE));
        assert_eq!(ends(&way((0, 0.0), 350.0)), Some((12.0, 350.0)), "from afar");
        assert_eq!(ends(&way((10, 800.0), 350.0)), Some((12.0, 350.0)), "from the roof");
        assert_eq!(ends(&way((0, 0.0), 800.0)), Some((9.0, 800.0)), "to who is on the roof");
    }

    #[test]
    fn it_does_not_end_at_the_foot_of_the_cliff_the_goal_is_on() {
        // (A plateau of 24 m with a slope up to it at its far side.)
        let land = |c: Cell| {
            let on = c.0 >= 10 && c.1.abs() <= 8;
            let slope = c.0 > 20;
            Ok::<_, ()>(Some(Spot {
                z: if !on {
                    0.0
                } else if slope {
                    (2400.0 - f64::from(c.0 - 20) * 200.0).max(0.0)
                } else {
                    2400.0
                },
                slope: if on && slope { 0.67 } else { 0.0 },
                water: false,
            }))
        };
        let way = |z: f64| {
            let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 10.0 * CELL, y: 0.0, z: z + MIDDLE });
            route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: false }, land).unwrap()
        };
        let legs = way(2400.0);
        assert!(legs.last().unwrap().at.z > 2300.0 && legs.iter().any(|leg| leg.at.x > 20.0 * CELL), "{:?}", legs.last());
        assert!(way(6000.0).iter().all(|leg| leg.at.x < 11.0 * CELL), "what flies above it is gone to as before");
    }

    #[test]
    fn a_slanted_way_is_straight_and_no_zigzag() {
        let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 24.0 * CELL, y: 9.0 * CELL, z: MIDDLE });
        let legs =
            route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: false }, |_| Ok::<_, ()>(flat(0.0))).unwrap();
        let end = legs.last().unwrap().at;
        assert!(end.flat(ends.1) < CELL * 2.0 && legs.len() <= 24, "{legs:?}");
        let off = |at: Place| (at.y - at.x * end.y / end.x).abs();
        assert!(legs.iter().all(|leg| off(leg.at) < CELL), "{legs:?}");
    }

    #[test]
    fn a_draught_of_air_takes_it_up_a_cliff() {
        // (A cliff of twelve metres right across its way, and a draught of air a little before it and aside.)
        let cliff = |c: Cell| Ok::<_, ()>(flat(if c.0 >= 12 { 1200.0 } else { 0.0 }));
        let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 20.0 * CELL, y: 0.0, z: 1200.0 + MIDDLE });
        let draughts = [Draught { at: Place { x: 7.0 * CELL, y: 3.0 * CELL, z: 0.0 }, up: 2000.0, pace: 500.0 }];
        let hows = |glides: bool| {
            let mut all: Vec<How> = route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &draughts, glides }, cliff)
                .unwrap()
                .iter()
                .map(|leg| leg.how)
                .collect();
            all.dedup();
            all
        };
        assert!(hows(true).contains(&How::Fly), "{:?}", hows(true));
        assert!(!hows(false).contains(&How::Fly), "without a glider it would only come down again");
        let legs = route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &draughts, glides: true }, cliff).unwrap();
        let fly = legs.iter().position(|leg| leg.how == How::Fly).unwrap();
        assert!(legs[fly - 1].at.flat(draughts[0].at) < 1.0 && legs[fly].at.x >= 12.0 * CELL, "by the middle of it, to the top");
    }

    #[test]
    fn a_bank_too_steep_to_walk_up_is_gone_about() {
        // (Ground four metres up behind a bank that is steep, but at no place it is felt too steep to stand on; a ramp to the side.)
        let bank = |c: Cell| {
            let z = if c.0 >= 10 { 400.0 } else { 0.0 };
            let ramp = (6.0..=10.0).contains(&f64::from(c.0)).then(|| f64::from(c.0 - 6) * 100.0);
            Some(Spot { z: ramp.filter(|_| c.1 == 6).unwrap_or(z), slope: if (9..=10).contains(&c.0) { 1.1 } else { 0.35 }, water: false })
        };
        let (how, aside, _) = over(&[], 400.0, bank);
        assert_eq!((how, aside), (vec![How::Walk], 6));
    }

    #[test]
    fn it_climbs_a_wall_its_breath_lasts_for_and_goes_about_a_higher_one() {
        let wall = |high: f64, gap: i32| {
            move |c: Cell| {
                flat(if c.0 >= 10 && c.1 != gap {
                    high
                } else if c.0 >= 10 {
                    f64::from(c.0 - 10) * 100.0
                } else {
                    0.0
                })
            }
        };
        assert_eq!(over(&[], 600.0, wall(600.0, 99)).0, [How::Walk, How::Climb, How::Walk]);
        let (how, aside, end) = over(&[], 2000.0, |c| {
            flat(if c.0 < 10 || c.1 == 7 {
                0.0
            } else if c.0 < 15 {
                2000.0
            } else {
                0.0
            })
        });
        assert!(how == [How::Walk] && aside == 7 && end.unwrap().x >= 19.0 * CELL, "through the gap in a cliff");
    }

    #[test]
    fn it_drops_down_a_ledge_but_not_down_a_cliff() {
        let (how, _, end) = over(&[], 0.0, |c| flat(if c.0 < 10 { 1000.0 } else { 0.0 }));
        assert!(how == [How::Walk, How::Drop, How::Walk] && end.unwrap().x >= 19.0 * CELL);
        let (_, _, end) = over(&[], 0.0, |c| flat(if c.0 < 10 { 3000.0 } else { 0.0 }));
        assert!(end.unwrap().x < 10.0 * CELL, "it stops at the edge");
    }

    #[test]
    fn a_steep_slope_counts_as_a_wall_all_the_way_up() {
        let steep = |high: f64| move |c: Cell| Some(Spot { z: f64::from((c.0 - 8).clamp(0, 4)) * high / 4.0, slope: if (8..12).contains(&c.0) { 2.5 } else { 0.0 }, water: false });
        assert!(over(&[], 800.0, steep(800.0)).2.unwrap().x >= 19.0 * CELL);
        assert!(over(&[], 2400.0, steep(2400.0)).2.unwrap().x < 12.0 * CELL, "its breath does not last");
    }

    #[test]
    fn it_swims_where_there_is_no_way_about() {
        let river = |c: Cell| Some(Spot { z: if (8..12).contains(&c.0) { -60.0 } else { 0.0 }, slope: 0.0, water: (8..12).contains(&c.0) });
        assert_eq!(over(&[], 0.0, river).0, [How::Walk, How::Swim, How::Walk]);
        assert!(over(&[], 0.0, |_| None).2.unwrap().x >= 19.0 * CELL, "ground that is not loaded is gone over");
    }

    #[test]
    fn it_goes_about_a_deep_cliff_rather_than_jump_off_it() {
        // (An edge right across its way, with a ramp down a good way aside.)
        let ends = (Place { x: 0.0, y: 0.0, z: MIDDLE }, Place { x: 20.0 * CELL, y: 0.0, z: MIDDLE });
        let drops = |deep: f64| {
            let fall = |x: i32| (1.0 - f64::from(x - 8) / 12.0).clamp(0.0, 1.0);
            let land = |c: Cell| {
                let ramp = c.1 > 14 && (8..20).contains(&c.0);
                let z = if c.0 < 8 || ramp { deep * fall(c.0) } else { 0.0 };
                Ok::<_, ()>(Some(Spot { z, slope: if ramp { deep / 12.0 / CELL } else { 0.0 }, water: false }))
            };
            let ends = (Place { z: deep + MIDDLE, ..ends.0 }, ends.1);
            let legs = route(ends, Bad { spoilt: &Cells::default(), sheer: &Steps::default(), barred: &Steps::default(), dear: 1.0 }, Air { draughts: &[], glides: true }, land).unwrap();
            let starts = std::iter::once(ends.0).chain(legs.iter().map(|leg| leg.at));
            starts.zip(&legs).filter(|(_, leg)| leg.how == How::Drop).map(|(from, leg)| from.z - leg.at.z).fold(0.0, f64::max)
        };
        assert!(drops(500.0) > 300.0, "down a low one it jumps");
        assert!(drops(2500.0) < 700.0, "not down one of 25 metres: {}", drops(2500.0));
    }
}
