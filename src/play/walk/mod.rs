//! Walking, as a player does: along the way the game's own navigation finds, by holding the keys to run towards where
//! the character looks. The way is found anew every few moments, so that a character that slipped off it goes on from
//! where it is. From where no way leads on (a ledge, the top of a rock) it hops to the nearest ground from which one
//! does; where there is none it gives up at once, rather than run against a cliff. One that does not get ahead jumps and
//! steps aside; one that moves but gets no nearer breaks out in one direction after another; when none of that helps it
//! gives up too. A wall it gets hold of is climbed when there is ground above that its breath lasts to and that brings it
//! on; it lets go of any other, and does not jump at that one again.
//!
//! The navigation knows only the ground about the character, and only what can be walked. Where no way of its leads to a
//! goal the character goes by the lie of the [`land`], up walls, down ledges and through water.

mod air;
pub mod feel;
mod ladder;
pub mod land;
mod near;
mod shore;
mod wall;

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::senses::Me;
use super::wilds::lairs::ROAMS;
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;
use air::BRINK;
use ladder::Next;
use land::{Draught, How, Land, Leg, MIDDLE};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.walk");

/// The engine's navigation.
const NAVIGATION: &str = "default:NavigationSystemV1";
/// How long each order holds unless it is renewed.
const HOLD: u64 = 900;
/// How often the way is found anew.
const PLAN: Duration = Duration::from_millis(2500);
/// How far a goal must have moved for the way there to be looked for anew: at the least, and as a share of what is left to it.
const ELSEWHERE: (f64, f64) = (200.0, 0.4);
/// How far on along its way the place is that it feels for a way to when something holds it up.
const CLOSE: f64 = 1400.0;
/// How near a corner of the way counts as reached, and within how far of it one that was run past does.
const CORNER: (f64, f64) = (110.0, 260.0);
/// How far from the goal the character still runs.
const RUN: f64 = 450.0;
/// How fast it walks, in centimetres a second.
pub const PACE: f64 = 350.0;
/// The stamina under which it stops running, and over which it runs again (with none left it is slowed for long).
const BREATH: (f64, f64) = (0.12, 0.5);
/// The same when it runs for its life.
const LAST: (f64, f64) = (0.03, 0.1);
/// How far it must have got to count as moving, and in what time.
const MOVED: (f64, Duration) = (60.0, Duration::from_millis(700));
/// How much nearer it must have come to count as getting ahead, and in what time.
const NEARER: (f64, Duration) = (150.0, Duration::from_millis(3500));
/// The directions it breaks out in, from straight towards the goal, in degrees; after the last it gives up.
const OUT: [f64; 4] = [0.0, 75.0, -75.0, 180.0];
/// How long it keeps to each of them.
const OUTWARD: Duration = Duration::from_millis(1500);
/// How far off a way is known to its end.
const KNOWN: f64 = 8000.0;
/// How far off ground that is known may still have no way to it only because what lies between is not (the game knows the
/// ground about the camp wherever the character is).
const ISLAND: f64 = 15000.0;
/// How far from its goal a way may end, along the ground and in height.
const SHORT: (f64, f64) = (300.0, 300.0);
/// How far about the character it looks for the next stage of a way too long to be known, and in how many directions.
const STAGES: ([f64; 4], u32) = ([15000.0, 11000.0, 7500.0, 4500.0], 20);
/// What a metre of the way to a stage counts against one that is left from there: a detour pays when it brings it on.
const DETOUR: f64 = 0.35;
/// How many ways up are looked for to somebody right over the character.
const BENEATH: u32 = 3;
/// How near the end of a stretch over land counts as there: on the way, and where a wall or a ledge comes next.
const STAGE: (f64, f64) = (700.0, 150.0);
/// How far ahead a stretch over land leads at the most.
const STRETCH: f64 = 4500.0;
/// How much longer than what lies ahead a way may be to lead there more or less straight, and how far on it must bring it.
const STRAIGHTLY: (f64, f64) = (1.15, 200.0);
/// The same for a way round.
const ROUND: (f64, f64) = (1.6, 500.0);
/// How much longer than one found anew the way may be that it is on already, for it to stay on that.
const STAYS: f64 = 1.3;
/// See [`STRAIGHTLY`].
const AHEAD: f64 = 900.0;
/// How near to each other places where it got stuck count as the same one, how far about one it keeps away at the most, and
/// how long it remembers them.
const AGAIN: (f64, f64, Duration) = (2000.0, 2500.0, Duration::from_secs(900));
/// How far it goes straight on over ground the navigation does not know, and how near the end of that counts as there.
const BLIND: (f64, f64) = (1200.0, 300.0);
/// How far off its way over land it may get, and how near a place of it counts as reached.
const ASTRAY: (f64, f64) = (2500.0, 400.0);
/// How many ways over land it looks for on a walk, and one more for each so many centimetres to go.
const ROUTES: (u32, f64) = (10, 3000.0);
/// From how far before a wall it saves its breath for it.
const SAVES: f64 = 2500.0;
/// How far about people who shoot it goes.
pub const SHUN: f64 = 2800.0;
/// How far above it the next place of its way is when it has fallen off it, at the least, and for how far off that is.
const FELL: (f64, f64) = (350.0, 1.2);
/// How near the place before a wall or a ledge is near enough when it gets no nearer.
const EDGE: f64 = 600.0;
/// How far ahead the way has to lead about straight on for the character to be left running unseeing for a second, and how much
/// shorter the straight line there may be; and how steep it may be, as the height by the way.
const BENDS: (f64, f64, f64) = (600.0, 40.0, 0.4);
/// How far beyond a corner that is near it still looks out for what stands in the way.
const LONG: f64 = 200.0;
/// How near a goal is for going straight at it without a way.
const STRAIGHT: f64 = 600.0;
/// How much nearer a way must come that does not lead all the way.
const GAIN: f64 = 2000.0;
/// How far about the character it looks for ground from which a way leads on, and in how many directions.
const ABOUT: ([f64; 8], u32) = ([300.0, 600.0, 900.0, 1300.0, 1800.0, 2500.0, 3500.0, 5000.0], 16);
/// How deep it drops at the most, and how many metres on the ground one metre up is worth (it may have to climb).
const DROP: (f64, f64) = (1300.0, 5.0);
/// How near the ground it hops to counts as reached, how long a hop may take, and how many there are on one walk.
const HOP: (f64, Duration, u32) = (130.0, Duration::from_secs(8), 4);
/// How far about a place the ground is looked for (along the ground and in height): first where it is, then about it
/// (what is built or stands there takes the ground away under it).
const GROUND: [(f64, f64); 2] = [(60.0, 250.0), (350.0, 400.0)];
/// How high it climbs with all its breath, in centimetres (by the game's rules 12 m, and some of it goes on the jump).
const BREATHS: f64 = 1000.0;
/// How low a wall is that is climbed even when the goal lies no higher.
const LOW: f64 = 350.0;
/// How near along the ground to a place up a wall the character is at its foot, and until how far off it still is; and how long
/// after it got there, and after each jump, it jumps to take hold.
const FOOT: (f64, f64, Duration) = (350.0, 600.0, Duration::from_millis(500));
/// How far below the top a climb ends that failed, and how much of the height it has got by then at the most.
const UP: (f64, f64) = (150.0, 0.5);
/// How long after it swam it climbs whatever it gets hold of: a bank; and how long it may hang on without getting higher.
const WET: (Duration, Duration) = (Duration::from_secs(4), Duration::from_millis(1500));
/// How long it is in the air for that to count as a flight, how high above the ground it may let itself fall, how near the
/// place where it means to land is near enough, how long it may take to get up on a draught of air, and how fast it is over the
/// ground on the glider, in centimetres a second.
const SOARS: (Duration, f64, f64, Duration, f64) = (Duration::from_millis(1500), 900.0, 300.0, Duration::from_secs(8), 900.0);
/// How long it may take to get its breath back before a wall, and up it.
const WAITS: Duration = Duration::from_secs(20);
/// How near a wall it let go of it does not jump again, and for how long.
const WALLED: (f64, Duration) = (350.0, Duration::from_secs(25));
/// How much longer a way found anew must be for it to count as another way, and how often on a walk that may be.
const OTHER: (f64, u32) = (800.0, 5);
/// The keys of the walk, each with the way it leads from where the view looks, in degrees.
const KEYS: [&str; 4] = ["W", "D", "S", "A"];
/// How far down it looks while walking, in degrees.
const PITCH: f64 = -8.0;
/// How far ahead on its way it looks.
const GAZE: f64 = 700.0;

/// How a walk goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// on the way
    Walking,
    /// near enough
    There,
    /// it cannot be got to from here
    Stuck,
}

/// A way the game's navigation finds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Way {
    /// its corners (none when there is no way)
    pub corners: Vec<Place>,
    /// how long it is
    pub length: f64,
    /// whether it leads all the way
    pub whole: bool,
    /// whether the ground at its goal is known: then a way that ends short of it is all there is
    pub known: bool,
}

/// A wall the character has hold of.
#[derive(Debug, Clone, Copy)]
struct Wall {
    /// where it got hold of it
    foot: Place,
    /// how high it has come, and when
    top: (f64, Instant),
    /// which way it looked
    yaw: f64,
    /// whether it is climbed
    climbs: bool,
}

/// Whether a wall is climbed: with ground so far above (none when none is known), this much breath, whether it `must` get
/// up there, and how much higher than the character its goal lies.
fn worth(up: Option<f64>, breath: f64, must: bool, rise: f64) -> bool {
    up.map_or(must, |up| up < breath * BREATHS && (must || up < LOW || rise > up / 2.0))
}

/// A walk to one place after another.
#[derive(Debug, Default)]
pub struct Walker {
    /// where to
    goal: Option<Place>,
    /// the corners still ahead
    way: Vec<Place>,
    /// when the way was found
    planned: Option<Instant>,
    /// where the character last moved on, and when
    moved: Option<(Place, Instant)>,
    /// how often it stood still since it last moved on
    still: u32,
    /// how near it has come, and when
    nearest: Option<(f64, Instant)>,
    /// the ground it hops to, where no way leads, and until when
    hop: Option<(Place, Instant)>,
    /// how often it hopped
    hops: u32,
    /// the way it breaks out (a yaw), and until when
    out: Option<(f64, Instant)>,
    /// how often it broke out
    outs: usize,
    /// how often no way was found
    lost: u32,
    /// whether it did not get straight on over ground the navigation has no way across: then a way round will do
    round: bool,
    /// the corners still ahead of a way through what stands close by, which it follows before all else
    lane: Vec<Place>,
    /// how near it has come to the next of them, and when
    laned: Option<(f64, Instant)>,
    /// how often it looked for such a way
    lanes: u32,
    /// the way it faces the wall it is at the foot of, and when it last jumped to take hold of it
    faces: Option<(f64, Instant)>,
    /// whether the place it hops to is up a wall
    rises: bool,
    /// the draught of air that takes it to the place it hops to
    draught: Option<Draught>,
    /// since when it is in the air, from how high up, and how high it was last
    air: Option<(Instant, Place, f64)>,
    /// how far it turns aside from its way for what stands in it, in degrees
    veers: f64,
    /// the ground below a ledge it means to drop to, and where and when it set off for it
    edge: Option<(Place, Place, Instant)>,
    /// the ground beside the roof over its goal it steps down to, and until when; and how often it has
    off: Option<(Place, Instant)>,
    /// see [`Walker::off`]
    offs: u32,
    /// how many steps of 45 degrees it looks aside from where it runs
    leans: f64,
    /// whether it is out of breath
    tired: bool,
    /// the end of the stage it is on, on the way to a goal beyond the known ground
    stage: Option<Place>,
    /// how near that is there
    near: f64,
    /// what is left of the way over land
    legs: Vec<Leg>,
    /// how often it looked for one
    routes: u32,
    /// where it got stuck, and when
    spoilt: Vec<(Place, Instant)>,
    /// what it keeps well away from: where people stand who shoot
    pub shun: Vec<Place>,
    /// the bank it is getting out of the water at
    shore: Option<shore::Shore>,
    /// when it did not get out at one
    swam: Option<Instant>,
    /// and around which lairs its ways over land lead
    pub lairs: Vec<Place>,
    /// where it got stuck again and again, and how often
    pub hard: Vec<(Place, i64)>,
    /// where it got stuck since that was last asked for
    pub stuck: Vec<Place>,
    /// whether it runs for its life, and saves no breath
    pub dash: bool,
    /// the ground it has felt out
    land: Land,
    /// the breath it saves for the wall that comes next
    saves: Option<f64>,
    /// the breath it waits for before it gets hold of a wall again
    waits: Option<f64>,
    /// whether it stands to get its breath back
    rests: bool,
    /// the wall it has hold of
    wall: Option<Wall>,
    /// where it let go of a wall, and when
    walls: Vec<(Place, Instant)>,
    /// when it last swam
    wet: Option<Instant>,
    /// how often the way turned out to be another, longer one
    others: u32,
    /// where a climb failed, and when
    slips: Vec<(Place, Instant)>,
    /// the ladder to where it is going
    rungs: Option<ladder::Rungs>,
}

/// Whether a place is so far above `at` that nobody walks there.
fn below(at: Place, to: Place) -> bool {
    to.z - at.z > FELL.0.max(at.flat(to) * FELL.1)
}

/// Whether a climb from `foot` that ended at `at` has failed to lead up `to` where it was meant to.
fn fails(foot: Place, at: Place, to: Place) -> bool {
    to.z - at.z > UP.0 && at.z - foot.z < (to.z - foot.z) * UP.1
}

/// How far about each place where it got stuck it keeps away: the further, the more often it got stuck there, such that after
/// a few times at the foot of a cliff it goes about the whole of it instead of trying a step further along.
fn keeps_off(spoilt: &[(Place, Instant)]) -> Vec<(Place, f64)> {
    let times = |at: &Place| spoilt.iter().filter(|(other, _)| other.flat(*at) < AGAIN.0).count();
    spoilt.iter().map(|(at, _)| (*at, (land::SPOILT.0 * times(at) as f64).min(AGAIN.1))).collect()
}

/// Up to how many times as far about a place it keeps away where it got stuck again and again, in this run or in one before.
const HARD: f64 = 3.0;

/// How far it is to `goal` from `at` along these corners, and from the last of them straight on.
fn length(at: Place, way: &[Place], goal: Place) -> f64 {
    let ends = std::iter::once(at).chain(way.iter().copied()).zip(way.iter().copied().chain(std::iter::once(goal)));
    ends.map(|(a, b)| a.far(b)).sum()
}

/// The place so far on from `at` along these corners to `goal`; the goal itself when that is nearer.
fn along(at: Place, way: &[Place], goal: Place, mut far: f64) -> Place {
    let mut from = at;
    for to in way.iter().copied().chain([goal]) {
        let long = from.far(to);
        if long >= far {
            let part = far / long.max(1.0);
            return Place { x: from.x + (to.x - from.x) * part, y: from.y + (to.y - from.y) * part, z: from.z + (to.z - from.z) * part };
        }
        far -= long;
        from = to;
    }
    goal
}

/// How near to `other` it comes on the way from `at` along these corners to `goal`.
pub fn passes(at: Place, way: &[Place], goal: Place, other: Place) -> f64 {
    let ends = std::iter::once(at).chain(way.iter().copied()).zip(way.iter().copied().chain(std::iter::once(goal)));
    ends.map(|(a, b)| a.passes(b, other)).fold(f64::MAX, f64::min)
}

/// Whether a way turns within the next few metres, or leads steeply up or down something.
fn bends(at: Place, way: &[Place], goal: Place) -> bool {
    let far = length(at, way, goal).min(BENDS.0);
    let to = along(at, way, goal, far);
    at.flat(to) < far - BENDS.1 || (to.z - (at.z - MIDDLE)).abs() > far * BENDS.2
}

/// Whether a corner lies behind a character at `at` on its way to the `next` one: it was reached, or run past.
fn behind(at: Place, corner: Place, next: Place) -> bool {
    at.flat(corner) < CORNER.0 || at.flat(corner) < CORNER.1 && at.flat(next) < corner.flat(next)
}

/// Asks where the ground is within so far of a place.
fn project(me: &Me, at: Place, within: (f64, f64)) -> Ask {
    Ask::call(NAVIGATION, "K2_ProjectPointToNavigation", json!({ "WorldContextObject": me.body, "Point": at.vector(), "QueryExtent": { "X": within.0, "Y": within.0, "Z": within.1 } }))
}

/// Where the ground is, as that was answered.
fn projected(v: &Value) -> Option<Place> {
    Place::read(&v["ProjectedLocation"]).filter(|_| v["return"].flag())
}

/// The ways the game's navigation finds from some places to others, each from the one to the other.
fn between(bridge: &Bridge, me: &Me, ends: &[(Place, Place)]) -> Result<Vec<Vec<Place>>, BridgeError> {
    let find = |(from, to): &(Place, Place)| Ask::call(NAVIGATION, "FindPathToLocationSynchronously", json!({ "WorldContextObject": me.body, "PathStart": from.vector(), "PathEnd": to.vector() }));
    let found = bridge.ask(&ends.iter().map(find).collect::<Vec<_>>())?;
    let points = bridge.ask(&found.iter().map(|v| Ask::get(&reference(&v["return"]).unwrap_or_default(), &["PathPoints"])).collect::<Vec<_>>())?;
    // (The first corner is where it starts.)
    Ok(points.iter().map(|v| v[0].list().iter().skip(1).filter_map(Place::read).collect()).collect())
}

/// A way with these corners, from `at` to `goal`, the ground there `known` or not.
fn way(at: Place, corners: Vec<Place>, goal: Place, known: bool) -> Way {
    let whole = corners.last().is_some_and(|end| end.flat(goal) < SHORT.0 && (end.z - goal.z).abs() < SHORT.1);
    Way { length: length(at, &corners, goal), whole, corners, known }
}

/// The ways the game's navigation finds to each of some places, and the ground it finds them from. Both ends are first put
/// on ground it knows: a place within a building, or a character on a rock, would have no way though there is one.
fn straight(bridge: &Bridge, me: &Me, goals: &[Place]) -> Result<(Vec<Way>, Place), BridgeError> {
    let asks: Vec<Ask> = std::iter::once(&me.at).chain(goals).flat_map(|at| GROUND.map(|within| project(me, *at, within))).collect();
    let told = bridge.ask(&asks)?;
    let mut grounds = told.chunks(2).map(|v| projected(&v[0]).or_else(|| projected(&v[1])));
    let start = grounds.next().flatten().unwrap_or(me.at);
    let grounds: Vec<Option<Place>> = grounds.collect();
    let ends: Vec<(Place, Place)> = goals.iter().zip(&grounds).map(|(goal, ground)| (start, ground.unwrap_or(*goal))).collect();
    let found = between(bridge, me, &ends)?;
    let ways: Vec<Way> = goals.iter().zip(grounds).zip(found).map(|((goal, ground), corners)| way(me.at, corners, *goal, ground.is_some())).collect();
    Ok((ways, start))
}

/// Whether a goal lies beyond the known ground. (The game knows it for some hundred and fifty metres about the character,
/// and finds no way at all to what lies further off: that is gone to in stages.)
fn afar(me: &Me, way: &Way, goal: Place) -> bool {
    !way.whole && me.at.far(goal) > if way.known { ISLAND } else { KNOWN }
}

/// The ways to each of some places; to those beyond the known ground, to the first stage of the way.
pub fn ways(bridge: &Bridge, me: &Me, goals: &[Place]) -> Result<Vec<Way>, BridgeError> {
    let (mut ways, start) = straight(bridge, me, goals)?;
    if ways.iter().zip(goals).any(|(way, goal)| afar(me, way, *goal)) {
        let stages = stages(bridge, me, start)?;
        for (way, goal) in ways.iter_mut().zip(goals) {
            let stage = if afar(me, way, *goal) { toward(&stages, *goal) } else { None };
            if let Some(stage) = stage {
                *way = Way { length: stage.length + stage.corners.last().map_or(0.0, |end| end.far(*goal)), ..stage.clone() };
            }
        }
    }
    Ok(ways)
}

/// The ground all about the character, as far as it is known, that a way leads to.
fn stages(bridge: &Bridge, me: &Me, start: Place) -> Result<Vec<Way>, BridgeError> {
    let told = bridge.ask(&about(me.at, &STAGES.0, STAGES.1).into_iter().map(|at| project(me, at, (350.0, 4000.0))).collect::<Vec<_>>())?;
    let grounds: Vec<Place> = told.iter().filter_map(projected).collect();
    let found = between(bridge, me, &grounds.iter().map(|at| (start, *at)).collect::<Vec<_>>())?;
    let ways = grounds.into_iter().zip(found).map(|(at, corners)| way(me.at, corners, at, true));
    // (To `at` it leads all the way, but not to what lies beyond.)
    Ok(ways.filter(|way| way.whole).map(|way| Way { whole: false, known: false, ..way }).collect())
}

/// The stage on the way to `goal`: what is left from there is the least, for the way that leads to it.
fn toward(stages: &[Way], goal: Place) -> Option<&Way> {
    let cost = |way: &Way| way.corners.last().map_or(f64::MAX, |end| end.far(goal) + way.length * DETOUR);
    stages.iter().min_by(|a, b| cost(a).total_cmp(&cost(b)))
}

/// Places about another, so far from it, in so many directions each.
fn about(at: Place, far: &[f64], directions: u32) -> Vec<Place> {
    let turn = |i: u32| (f64::from(i) * 360.0 / f64::from(directions)).to_radians().sin_cos();
    far.iter().flat_map(|far| (0..directions).map(move |i| (far, turn(i)))).map(|(far, (sin, cos))| Place { x: at.x + cos * far, y: at.y + sin * far, z: at.z }).collect()
}

/// Whether a way is worth setting out on: one that leads all the way, or, to a place so far off that the ground there is
/// not known yet, one that comes a good deal nearer (one that does not ends on the ledge where the character stands).
pub fn leads(me: &Me, goal: Place, way: &Way) -> bool {
    way.whole || !way.known && me.at.far(goal) > KNOWN && way.corners.last().is_some_and(|end| end.far(goal) < me.at.far(goal) - GAIN)
}

/// How dear it is to hop from one place to another without a way; none where it is too deep.
fn dear(from: Place, to: Place) -> Option<f64> {
    let up = to.z - from.z;
    (up > -DROP.0).then(|| from.flat(to) + if up > 100.0 { up * DROP.1 } else { 0.0 })
}

/// The nearest ground about the character from which a way leads to `goal`.
fn way_out(bridge: &Bridge, me: &Me, goal: Place) -> Result<Option<Place>, BridgeError> {
    let told = bridge.ask(&about(me.at, &ABOUT.0, ABOUT.1).into_iter().chain([goal]).map(|at| project(me, at, (350.0, 4000.0))).collect::<Vec<_>>())?;
    let ground = told.last().and_then(projected);
    let end = ground.unwrap_or(goal);
    let mut grounds: Vec<(f64, Place)> = told.iter().take(told.len().saturating_sub(1)).filter_map(projected).filter_map(|at| Some((dear(me.at, at)?, at))).collect();
    grounds.sort_by(|a, b| a.0.total_cmp(&b.0));
    let found = between(bridge, me, &grounds.iter().map(|(_, at)| (*at, end)).collect::<Vec<_>>())?;
    Ok(grounds.into_iter().zip(found).find(|((_, at), corners)| leads(me, goal, &way(*at, corners.clone(), goal, ground.is_some()))).map(|((_, at), _)| at))
}

/// The height of the ground the navigation knows at each of these places (none where it knows none).
pub fn ground(bridge: &Bridge, me: &Me, at: &[Place]) -> Result<Vec<Option<f64>>, BridgeError> {
    let told = bridge.ask(&at.iter().map(|p| project(me, *p, (60.0, 500.0))).collect::<Vec<_>>())?;
    Ok(told.iter().map(|v| projected(v).map(|at| at.z)).collect())
}

/// How far above the character the nearest ground is on top of the wall before it; none where none is known.
fn above(bridge: &Bridge, me: &Me) -> Result<Option<f64>, BridgeError> {
    let at = |turn: f64, far: f64, up: u32| {
        let (sin, cos) = (me.view[0] + turn).to_radians().sin_cos();
        Place { x: me.at.x + cos * far, y: me.at.y + sin * far, z: me.at.z + 60.0 + f64::from(up) * 200.0 }
    };
    let places = [0.0, 40.0, -40.0].into_iter().flat_map(|turn| [130.0, 280.0].map(|far| (turn, far))).flat_map(|(turn, far)| (0..6).map(move |up| (turn, far, up)));
    let told = bridge.ask(&places.map(|(turn, far, up)| project(me, at(turn, far, up), (100.0, 110.0))).collect::<Vec<_>>())?;
    Ok(told.iter().filter_map(projected).map(|ground| ground.z - me.at.z).filter(|up| *up > -60.0).min_by(f64::total_cmp))
}

/// The angle from one yaw to another in degrees, the short way round.
pub fn turn(from: f64, to: f64) -> f64 {
    (to - from + 180.0).rem_euclid(360.0) - 180.0
}

/// Runs off to where `yaw` leads for so long, whichever way the view looks meanwhile; for no time it lets go of the keys. (Which
/// keys lead there is found at each frame, in the game: the view turns, and keys held as it was before would lead past it.)
pub fn steer(yaw: f64, hold: u64) -> Vec<Input> {
    match hold {
        0 => KEYS.map(Input::Release).to_vec(),
        _ => vec![Input::Head(yaw, hold)],
    }
}

/// Whether it stays on the way it is on to a place, rather than take the one found `anew`: as long as that is not a good deal
/// shorter. (About the one side of something and about the other it may be as far, and it would run to and fro between them.)
fn stays(at: Place, on: &[Place], anew: &[Place], to: Place) -> bool {
    let ends = on.last().zip(anew.last()).is_some_and(|(a, b)| a.far(*b) < SHORT.0 / 2.0);
    ends && length(at, on, to) < length(at, anew, to) * STAYS
}

/// How many places of a way over land it has passed; none when it has got off that way altogether.
fn passed(at: Place, legs: &[Leg]) -> Option<usize> {
    let on = legs.iter().take_while(|leg| !leg.how.leaps()).enumerate().map(|(i, leg)| (i, at.far(leg.at)));
    match on.min_by(|a, b| a.1.total_cmp(&b.1)) {
        Some((i, far)) if far < ASTRAY.1 => Some(i + 1),
        Some((_, far)) if far > ASTRAY.0 => None,
        // (Where a stretch of it ends it is some metres off, and turns to the next one there: what lies behind the nearest place is
        // behind the character as well, or it would go back for it; and so is that place when it is nearer to the next than that is.)
        Some((i, far)) if far < STAGE.0 * 1.2 => {
            let beyond = legs.get(i + 1).is_some_and(|next| !next.how.leaps() && at.far(next.at) < legs[i].at.far(next.at));
            Some(i + usize::from(beyond))
        }
        None if legs.first().is_some_and(|leg| at.flat(leg.at) > ASTRAY.0) => None,
        _ => Some(0),
    }
}

impl Walker {
    /// Forgets the walk it was on, but not what it learnt about the land.
    pub fn anew(&mut self) {
        let (land, walls, shun, lairs) = (std::mem::take(&mut self.land), std::mem::take(&mut self.walls), std::mem::take(&mut self.shun), std::mem::take(&mut self.lairs));
        let (slips, hard, stuck, mut spoilt) = (std::mem::take(&mut self.slips), std::mem::take(&mut self.hard), std::mem::take(&mut self.stuck), std::mem::take(&mut self.spoilt));
        spoilt.retain(|(_, since)| since.elapsed() < AGAIN.2);
        *self = Walker { dash: self.dash, tired: self.tired, wall: self.wall, wet: self.wet, rungs: self.rungs, land, walls, shun, lairs, slips, hard, stuck, spoilt, ..Walker::default() };
    }

    /// Whether its way turns just ahead, or leads up or down something: there it must not run on unseeing.
    pub fn winds(&self, at: Place) -> bool {
        let way = if self.lane.is_empty() { &self.way } else { &self.lane };
        let end = way.last().copied().filter(|_| way.len() > 1);
        self.hop.is_some() || end.is_some_and(|end| bends(at, way, end))
    }

    /// Whether it is getting on along a way.
    pub fn gets_on(&self) -> bool {
        self.way.len() > 1 && self.nearest.is_some_and(|(_, since)| since.elapsed() < NEARER.1 / 3)
    }

    /// Stands still, but goes on with what its hands are at.
    pub fn stand(&mut self, bridge: &Bridge) -> Result<(), BridgeError> {
        self.anew();
        bridge.input(&KEYS.into_iter().chain(["LeftShift"]).map(Input::Release).collect::<Vec<_>>())
    }

    /// Stands still.
    pub fn stop(&mut self, bridge: &Bridge) -> Result<(), BridgeError> {
        self.anew();
        bridge.input(&[Input::Stop])
    }

    /// Goes on towards `goal` until within `near` of it (on the ground).
    pub fn to(&mut self, bridge: &Bridge, me: &Me, goal: Place, near: f64) -> Result<Progress, BridgeError> {
        let now = Instant::now();
        let (goal, near) = match self.ladder(bridge, me, goal, now)? {
            Next::On => (goal, near),
            Next::Foot(foot, near) => (foot, near),
            Next::Up => return Ok(Progress::Walking),
        };
        match self.goal {
            Some(old) if old.far(goal) <= ELSEWHERE.0 => {}
            // (What it goes after walks about: the way there stays the same. Looked for anew at every step of a Pal's, it would lead
            // now about the one end of a cliff and now about the other.)
            Some(old) if old.far(goal) < me.at.flat(goal) * ELSEWHERE.1 => {
                if self.stage.is_none() {
                    self.nearest = None;
                }
            }
            _ => {
                self.anew();
                self.goal = Some(goal);
            }
        }
        if (me.at.flat(goal) <= near || self.off.is_some()) && self.step_off(bridge, me, goal, near, now)? {
            return Ok(Progress::Walking);
        }
        if me.at.flat(goal) <= near && !(self.routes < BENEATH && air::under(me.at, goal, near)) {
            self.stop(bridge)?;
            return Ok(Progress::There);
        }
        if me.swimming {
            self.wet = Some(now);
        }
        if me.climbing || me.falling {
            self.laned = None;
        }
        let next = self.hop.map_or_else(|| self.next(me, goal), |(to, _)| to);
        if self.ashore(bridge, me, next, now)? {
            return Ok(Progress::Walking);
        }
        if me.climbing {
            return self.climb(bridge, me, goal, now);
        }
        if me.falling || me.gliding {
            return self.fly(bridge, me, goal, now);
        }
        if let Some((since, from, _)) = self.air.take().filter(|(since, ..)| now - *since > SOARS.0) {
            log_debug!(LOG, "landed after {:.1} s in the air: {:.0} m on, {:.0} m up", (now - since).as_secs_f64(), from.flat(me.at) / 100.0, (me.at.z - from.z) / 100.0);
            (self.hop, self.draught, self.nearest, self.planned, self.moved) = (None, None, None, None, None);
        }
        if let Some(wall) = self.wall.take() {
            let up = me.at.z - wall.foot.z;
            if wall.climbs {
                log_debug!(LOG, "off the wall, {:.0} m up", up / 100.0);
            }
            (self.out, self.nearest, self.planned) = (None, None, None);
            if self.waits.is_some() {
                (self.hop, self.rises) = (self.hop.map(|(to, _)| (to, now + WAITS)), true);
            } else {
                // (Not up where it meant to get: it does not try the same again, but looks for another way.)
                if let Some((to, _)) = self.hop.take().filter(|(to, _)| self.rises && fails(wall.foot, me.at, *to)) {
                    log_debug!(LOG, "not up the wall to {:.0} {:.0}: {:.0} m short", to.x, to.y, (to.z - me.at.z) / 100.0);
                    self.spoils(to, now);
                    self.slips.push((to, now));
                    self.legs.clear();
                } else if wall.climbs && up < 60.0 {
                    self.slips.push((wall.foot, now));
                }
                if !wall.climbs || up < 60.0 {
                    self.walls.push((wall.foot, now));
                }
            }
        }
        if !self.lane.is_empty() && self.follow(bridge, me, now)? {
            return Ok(Progress::Walking);
        }
        // (Short of breath before a wall it stands, which is how it gets it back the soonest.)
        if self.waits.take_if(|need| me.stamina >= *need || self.hop.is_none() || me.swimming || self.dash).is_none() && self.waits.is_some() {
            bridge.input(&KEYS.map(Input::Release))?;
            return Ok(Progress::Walking);
        }
        if let Some((draught, (to, until))) = self.draught.zip(self.hop) {
            if now < until {
                self.way.clear();
                return self.take_off(bridge, me, draught, to);
            }
        }
        if let Some((to, until)) = self.hop {
            let near = if self.legs.is_empty() || to.z.max(me.at.z) - to.z.min(me.at.z) > 150.0 { HOP.0 } else { BLIND.1 };
            // (At the foot of a wall it is near already, but not up.)
            let drops = !self.rises && me.at.z - to.z > BRINK.0;
            if drops && self.drop_down(bridge, me, to, now)? {
                return Ok(Progress::Walking);
            }
            let short = me.at.flat(to) > near || self.rises && to.z - me.at.z > 150.0;
            if !drops && now < until && short && (self.rises || !below(me.at, to)) {
                self.way.clear();
                if self.rises {
                    self.veers = 0.0;
                } else {
                    self.heed(bridge, me, to)?;
                }
                let inputs = self.stride(me, to, now);
                bridge.input(&inputs)?;
                return Ok(Progress::Walking);
            }
            if me.at.far(to) > BLIND.1 * 2.0 {
                self.round = true;
                log_debug!(LOG, "not got there: {:.0} m short, {:.0} m below", me.at.flat(to) / 100.0, (to.z - me.at.z) / 100.0);
                self.spoils(to, now);
                if self.rises {
                    self.slips.push((to, now));
                }
                self.legs.clear();
                if !self.rises && !drops && self.look_close(bridge, me, to, now)? {
                    return Ok(Progress::Walking);
                }
            }
            (self.hop, self.draught, self.nearest, self.planned) = (None, None, None, None);
        }
        if self.stage.is_some_and(|stage| me.at.flat(stage) <= self.near) {
            // (The next stretch is looked for at once, and the character goes on running meanwhile.)
            (self.stage, self.planned, self.outs) = (None, None, 0);
        }
        if self.planned.is_none_or(|at| now - at > PLAN) {
            let way = self.plan(bridge, me, goal)?;
            self.planned = Some(now);
            if std::mem::take(&mut self.rests) {
                self.planned = None;
                bridge.input(&KEYS.map(Input::Release))?;
                return Ok(Progress::Walking);
            }
            if let Some((to, _)) = self.hop {
                let inputs = self.stride(me, to, now);
                bridge.input(&inputs)?;
                return Ok(Progress::Walking);
            }
            // (Found short twice it is so: once may be a moment in the air, or ground not loaded yet.)
            self.lost = if self.stage.is_some() || leads(me, goal, &way) { 0 } else { self.lost + 1 };
            // (The last stretch may lead through a door, or between fences.)
            if self.lost > 1 && self.look_close(bridge, me, goal, now)? {
                return Ok(Progress::Walking);
            }
            if self.lost > 1 && me.at.far(goal) > STRAIGHT {
                let out = if self.hops < HOP.2 { way_out(bridge, me, goal)? } else { None };
                let Some(out) = out else {
                    self.stop(bridge)?;
                    return Ok(Progress::Stuck);
                };
                log_debug!(LOG, "no way leads from here: hopping to ground {:.0} m off, {:.0} m up", me.at.flat(out) / 100.0, (out.z - me.at.z) / 100.0);
                (self.hop, self.rises, self.hops, self.lost) = (Some((out, now + HOP.1)), true, self.hops + 1, 0);
                return Ok(Progress::Walking);
            }
            let to = self.stage.unwrap_or(goal);
            if !(self.gets_on() && stays(me.at, &self.way, &way.corners, to)) {
                self.way = way.corners;
            }
            // (A way found anew may be another one, which leads about something: it is not for that that it gets no nearer.)
            let left = length(me.at, &self.way, self.stage.unwrap_or(goal));
            if self.others < OTHER.1 && self.nearest.is_some_and(|(nearest, _)| left > nearest + OTHER.0) {
                (self.nearest, self.others) = (None, self.others + 1);
            }
            if self.lost == 1 {
                self.planned = Some(now.checked_sub(PLAN / 2).unwrap_or(now));
            }
        }
        while self.way.len() > 1 && behind(me.at, self.way[0], self.way[1]) {
            self.way.remove(0);
        }
        if let Some((yaw, until)) = self.out {
            if now < until {
                // (Jumping as it goes: what holds it there is often a low wall. Not at one it has let go of.)
                let mut inputs = steer(yaw, HOLD);
                inputs.push(Input::Look([yaw, PITCH]));
                if !self.walled(me.at, now) {
                    inputs.push(Input::Tap("SpaceBar"));
                }
                bridge.input(&inputs)?;
                return Ok(Progress::Walking);
            }
            (self.out, self.nearest, self.planned) = (None, None, None);
            return Ok(Progress::Walking);
        }
        let left = length(me.at, &self.way, self.stage.unwrap_or(goal));
        let (nearest, since) = *self.nearest.get_or_insert((left, now));
        if left < nearest - NEARER.0 {
            self.nearest = Some((left, now));
        } else if now - since > NEARER.1 {
            // (Near enough to where a wall or a ledge comes it goes on with that from where it is.)
            let leap = self.legs.iter().position(|leg| leg.how.leaps()).filter(|i| self.stage.is_some() && left < EDGE && me.at.flat(self.legs[*i].at) < EDGE * 2.0);
            if let Some(i) = leap {
                self.legs.drain(..i);
                (self.stage, self.planned, self.nearest) = (None, None, None);
                return Ok(Progress::Walking);
            }
            // (By the way it is on, rather than straight towards the end of it: that may lead into a corner.)
            if self.look_close(bridge, me, along(me.at, &self.way, self.stage.unwrap_or(goal), CLOSE), now)? {
                return Ok(Progress::Walking);
            }
            let Some(turn) = OUT.get(self.outs) else {
                self.stop(bridge)?;
                return Ok(Progress::Stuck);
            };
            log_debug!(LOG, "no nearer than {:.0} m: breaking out", left / 100.0);
            let next = self.way.first().copied().filter(|next| me.at.flat(*next) > CORNER.0).unwrap_or(goal);
            self.spoils(next, now);
            self.legs.clear();
            self.stage = None;
            self.outs += 1;
            self.out = Some((me.at.yaw(next) + turn, now + OUTWARD));
        }
        self.heed(bridge, me, goal)?;
        bridge.input(&self.stride(me, goal, now))?;
        Ok(Progress::Walking)
    }

    /// The way to `goal`, or to the next stage on the way there.
    fn plan(&mut self, bridge: &Bridge, me: &Me, goal: Place) -> Result<Way, BridgeError> {
        if let Some(stage) = self.stage {
            let way = straight(bridge, me, &[stage])?.0.pop().unwrap_or_default();
            // (Found anew it may be another one, which leads back and round: then it is not the place to go to any more.)
            if way.whole && way.length < me.at.far(stage) * ROUND.0 + ROUND.1 {
                return Ok(Way { whole: false, known: false, ..way });
            }
        }
        self.stage = None;
        let way = straight(bridge, me, &[goal])?.0.pop().unwrap_or_default();
        // (Not past people who shoot, unless it is among them already or they stand where it is going.)
        let past = |at: &Place| at.flat(me.at) > SHUN && at.flat(goal) > SHUN && passes(me.at, &way.corners, goal, *at) < SHUN;
        let lair = |at: &Place| Self::round_it(me.at, goal, *at) && passes(me.at, &way.corners, goal, *at) < ROAMS;
        if way.whole && !self.shun.iter().any(past) && !self.lairs.iter().any(lair) || me.at.far(goal) <= STRAIGHT {
            self.legs.clear();
            return Ok(way);
        }
        Ok(self.overland(bridge, me, goal)?.unwrap_or(way))
    }

    /// Whether a way can lead around a lair: when it is not in there already, and has nothing to do there.
    fn round_it(at: Place, goal: Place, lair: Place) -> bool {
        lair.flat(at) > ROAMS && lair.flat(goal) > ROAMS
    }

    /// Strikes off what it has passed of its way over land, and all of it when it has got off it.
    fn pass(&mut self, at: Place) {
        match passed(at, &self.legs) {
            Some(n) => drop(self.legs.drain(..n)),
            None => self.legs.clear(),
        }
    }

    /// The next stretch of the way over land: by the navigation as far as it knows a way, straight on where it knows none;
    /// up a wall or down a ledge it goes as it hops. None when there is no such way.
    fn overland(&mut self, bridge: &Bridge, me: &Me, goal: Place) -> Result<Option<Way>, BridgeError> {
        self.pass(me.at);
        // (Fallen below its way it goes on from where it is now, rather than up again.)
        if self.legs.first().is_some_and(|leg| leg.how != How::Climb && below(me.at, leg.at)) {
            log_debug!(LOG, "fallen below its way: looking for another from here");
            self.legs.clear();
        }
        if self.legs.is_empty() {
            if f64::from(self.routes) > f64::from(ROUTES.0) + me.at.far(goal) / ROUTES.1 {
                return Ok(None);
            }
            self.routes += 1;
            let spoilt: Vec<(Place, f64)> = keeps_off(&self.spoilt)
                .into_iter()
                .chain(self.shun.iter().map(|at| (*at, SHUN)))
                .chain(self.hard.iter().map(|(at, times)| (*at, land::SPOILT.0 * (*times as f64 / 2.0).clamp(1.0, HARD))))
                .chain(self.lairs.iter().filter(|at| Self::round_it(me.at, goal, **at)).map(|at| (*at, ROAMS)))
                .collect();
            let dear = wall::dearer(&self.slips, me.at, Instant::now());
            self.legs = self.land.way(bridge, &me.body, (me.at, goal), (&spoilt, dear), me.glides)?;
            let far = |how: How| -> f64 {
                let starts = std::iter::once(me.at).chain(self.legs.iter().map(|leg| leg.at));
                starts.zip(&self.legs).filter(|(_, leg)| leg.how == how).map(|(from, leg)| if how.leaps() && how != How::Fly { (leg.at.z - from.z).abs() } else { from.far(leg.at) }).sum::<f64>()
                    / 100.0
            };
            let end = self.legs.last().map_or(0.0, |leg| leg.at.flat(goal)) / 100.0;
            log_debug!(
                LOG,
                "over land: {:.0} m on foot, {:.0} m swimming, {:.0} m up walls, {:.0} m down ledges, {:.0} m through the air, to {end:.0} m from the goal",
                far(How::Walk),
                far(How::Swim),
                far(How::Climb),
                far(How::Drop),
                far(How::Fly)
            );
            self.pass(me.at);
        }
        let Some(first) = self.legs.first().copied() else { return Ok(None) };
        let leap = self.legs.iter().position(|leg| leg.how.leaps());
        // (It gets its breath back on the way to a wall, rather than at its foot.)
        let wall = leap.filter(|i| self.legs[*i].how == How::Climb);
        let high = wall.map(|i| self.legs[i].at.z - if i > 0 { self.legs[i - 1].at.z } else { me.at.z });
        let close = wall.is_some_and(|i| me.at.flat(self.legs[i].at) < SAVES);
        self.saves = high.filter(|_| close).map(|high| (high.max(0.0) / BREATHS + 0.15).min(0.95));
        let now = Instant::now();
        let draughts = if first.how == How::Fly { self.land.draughts(bridge)? } else { Vec::new() };
        if let Some(draught) = draughts.into_iter().min_by(|a, b| me.at.far(a.at).total_cmp(&me.at.far(b.at))) {
            log_debug!(LOG, "up on a draught of air {:.0} m off: to land {:.0} m off, {:.0} m up", me.at.flat(draught.at) / 100.0, me.at.flat(first.at) / 100.0, (first.at.z - me.at.z) / 100.0);
            self.legs.remove(0);
            (self.hop, self.rises, self.draught) = (Some((first.at, now + SOARS.3)), false, Some(draught));
            return Ok(Some(Way::default()));
        }
        if first.how.leaps() {
            if first.how == How::Climb && !me.swimming && self.saves.is_some_and(|need| me.stamina < need) {
                self.rests = true;
                return Ok(Some(Way::default()));
            }
            log_debug!(LOG, "{}: {:.0} m off, {:.0} m up", if first.how == How::Climb { "up a wall" } else { "down a ledge" }, me.at.flat(first.at) / 100.0, (first.at.z - me.at.z) / 100.0);
            self.legs.remove(0);
            (self.hop, self.rises) = (Some((first.at, now + HOP.1)), first.how == How::Climb);
            return Ok(Some(Way::default()));
        }
        let (mut ahead, mut last, mut stretch) = (0.0, me.at, Vec::new());
        for leg in &self.legs[..leap.unwrap_or(self.legs.len())] {
            ahead += last.far(leg.at);
            last = leg.at;
            if ahead > STRETCH && !stretch.is_empty() {
                break;
            }
            stretch.push((leg.at, ahead));
        }
        let n = stretch.len();
        let mut some = vec![n - 1, n * 3 / 4, n / 2, n / 4, 0];
        some.dedup();
        let (ways, _) = straight(bridge, me, &some.iter().map(|i| stretch[*i].0).collect::<Vec<_>>())?;
        // (The furthest place it gets to without going back or round, first; then straight over ground the navigation has no such
        // way across; and a long way round only when nothing else is left.)
        let leads = |(i, way): &(&usize, Way), more: (f64, f64)| way.whole && way.length < stretch[**i].1 * more.0 + more.1;
        let near = |i: &usize| stretch[*i].1 < AHEAD && leap != Some(*i + 1);
        let mut ways: Vec<(&usize, Way)> = some.iter().zip(ways).collect();
        let found = ways.iter().position(|one| leads(one, STRAIGHTLY) && !near(one.0));
        let blind = found.is_none() && !self.round;
        self.round = false;
        let found = found.or_else(|| ways.iter().position(|one| !blind && leads(one, ROUND)));
        if let Some((i, way)) = found.map(|at| ways.swap_remove(at)) {
            if !leads(&(i, way.clone()), STRAIGHTLY) {
                log_debug!(LOG, "a way round: {:.0} m to get {:.0} m on", way.length / 100.0, stretch[*i].1 / 100.0);
            }
            (self.stage, self.nearest) = (Some(stretch[*i].0), None);
            log_debug!(LOG, "on by {} corners, {:.0} m, to {:.0} m off at {:.0} {:.0}", way.corners.len(), way.length / 100.0, me.at.flat(stretch[*i].0) / 100.0, stretch[*i].0.x, stretch[*i].0.y);
            self.near = if leap == Some(i + 1) { STAGE.1 } else { STAGE.0 };
            return Ok(Some(Way { whole: false, known: false, ..way }));
        }
        let i = stretch.iter().rposition(|(_, ahead)| *ahead < BLIND.0).unwrap_or(0);
        let to = stretch[i].0;
        self.legs.drain(..=i);
        (self.hop, self.rises) = (Some((to, now + Duration::from_secs_f64(me.at.flat(to) / 250.0 + 1.5))), false);
        log_debug!(LOG, "straight on, {:.0} m, to {:.0} {:.0}", me.at.flat(to) / 100.0, to.x, to.y);
        Ok(Some(Way::default()))
    }

    /// Where it goes next: the corner of the way that comes, or `goal` itself.
    fn next(&self, me: &Me, goal: Place) -> Place {
        self.way.first().copied().filter(|c| me.at.flat(*c) > CORNER.0 / 2.0).unwrap_or(goal)
    }

    /// Notes that it got stuck on its way to a place: no way leads by there for a while, and after a few times none at all.
    fn spoils(&mut self, at: Place, now: Instant) {
        self.spoilt.push((at, now));
        self.stuck.push(at);
    }

    /// Looks out for what stands in the way to `goal`, to go around it.
    fn heed(&mut self, bridge: &Bridge, me: &Me, goal: Place) -> Result<(), BridgeError> {
        let next = self.next(me, goal);
        let left = me.at.flat(next).max(me.at.flat(goal).min(LONG));
        let veers = feel::veer(bridge, me, me.at.yaw(next), left, self.veers)?;
        if veers != 0.0 && self.veers == 0.0 {
            log_debug!(LOG, "something stands in the way: {veers:.0} degrees aside");
        }
        self.veers = veers;
        Ok(())
    }

    /// The keys for the next stretch of the way.
    fn stride(&mut self, me: &Me, goal: Place, now: Instant) -> Vec<Input> {
        // (At the end of the way, or without one, straight on.)
        let next = self.next(me, goal);
        // (The last steps are as long as what is left: a whole one goes past, and then about it in circles.)
        let left = me.at.flat(goal);
        // (A place it hops to lies on the way: it does not slow down for that.)
        let on = left > RUN || self.hop.is_some();
        let hold = if on { HOLD } else { ((left / PACE * 1000.0) as u64).clamp(90, HOLD) };
        // (Up a wall it means to climb it jumps as soon as it stands before it: straight at it, one way and at a walk. The place up
        // there is so near along the ground that it would run past it and about it in circles.)
        let rises = self.hop.is_some() && next.z > me.at.z + 150.0;
        let foot = rises && me.at.flat(next) < if self.faces.is_some() { FOOT.1 } else { FOOT.0 };
        let (faces, jumped) = self.faces.filter(|_| foot).unwrap_or((me.at.yaw(next), now));
        let jumps = foot && now - jumped > FOOT.2;
        self.faces = foot.then_some((faces, if jumps { now } else { jumped }));
        let yaw = if foot { faces } else { me.at.yaw(next) + self.veers };
        let ahead = along(me.at, &self.way, goal, GAZE);
        let view = if foot || me.at.flat(ahead) < GAZE / 3.0 { yaw } else { feel::gaze(yaw, me.at.yaw(ahead), &mut self.leans) };
        let mut inputs = vec![Input::Look([view, PITCH])];
        let breath = if self.dash { LAST } else { BREATH };
        self.tired = me.stamina < if self.tired { breath.1 } else { breath.0 };
        if foot {
            inputs.push(Input::Release("LeftShift"));
        } else if on && !self.tired && self.saves.is_none_or(|need| me.stamina > need) {
            inputs.push(Input::Hold("LeftShift", HOLD));
        }
        if jumps {
            inputs.push(Input::Tap("SpaceBar"));
        }
        let (from, since) = *self.moved.get_or_insert((me.at, now));
        if me.at.far(from) > MOVED.0 {
            (self.moved, self.still) = (Some((me.at, now)), 0);
        } else if now - since > if rises { MOVED.1 / 2 } else { MOVED.1 } {
            self.moved = Some((me.at, now));
            self.still += 1;
            // Jumps twice, then steps aside, to the one side and to the other; at a wall it let go of it does so at once.
            let walled = !rises && self.walled(me.at, now);
            if !walled && !foot {
                inputs.push(Input::Tap("SpaceBar"));
            }
            if walled || self.still > if rises { 6 } else { 2 } {
                inputs.extend([Input::Release("W"), Input::Hold(if self.still.is_multiple_of(2) { "A" } else { "D" }, 500)]);
                self.planned = None;
                return inputs;
            }
        }
        inputs.extend(steer(yaw, hold));
        inputs
    }
}

#[cfg(test)]
mod tests;
