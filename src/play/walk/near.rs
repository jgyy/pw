//! A way through what stands close by: out of a house by its door, between fences, around a cart. Neither the navigation
//! nor the lie of the land (which is seen from above, roofs and all) knows of these; they are felt out with the shape of the
//! character itself, step by step, until a way leads through.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::land::Cell;
use super::{along, feel, length, steer, Walker, BREATH, GAZE, HOLD, KEYS, LOG, PACE, PITCH, RUN};
use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_debug;
use crate::play::senses::Me;

/// How long a step is that is felt out, and how far about the character that is done; and the same for a closer look, when that
/// finds no way in to what is near: a doorway may lie between two of the long steps.
const STEP: [(f64, f64); 2] = [(70.0, 2200.0), (35.0, 1000.0)];
/// How many places are looked at at the most, and how many at a time (the game answers between two frames).
const LOOKS: (usize, usize) = (900, 48);
/// What a game's character bumps into, by the name the engine has for it.
const SHAPE: &str = "PlayerPawn";
/// How wide and how high the part of the character is that must fit through, either way from its middle, and how far that is
/// held above the ground (what is lower it steps onto). (It is 34 wide: it may stand that near a wall already.)
pub(super) const BODY: (f64, f64, f64) = (33.0, 55.0, 10.0);
/// How wide a way has room to spare, and how many times over a step counts that it just fits through: along a wall it brushes against
/// that, and takes hold of it.
const WIDE: (f64, f64) = (52.0, 3.0);
/// How far up a step may lead and how far down, and how high the middle of the character is above the ground.
const RISE: (f64, f64, f64) = (62.0, 260.0, 90.0);
/// How much higher or lower a step may lead for what was felt on the level to tell of it: that nothing is in the way, and that
/// something is (it may have been the ground).
const EVEN: (f64, f64) = (30.0, 10.0);
/// How high the eyes are above the middle of the character, and how near somebody the line to them may end: at their own body.
const EYES: (f64, f64) = (60.0, 70.0);
/// How much nearer a way must bring it that does not lead there.
const GAIN: f64 = 300.0;
/// How much higher or lower than the goal still counts as there.
const LEVEL: f64 = 250.0;

/// In which directions an edge is looked for, in degrees from where it means to land; how far apart the places are at which the ground is
/// felt, and how many there are in each; and for how much more way each degree counts.
const EDGE: ([f64; 15], f64, i32, f64) = ([0.0, 15.0, -15.0, 30.0, -30.0, 45.0, -45.0, 65.0, -65.0, 90.0, -90.0, 120.0, -120.0, 150.0, -150.0], 90.0, 16, 4.0);
/// How much deeper than where it means to land the ground below an edge is felt for.
const DEEPER: f64 = 1000.0;
/// From how deep on it is an edge, and how much higher than where it means to land the ground below it may be.
const FALLS: (f64, f64) = (230.0, 500.0);

/// How much higher each step straight on may be than the one before, and how deep it may lead down; and from how far above the straight
/// line there to how far below it the ground is looked for.
const STRAIGHT: (f64, f64, f64, f64) = (100.0, 500.0, 250.0, 700.0);

/// Among how many corners that follow one another it looks for a straight way past those between, and how much wider than itself
/// that has to be.
const TAUT: (usize, f64) = (8, 4.0);

/// How often on a walk it looks for a way through what stands close by, how near the goal that leads, how near a corner of it
/// counts as round it, how long it may get no nearer to one, and how near one that it has run past does.
/// Where it is going itself counts as reached from so many times as far off as it is to come near that, and from no further than the last.
const LANES: (u32, f64, f64, Duration, f64, f64, f64) = (8, 110.0, 55.0, Duration::from_millis(1600), 200.0, 1.5, 250.0);

/// A step from a place, so high up, to one beside it.
pub(super) type Move = ((Cell, f64), Cell);

/// What is felt of a step that can be taken: how high the character stands after it, and how many times over its length counts.
pub(super) struct Felt(f64, f64);

impl From<f64> for Felt {
    fn from(high: f64) -> Felt {
        Felt(high, 1.0)
    }
}

/// A place that was reached: what it cost to get there, how high it is, and from where.
type Node = (f64, f64, Option<Cell>);

/// Whether the character has got round a corner on its way `from` the one before to the one `after` it: it is there, or has run a
/// little past it. (Short of it, what it goes round is still in the way, however near the next one is from there.)
fn round(from: Place, at: Place, corner: Place, after: Option<Place>) -> bool {
    let off = at.flat(corner);
    let past = (at.x - corner.x) * (corner.x - from.x) + (at.y - corner.y) * (corner.y - from.y) > 0.0;
    off < LANES.2 || off < LANES.4 && past && after.is_none_or(|after| at.flat(after) < corner.flat(after))
}

/// Where a cell is that is counted from `from` in steps so long.
pub(super) fn place(from: Place, step: f64, at: Cell, z: f64) -> Place {
    Place { x: from.x + f64::from(at.0) * step, y: from.y + f64::from(at.1) * step, z }
}

/// How far a search goes: each step is so long, none is so far off as the second, and so many places are looked at, so many at a time.
pub(super) type Reach = (f64, f64, (usize, usize));

/// A cell on a way, and how high the character stands there.
pub(super) type Stand = (Cell, f64);

/// The way from one of some cells (counted from `from`) to the first that `ends` it, those first that `left` has the least for, by what
/// `feel` tells of each of some steps: how high the character stands after it, or nothing when it cannot be taken. Where none leads
/// there, the way to the cell that `nearest` has the least for, if any. And whether it leads there.
pub(super) fn spread<E, F: Into<Felt>>(
    from: Place,
    starts: &[Stand],
    (step, reach, looks): Reach,
    (left, ends, nearest): (impl Fn(Cell) -> f64, impl Fn(Cell, f64) -> bool, impl Fn(Cell, f64) -> Option<f64>),
    mut feel: impl FnMut(&[Move]) -> Result<Vec<Option<F>>, E>,
) -> Result<(Vec<Stand>, bool), E> {
    let mut nodes: HashMap<Cell, Node> = starts.iter().map(|(at, z)| (*at, (0.0, *z, None))).collect();
    let mut open: BinaryHeap<_> = starts.iter().map(|(at, _)| Reverse((left(*at) as u64, *at))).collect();
    let (mut done, mut end) = (HashSet::new(), None);
    while end.is_none() && done.len() < looks.0 {
        let mut some: Vec<Cell> = Vec::new();
        while let Some(Reverse((_, at))) = open.pop() {
            if !done.insert(at) {
                continue;
            }
            if ends(at, nodes[&at].1) {
                end = Some(at);
                break;
            }
            some.push(at);
            if some.len() == looks.1 {
                break;
            }
        }
        if end.is_some() || some.is_empty() {
            break;
        }
        let beside = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
        let to = |at: Cell| beside.map(|(dx, dy)| ((at, nodes[&at].1), (at.0 + dx, at.1 + dy)));
        let moves: Vec<Move> = some.iter().flat_map(|at| to(*at)).filter(|(_, to)| !done.contains(to) && place(from, step, *to, from.z).flat(from) < reach).collect();
        for (((at, z), to), high) in moves.iter().zip(feel(&moves)?) {
            let Some(Felt(high, times)) = high.map(Into::into) else { continue };
            let wide = f64::from(to.0 - at.0).hypot(f64::from(to.1 - at.1)) * step * times;
            let cost = nodes[at].0 + wide + (high - z).abs();
            if nodes.get(to).is_none_or(|old| cost < old.0 - 1.0) {
                nodes.insert(*to, (cost, high, Some(*at)));
                open.push(Reverse(((cost + left(*to)) as u64, *to)));
            }
        }
    }
    let best = || nodes.iter().filter_map(|(at, node)| Some((nearest(*at, node.1)?, *at))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at)| at);
    let mut at = end.or_else(best);
    let mut way = Vec::new();
    while let Some(cell) = at {
        way.push((cell, nodes[&cell].1));
        at = nodes[&cell].2;
    }
    way.reverse();
    Ok((way, end.is_some()))
}

/// The corners of a way from `from`: of the steps in one direction only the last is one.
pub(super) fn corners(from: Place, step: f64, way: &[Stand]) -> Vec<Place> {
    let goes = |i: usize| (way[i].0 .0 - way[i - 1].0 .0, way[i].0 .1 - way[i - 1].0 .1);
    (1..way.len()).filter(|i| i + 1 == way.len() || goes(*i) != goes(i + 1)).map(|i| place(from, step, way[i].0, way[i].1)).collect()
}

/// The way from `from` to within `near` of `goal`, by what `feel` tells of each of some steps. Where none leads there, the way to where
/// it comes nearest, when that is a good deal nearer; without one, nothing. And whether it leads there. Each step is so long, and
/// none is so far off as the other.
fn search<E, F: Into<Felt>>(from: Place, goal: Place, near: f64, (step, reach): (f64, f64), feel: impl FnMut(&[Move]) -> Result<Vec<Option<F>>, E>) -> Result<(Vec<Place>, bool), E> {
    let left = |at: Cell| place(from, step, at, 0.0).flat(goal);
    let off = |at: Cell, z: f64| left(at) + (z - goal.z).abs();
    let most = off((0, 0), from.z) - GAIN;
    let (way, there) =
        spread(from, &[((0, 0), from.z)], (step, reach, LOOKS), (left, |at, z| left(at) <= near && (z - goal.z).abs() < LEVEL, |at, z| Some(off(at, z)).filter(|off| *off < most)), feel)?;
    Ok((corners(from, step, &way), there))
}

/// The shortest way from `from` by these corners to the last of them, when it can also go straight between the `free` ones of them
/// (counted from `from`, which is the first).
fn taut(from: Place, corners: Vec<Place>, free: &[(usize, usize)]) -> Vec<Place> {
    let all: Vec<Place> = std::iter::once(from).chain(corners).collect();
    let mut best: Vec<(f64, usize)> = vec![(0.0, 0)];
    for b in 1..all.len() {
        let beside = std::iter::once(b - 1).chain(free.iter().filter(|(_, to)| *to == b).map(|(a, _)| *a)).filter(|a| *a < b);
        best.push(beside.map(|a| (best[a].0 + all[a].flat(all[b]), a)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, b - 1)));
    }
    let (mut way, mut at) = (Vec::new(), all.len() - 1);
    while at > 0 {
        way.push(all[at]);
        at = best[at].1;
    }
    way.reverse();
    way
}

/// The places from one to another, a step apart.
fn bits(from: Place, to: Place) -> Vec<Place> {
    let n = (from.flat(to) / STEP[0].0).ceil().max(1.0);
    let on = |from: f64, to: f64, i: f64| from + (to - from) * i / n;
    (0..=n as usize).map(|i| i as f64).map(|i| Place { x: on(from.x, to.x, i), y: on(from.y, to.y, i), z: on(from.z, to.z, i) }).collect()
}

/// Whether the character gets on from so high to so high within a step, with a hop at the most; not where no ground is known.
fn strides(from: f64, to: f64) -> bool {
    (-STRAIGHT.1..=STRAIGHT.0).contains(&(to - from))
}

/// What these lines and shapes drawn through the world meet.
fn drawn(bridge: &Bridge, asks: &[Ask]) -> Result<Vec<Value>, BridgeError> {
    if asks.is_empty() {
        return Ok(Vec::new());
    }
    bridge.ask(asks)
}

/// How high the character stands where each of these lines met the ground; nothing where there is none.
fn stood(met: &[Value]) -> Vec<Option<f64>> {
    met.iter().map(|v| Place::read(&v["OutHit"]["Location"]).filter(|_| v["return"].flag()).map(|at| at.z + RISE.2)).collect()
}

/// How high it stands after those of these steps that are not too high for it; nor, when it is to be able to go `back`, too deep.
fn taken(moves: &[Move], highs: &[Option<f64>], back: bool) -> Vec<Option<f64>> {
    let can = |z: f64, high: f64| high - z < RISE.0 && !(back && z - high >= RISE.0);
    moves.iter().zip(highs).map(|(((_, z), _), high)| high.filter(|high| can(*z, *high))).collect()
}

/// What is to be made of a step that leads up to so `high`, by whether somebody narrow and somebody wide bumps into something on it, asked
/// at a height so far `off`: nothing when that was too far off to tell.
fn fits(high: f64, off: f64, [narrow, wide]: [bool; 2]) -> Option<Option<Felt>> {
    match (narrow, wide) {
        (false, false) if off <= EVEN.0 => Some(Some(high.into())),
        _ if off > EVEN.1 => None,
        (true, _) => Some(None),
        (false, tight) => Some(Some(Felt(high, if tight { WIDE.1 } else { 1.0 }))),
    }
}

/// How far on in one direction the ground falls away, and how high one stands down there: by how high one stands at each of some places
/// that `far` on, from `high` on and down to about `low`; none where something rises before that, or where it is deeper than that.
fn over(high: f64, low: f64, far: &[f64], highs: &[Option<f64>]) -> Option<(f64, f64)> {
    let mut last = high;
    for (far, high) in far.iter().zip(highs) {
        // (Nothing is known of the ground where no line meets any: it may be a hole in the world.)
        let now = (*high)?;
        if now - last > RISE.0 {
            return None;
        }
        if last - now > FALLS.0 {
            return (now < low + FALLS.1).then_some((*far, now));
        }
        last = now;
    }
    None
}

/// What feels out the ground about the character with lines and shapes drawn through the world.
pub(super) struct Feeler<'a> {
    /// the way to the game
    pub bridge: &'a Bridge,
    /// the character, whom nothing that is felt is
    pub body: &'a str,
}

impl Feeler<'_> {
    /// Asks what is met from one place to another by a line, or by a shape.
    fn draw(&self, what: &str, a: Place, b: Place, shape: Value) -> Ask {
        let mut args = json!({ "WorldContextObject": self.body, "Start": a.vector(), "End": b.vector(), "ProfileName": SHAPE, "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true });
        if let (Some(args), Some(shape)) = (args.as_object_mut(), shape.as_object()) {
            args.extend(shape.clone());
        }
        Ask::call("default:KismetSystemLibrary", what, args)
    }

    /// Asks for the ground at a place, from a little above it to so far below.
    fn down(&self, at: Place, deep: f64) -> Ask {
        self.draw("LineTraceSingleByProfile", Place { z: at.z + 70.0, ..at }, Place { z: at.z - deep, ..at }, json!({}))
    }

    /// How high the character stands on the ground at each of these places, where there is any not so far below.
    pub fn stands(&self, at: &[Place], deep: f64) -> Result<Vec<Option<f64>>, BridgeError> {
        let met = drawn(self.bridge, &at.iter().map(|at| self.down(*at, deep)).collect::<Vec<_>>())?;
        Ok(stood(&met))
    }

    /// Whether nothing stands between two places at the height of somebody's eyes, but for what is right at the second: who is there.
    pub fn sees(&self, from: Place, to: &[Place]) -> Result<Vec<bool>, BridgeError> {
        self.clear(from.z, &to.iter().map(|to| (from, *to)).collect::<Vec<_>>())
    }

    /// Whether the same is so from each of these places to one. (Somebody stands there, as like as not: a line that began at it would
    /// begin within them, and get nowhere.)
    pub fn seen(&self, from: &[Place], to: Place) -> Result<Vec<bool>, BridgeError> {
        self.clear(to.z, &from.iter().map(|from| (*from, to)).collect::<Vec<_>>())
    }

    /// The same of each of these lines, for somebody who stands so high.
    fn clear(&self, high: f64, lines: &[(Place, Place)]) -> Result<Vec<bool>, BridgeError> {
        let z = high + EYES.0;
        let met = drawn(self.bridge, &lines.iter().map(|(from, to)| self.draw("LineTraceSingleByProfile", Place { z, ..*from }, Place { z, ..*to }, json!({}))).collect::<Vec<_>>())?;
        let clear = |((_, to), v): (&(Place, Place), &Value)| !v["return"].flag() || Place::read(&v["OutHit"]["Location"]).is_some_and(|at| at.flat(*to) < EYES.1);
        Ok(lines.iter().zip(&met).map(clear).collect())
    }

    /// How high the character stands after each of some steps of this length, counted from `from`; nothing for those it cannot take, or,
    /// when it has to be able to go `back` as well, for those it cannot take back. So `wide` it must be free to either side, but for where
    /// the character stands: that may be at a wall.
    pub fn feel(&self, from: Place, step: f64, moves: &[Move], (back, wide): (bool, f64)) -> Result<Vec<Option<f64>>, BridgeError> {
        let mut highs = self.highs(from, step, moves, back)?;
        self.fit(from, step, moves, &mut highs, wide)?;
        Ok(highs)
    }

    /// Takes away those of these steps, each with how high the character is after it, on which somebody so `wide` bumps into something.
    pub fn fit(&self, from: Place, step: f64, moves: &[Move], highs: &mut [Option<f64>], wide: f64) -> Result<(), BridgeError> {
        let met = drawn(self.bridge, &self.bumps(from, step, moves, highs, wide))?;
        for (high, v) in highs.iter_mut().filter(|high| high.is_some()).zip(met) {
            high.take_if(|_| v["return"].flag());
        }
        Ok(())
    }

    /// The same of steps on a way out, with the more for those it just fits through. (All of it is asked at once, as if the ground were
    /// level, and once more only of steps where it is not: each time takes as long as the game does to draw a picture, however much is
    /// asked, and the character stands there meanwhile.)
    fn weighed(&self, from: Place, step: f64, moves: &[Move]) -> Result<Vec<Option<Felt>>, BridgeError> {
        let level: Vec<Option<f64>> = moves.iter().map(|((_, z), _)| Some(*z)).collect();
        let mut asks = self.grounds(from, step, moves);
        for wide in [BODY.0, WIDE.0] {
            asks.extend(self.bumps(from, step, moves, &level, wide));
        }
        let met = drawn(self.bridge, &asks)?;
        let (ground, met) = met.split_at(moves.len().min(met.len()));
        let mut highs = taken(moves, &stood(ground), false);
        let hits = |i: usize| [i, i + moves.len()].map(|i| met.get(i).is_none_or(|v| v["return"].flag()));
        let mut felt: Vec<Option<Felt>> = Vec::with_capacity(moves.len());
        for (i, ((_, z), _)) in moves.iter().enumerate() {
            let told = highs[i].and_then(|high| fits(high, (high - z).abs(), hits(i)));
            // (What is told of it here is not asked again.)
            highs[i].take_if(|_| told.is_some());
            felt.push(told.unwrap_or(None));
        }
        let again: Vec<Ask> = [BODY.0, WIDE.0].iter().flat_map(|wide| self.bumps(from, step, moves, &highs, *wide)).collect();
        let met = drawn(self.bridge, &again)?;
        let asked: Vec<(usize, f64)> = highs.iter().enumerate().filter_map(|(i, high)| Some((i, (*high)?))).collect();
        for ((i, high), (narrow, wide)) in asked.iter().zip(met.iter().zip(met.iter().skip(asked.len()))) {
            felt[*i] = fits(*high, 0.0, [narrow, wide].map(|v| v["return"].flag())).unwrap_or(None);
        }
        Ok(felt)
    }

    /// Asks for the ground where each of these steps leads.
    fn grounds(&self, from: Place, step: f64, moves: &[Move]) -> Vec<Ask> {
        moves.iter().map(|((_, z), to)| self.down(place(from, step, *to, *z), RISE.1 + RISE.2)).collect()
    }

    /// How high the character stands after each of these steps by the ground alone, as [`Feeler::feel`] tells it.
    fn highs(&self, from: Place, step: f64, moves: &[Move], back: bool) -> Result<Vec<Option<f64>>, BridgeError> {
        Ok(taken(moves, &stood(&drawn(self.bridge, &self.grounds(from, step, moves))?), back))
    }

    /// Asks what somebody so wide bumps into on each of these steps that the ground allows.
    fn bumps(&self, from: Place, step: f64, moves: &[Move], highs: &[Option<f64>], wide: f64) -> Vec<Ask> {
        // (Held as high as the higher end: down a step it goes over the edge first.)
        let through = |(((at, z), to), high): (&Move, &Option<f64>)| {
            let z = z.max((*high)?) + BODY.2;
            let wide = if f64::from(at.0.abs().max(at.1.abs())) * step < WIDE.0 { BODY.0 } else { wide };
            Some(self.draw("CapsuleTraceSingleByProfile", place(from, step, *at, z), place(from, step, *to, z), json!({ "Radius": wide, "HalfHeight": BODY.1.max(wide) })))
        };
        moves.iter().zip(highs).filter_map(through).collect()
    }

    /// The nearest edge about the character at `from` over which it gets down to the ground thereabouts of `to`, as the place where it
    /// lands: straight towards it there is level ground, and nothing in the way; none within reach when there is none.
    pub fn edge(&self, from: Place, to: Place) -> Result<Option<Place>, BridgeError> {
        let yaws: Vec<f64> = EDGE.0.iter().map(|turn| from.yaw(to) + turn).collect();
        let at = |yaw: f64, far: f64| {
            let (sin, cos) = yaw.to_radians().sin_cos();
            Place { x: from.x + cos * far, y: from.y + sin * far, z: from.z }
        };
        let fars: Vec<f64> = (1..=EDGE.2).map(|i| f64::from(i) * EDGE.1).collect();
        let highs = self.stands(&yaws.iter().flat_map(|yaw| fars.iter().map(|far| at(*yaw, *far))).collect::<Vec<_>>(), from.z - to.z + DEEPER)?;
        let falls: Vec<Option<(f64, f64)>> = highs.chunks(fars.len()).map(|highs| over(from.z, to.z, &fars, highs)).collect();
        // (Held a little higher than it stands: what it steps over on the way is none.)
        let through = |(yaw, fall): (&f64, &Option<(f64, f64)>)| {
            let (far, _) = (*fall)?;
            let (start, end) = (Place { z: from.z + BODY.2 * 3.0, ..from }, Place { z: from.z + BODY.2 * 3.0, ..at(*yaw, far) });
            Some(self.draw("CapsuleTraceSingleByProfile", start, end, json!({ "Radius": BODY.0, "HalfHeight": BODY.1 })))
        };
        let mut met = drawn(self.bridge, &yaws.iter().zip(&falls).filter_map(through).collect::<Vec<_>>())?.into_iter();
        let open: Vec<(f64, Place)> = (yaws.iter().zip(&falls).zip(EDGE.0))
            .filter_map(|((yaw, fall), turn)| Some((*yaw, (*fall)?, turn)))
            .filter(|_| met.next().is_some_and(|v| !v["return"].flag()))
            .map(|(yaw, (far, low), turn)| (far + turn.abs() * EDGE.3, Place { z: low, ..at(yaw, far) }))
            .collect();
        Ok(open.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, at)| at))
    }

    /// What stands in the way straight on from `from` to each of these places, on foot, and where: nothing when it gets there.
    pub fn met(&self, from: Place, to: &[Place]) -> Result<Vec<Option<Place>>, BridgeError> {
        let mut lines: Vec<Vec<Place>> = to.iter().map(|to| bits(from, *to)).collect();
        let down = |at: &Place| self.draw("LineTraceSingleByProfile", Place { z: at.z + STRAIGHT.2, ..*at }, Place { z: at.z - STRAIGHT.3, ..*at }, json!({}));
        let highs = stood(&drawn(self.bridge, &lines.iter().flat_map(|line| &line[1..]).map(down).collect::<Vec<_>>())?);
        let mut highs = highs.into_iter();
        for line in &mut lines {
            line.iter_mut().skip(1).zip(highs.by_ref()).for_each(|(at, high)| at.z = high.unwrap_or(f64::MIN));
        }
        let met = drawn(self.bridge, &lines.iter().flat_map(|line| line.windows(2)).map(|two| self.body(two, BODY.0)).collect::<Vec<_>>())?;
        let mut met = met.iter().map(|v| v["return"].flag());
        let barred = |line: &Vec<Place>| {
            let hits: Vec<bool> = met.by_ref().take(line.len() - 1).collect();
            line.windows(2).zip(hits).find(|(two, hit)| *hit || !strides(two[0].z, two[1].z)).map(|(two, _)| Place { z: from.z, ..two[1] })
        };
        Ok(lines.iter().map(barred).collect())
    }

    /// Asks what somebody so wide bumps into from the first of two places to the second, at the height of the higher one.
    fn body(&self, two: &[Place], wide: f64) -> Ask {
        let z = two[0].z.max(two[1].z) + BODY.2;
        self.draw("CapsuleTraceSingleByProfile", Place { z, ..two[0] }, Place { z, ..two[1] }, json!({ "Radius": wide, "HalfHeight": BODY.1.max(wide) }))
    }

    /// The way from `from` by these corners without those it can walk past, so `wide` to either side: found in steps of eight directions
    /// it is full of them.
    pub fn pulled(&self, from: Place, corners: Vec<Place>, wide: f64) -> Result<Vec<Place>, BridgeError> {
        let all: Vec<Place> = std::iter::once(from).chain(corners.iter().copied()).collect();
        let pairs: Vec<(usize, usize)> = (0..all.len()).flat_map(|a| (a + 2..all.len().min(a + TAUT.0)).map(move |b| (a, b))).collect();
        let mut lines: Vec<((usize, usize), Vec<Place>)> = pairs.into_iter().map(|(a, b)| ((a, b), bits(all[a], all[b]))).collect();
        let mut met = self.stands(&lines.iter().flat_map(|(_, bits)| bits[1..].iter().copied()).collect::<Vec<_>>(), RISE.1 + RISE.2)?.into_iter();
        lines.retain_mut(|(_, bits)| {
            let felt: Vec<Option<f64>> = met.by_ref().take(bits.len() - 1).collect();
            bits.iter_mut().skip(1).zip(&felt).for_each(|(bit, high)| bit.z = high.unwrap_or(f64::MIN));
            bits.windows(2).all(|two| (two[1].z - two[0].z).abs() < RISE.0)
        });
        let mut met = drawn(self.bridge, &lines.iter().flat_map(|(_, bits)| bits.windows(2)).map(|two| self.body(two, wide + TAUT.1)).collect::<Vec<_>>())?.into_iter();
        lines.retain(|(_, bits)| met.by_ref().take(bits.len() - 1).filter(|v| v["return"].flag()).count() == 0);
        Ok(taut(from, corners, &lines.into_iter().map(|(pair, _)| pair).collect::<Vec<_>>()))
    }
}

/// The corners of the way through what stands close by, from `from` to within `near` of `goal`, or to where it comes nearest;
/// none when there is none. One with room to spare is taken before one that it just fits through.
pub fn way(bridge: &Bridge, body: &str, from: Place, goal: Place, near: f64) -> Result<Vec<Place>, BridgeError> {
    let feeler = Feeler { bridge, body };
    let mut looked: HashSet<Cell> = HashSet::new();
    let (coarse, there) = search(from, goal, near, STEP[0], |moves| {
        looked.extend(moves.iter().map(|((at, _), _)| *at));
        feeler.weighed(from, STEP[0].0, moves)
    })?;
    // (A closer look is for what shuts it in. Out in the open there is more of the same to be found.)
    if there || from.flat(goal) > STEP[1].1 * 0.8 || looked.len() + LOOKS.1 > LOOKS.0 {
        return feeler.pulled(from, coarse, WIDE.0);
    }
    let (fine, there) = search(from, goal, near, STEP[1], |moves| feeler.feel(from, STEP[1].0, moves, (false, BODY.0)))?;
    feeler.pulled(from, if there { fine } else { coarse }, BODY.0)
}

impl Walker {
    /// Whether a wall is between the character and somebody close by: near as they are it is not with them, and has to find the door.
    /// A way in is looked for at once.
    pub fn walled_off(&mut self, bridge: &Bridge, me: &Me, from: Place) -> Result<bool, BridgeError> {
        let off = !Feeler { bridge, body: &me.body }.sees(me.at, &[from])?.first().copied().unwrap_or(true);
        if off && self.lane.is_empty() && !me.falling && !me.climbing && self.goal.is_some() {
            self.look_close(bridge, me, from, Instant::now())?;
        }
        Ok(off)
    }

    /// Looks for a way through what stands close by, towards `goal`, or else for the way in to that; whether there is one. It is followed
    /// from the next step on.
    pub(super) fn look_close(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<bool, BridgeError> {
        if self.lanes >= LANES.0 || me.swimming || me.falling {
            return Ok(false);
        }
        // (A house has its door on the other side, as like as not.)
        Ok(self.feel_out(bridge, me, goal, now)? || self.look_for_door(bridge, me, now)?)
    }

    /// Looks for a way through what stands close by, towards `goal`; whether there is one.
    pub(super) fn feel_out(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<bool, BridgeError> {
        if self.lanes >= LANES.0 || me.swimming || me.falling {
            return Ok(false);
        }
        self.lanes += 1;
        bridge.input(&KEYS.into_iter().chain(["LeftShift"]).map(Input::Release).collect::<Vec<_>>())?;
        // (Where it is going stands something itself, as like as not: it is there where it may stop, and not in the middle of that. Looked
        // for in vain that takes some seconds, in which it stands.)
        let near = if self.goal.is_some_and(|end| end.far(goal) < 1.0) { (self.within * LANES.5).clamp(LANES.1, LANES.6) } else { LANES.1 };
        self.lane = way(bridge, &me.body, me.at, goal, near)?;
        (self.laned, self.leaves) = (None, None);
        let found = self.lane.last().map(|end| (self.lane.len(), length(me.at, &self.lane, *end) / 100.0, end.far(goal) / 100.0));
        match found {
            Some((corners, long, short)) => log_debug!(LOG, "through what stands close by: {corners} corners, {long:.0} m, to {short:.0} m from there, looked for in {} ms", now.elapsed().as_millis()),
            None => log_debug!(LOG, "no way through what stands close by, {:.0} m from there, looked for in {} ms", me.at.far(goal) / 100.0, now.elapsed().as_millis()),
        }
        if found.is_some() {
            (self.hop, self.out, self.stage, self.nearest, self.planned, self.moved) = (None, None, None, None, None, Some((me.at, now)));
            self.way.clear();
        }
        Ok(found.is_some())
    }

    /// Goes on along the way through what stands close by, corner by corner; whether there is any of it left.
    pub(super) fn follow(&mut self, bridge: &Bridge, me: &Me, now: Instant) -> Result<bool, BridgeError> {
        let mut from = *self.leaves.get_or_insert(me.at);
        while let Some(next) = self.lane.first().copied().filter(|next| round(from, me.at, *next, self.lane.get(1).copied())) {
            log_debug!(LOG, "round the corner at {:.0} {:.0}", next.x, next.y);
            self.lane.remove(0);
            (self.leaves, from) = (Some(next), next);
            self.laned = None;
        }
        let Some(next) = self.lane.first().copied() else {
            (self.lost, self.nearest, self.planned) = (0, None, None);
            return Ok(false);
        };
        let left = me.at.flat(next);
        let (nearest, since) = *self.laned.get_or_insert((left, now));
        if left < nearest - 20.0 {
            self.laned = Some((left, now));
        } else if now - since > LANES.3 {
            // (That is not held against the place: the only way out may lead by there.)
            let met = feel::veer(bridge, me, me.at.yaw(next), left, 0.0)?;
            log_debug!(LOG, "not round the corner at {:.0} {:.0}: {left:.0} cm short at {:.0} {:.0} {:.0}, {met:.0} degrees to get by", next.x, next.y, me.at.x, me.at.y, me.at.z);
            (self.lane, self.laned, self.nearest, self.planned) = (Vec::new(), None, None, None);
            return Ok(false);
        }
        // (Exactly along it: no further with each step than to the corner, and a hop only where the next step is a high one: beside
        // a wall it would take hold of that.)
        let yaw = me.at.yaw(next);
        let mut inputs = steer(yaw, ((left / PACE * 1000.0) as u64).clamp(90, HOLD));
        let ahead = along(me.at, &self.lane, self.lane.last().copied().unwrap_or(next), GAZE);
        inputs.push(Input::Look([if me.at.flat(ahead) < GAZE / 3.0 { yaw } else { feel::gaze(yaw, me.at.yaw(ahead), &mut self.leans) }, PITCH]));
        self.tired = me.stamina < if self.tired { BREATH.1 } else { BREATH.0 };
        inputs.push(if left > RUN && !self.tired { Input::Hold("LeftShift", 300) } else { Input::Release("LeftShift") });
        if next.z - me.at.z > 40.0 && left < 120.0 {
            inputs.push(Input::Tap("SpaceBar"));
        }
        bridge.input(&inputs)?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The corners of the way from the middle of a room to a place beyond its wall, where only some steps are free.
    fn out(goal: Place, free: impl Fn(Cell) -> bool) -> Vec<Place> {
        search(Place::default(), goal, 100.0, STEP[0], |moves| Ok::<_, ()>(moves.iter().map(|(_, to)| free(*to).then_some(0.0)).collect())).unwrap().0
    }

    #[test]
    fn it_leaves_a_house_by_its_door() {
        // (A room eleven steps wide each way, with a door in the wall that is away from the goal.)
        let wall = |c: Cell| c.0.abs().max(c.1.abs()) == 5;
        let goal = Place { x: 900.0, y: 0.0, z: 0.0 };
        let way = out(goal, |c| !wall(c) || c == (-5, 0));
        assert!(way.iter().any(|at| at.x < -STEP[0].0 * 4.0), "by the door: {way:?}");
        assert!(way.last().unwrap().flat(goal) <= 100.0 && way.len() < 12, "{way:?}");
        assert!(out(goal, |c| !wall(c)).len() <= 1, "without a door no further than the wall");
    }

    #[test]
    fn straight_on_it_goes_step_by_step() {
        let all = bits(Place::default(), Place { x: 300.0, y: 0.0, z: 50.0 });
        assert_eq!((all.len(), all[0], all[5]), (6, Place::default(), Place { x: 300.0, y: 0.0, z: 50.0 }));
        assert!(strides(0.0, 80.0) && strides(0.0, -300.0) && !strides(0.0, 200.0) && !strides(0.0, -900.0) && !strides(0.0, f64::MIN) && !strides(f64::MIN, 0.0));
    }

    #[test]
    fn the_edge_is_where_the_ground_falls_away() {
        let far = [90.0, 180.0, 270.0, 360.0];
        let some = |highs: [f64; 4]| highs.map(Some);
        assert_eq!(over(2000.0, 0.0, &far, &some([2010.0, 1960.0, -50.0, -60.0])), Some((270.0, -50.0)));
        assert_eq!(over(2000.0, 0.0, &far, &some([2010.0, 2200.0, -50.0, -60.0])), None, "a wall stands before it");
        assert_eq!(over(2000.0, 0.0, &far, &some([1900.0, 1800.0, 1700.0, 1600.0])), None, "a slope is none");
        assert_eq!(over(2000.0, 0.0, &far, &some([2000.0, 1500.0, 0.0, 0.0])), None, "only down to a ledge half-way");
        assert_eq!(over(2000.0, 0.0, &far, &[Some(2000.0), None, Some(0.0), Some(0.0)]), None, "nothing is known of the ground there");
    }

    #[test]
    fn corners_it_can_walk_past_are_left_out() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let stairs = vec![at(70.0, 0.0), at(140.0, 70.0), at(210.0, 70.0), at(280.0, 140.0)];
        assert_eq!(taut(at(0.0, 0.0), stairs.clone(), &[]), stairs);
        assert_eq!(taut(at(0.0, 0.0), stairs.clone(), &[(0, 2), (0, 4), (1, 3)]), vec![at(280.0, 140.0)]);
        assert_eq!(taut(at(0.0, 0.0), stairs.clone(), &[(1, 4)]), vec![at(70.0, 0.0), at(280.0, 140.0)], "the first one stands before something");
        assert!(taut(at(0.0, 0.0), Vec::new(), &[]).is_empty());
    }

    #[test]
    fn a_corner_it_ran_past_is_behind_it() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        let (corner, after) = (at(500.0, 0.0), Some(at(500.0, 900.0)));
        let round = |at: Place, after: Option<Place>| round(Place::default(), at, corner, after);
        assert!(round(at(460.0, 0.0), after), "there");
        assert!(round(at(600.0, 90.0), after) && round(at(650.0, 0.0), None), "past it");
        assert!(!round(at(380.0, 0.0), after), "not yet: what it goes round still stands there");
        assert!(!round(at(380.0, 0.0), Some(at(430.0, 560.0))), "nor when the next one is the nearer from there");
        assert!(!round(at(900.0, 300.0), after), "far past it");
    }

    #[test]
    fn a_way_to_what_is_far_off_leads_as_near_as_it_can_feel() {
        let way = out(Place { x: 90_000.0, y: 0.0, z: 0.0 }, |_| true);
        assert!(way.len() == 1 && way[0].x > 1500.0, "straight there: {way:?}");
    }

    #[test]
    fn what_is_felt_on_the_level_tells_of_steps_that_are_about_level() {
        let told = |off: f64, hits: [bool; 2]| fits(5.0, off, hits).map(|felt| felt.map(|Felt(_, times)| times));
        assert_eq!((told(25.0, [false, false]), told(5.0, [false, true])), (Some(Some(1.0)), Some(Some(WIDE.1))), "free, and free but for a shoulder");
        assert_eq!(told(5.0, [true, true]), Some(None), "something is in the way");
        assert_eq!((told(25.0, [true, true]), told(25.0, [false, true]), told(50.0, [false, false])), (None, None, None), "it may have been the ground: asked again");
    }

    #[test]
    fn a_way_with_room_is_taken_before_a_shorter_one_without() {
        // (A wall across the way with two gaps in it: one straight ahead that is just wide enough, and one further on with room.)
        let feel = |moves: &[Move]| {
            let through = |(_, to): &Move| match to {
                (3, 0) => Some(Felt(90.0, WIDE.1)),
                (3, y) if !(2..=4).contains(y) => None,
                _ => Some(Felt(90.0, 1.0)),
            };
            Ok::<_, ()>(moves.iter().map(through).collect())
        };
        let from = Place { z: 90.0, ..Place::default() };
        let passes = |goal: Cell| {
            let near = |at: Cell| place(from, 70.0, at, 0.0).flat(place(from, 70.0, goal, 0.0));
            let (way, there) = spread(from, &[((0, 0), 90.0)], (70.0, 2200.0, LOOKS), (near, |at, _| at == goal, |_, _| None), feel).unwrap();
            assert!(there);
            way.iter().find(|(at, _)| at.0 == 3).unwrap().0
        };
        assert!((2..=4).contains(&passes((6, 3)).1), "a step aside is worth it");
        assert_eq!(passes((4, -2)), (3, 0), "a long way round is not");
    }
}
