//! Up a ladder: somebody on a platform is got to by the ladder that leans against it. The character goes to its foot, takes hold of
//! it with a jump, and climbs until it stands on top.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::{Walker, HOLD, PITCH};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::log_debug;
use crate::logging::Logger;
use crate::play::senses::Me;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.walk");

/// What the meshes of ladders are called, in part.
const LADDER: &str = "Ladder";
/// From how near a place ladders are looked for that lead up to it, and how far from it they may stand.
const ABOUT: (f64, f64) = (2500.0, 450.0);
/// How far under a place the foot of its ladder is at the least, and how far its top may be under the character's middle there.
const HIGH: (f64, f64) = (250.0, 120.0);
/// How near the character is to a place, along the ground and in height, when it is up there with it.
const THERE: (f64, f64) = (350.0, 130.0);
/// How high above its foot a ladder is felt for, from how far off, and from how many sides.
const FEELS: (f64, f64, u32) = (130.0, 220.0, 24);
/// How far before a ladder the character stands to take hold of it, and how near to that place it has to be.
const FOOT: (f64, f64) = (65.0, 45.0);
/// How long it tries to get up, how often, and how often it jumps at it.
const TRIES: (Duration, u32, Duration) = (Duration::from_secs(12), 3, Duration::from_millis(900));

/// A ladder that leads up to a place.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ladder {
    /// where one stands to take hold of it
    foot: Place,
    /// which way one looks there
    yaw: f64,
}

/// The ladder to the place it is going to.
#[derive(Debug, Clone, Copy)]
pub struct Rungs {
    /// that place
    to: Place,
    /// its ladder, when it has one
    ladder: Option<Ladder>,
    /// since when it tries to get up
    since: Option<Instant>,
    /// when it jumped at it last
    jumped: Option<Instant>,
    /// how often it has tried
    tries: u32,
}

/// What comes next on the way to a place.
pub enum Next {
    /// going there as anywhere
    On,
    /// going to the foot of its ladder first, as near as this
    Foot(Place, f64),
    /// it is on the ladder
    Up,
}

/// The place so far from `at` in a direction.
fn off(at: Place, yaw: f64, far: f64) -> Place {
    let (sin, cos) = yaw.to_radians().sin_cos();
    Place { x: at.x + cos * far, y: at.y + sin * far, z: at.z }
}

/// Where to take hold of a ladder that is felt at these places, each with the way its face looks there and the way it was felt
/// for: the most straight on, on the side away from the place it leads to.
fn hold(felt: &[(Place, f64, f64)], to: Place) -> Option<Ladder> {
    let cos = |a: f64, b: f64| (a - b).to_radians().cos();
    // (Its narrow sides look past the platform.)
    let outside = felt.iter().filter(|(at, faces, _)| cos(to.yaw(*at), *faces) > 0.3);
    let (at, faces, _) = outside.max_by(|a, b| cos(a.1, a.2 + 180.0).total_cmp(&cos(b.1, b.2 + 180.0)))?;
    Some(Ladder { foot: off(*at, *faces, FOOT.0), yaw: faces + 180.0 })
}

/// The ladder that leads up to a place, if there is one.
fn find(bridge: &Bridge, me: &Me, to: Place) -> Result<Option<Ladder>, BridgeError> {
    let meshes = bridge.find("StaticMeshActor", &["StaticMeshComponent.StaticMesh", "RootComponent.RelativeLocation"], Some([to.x, to.y, to.z - 300.0, 1000.0]))?;
    for thing in meshes.iter().filter(|t| t.value(0)["name"].s().contains(LADDER)) {
        let Some(base) = Place::read(thing.value(1)) else { continue };
        let bounds = bridge.call(&thing.id, "GetActorBounds", json!({ "bOnlyCollidingComponents": false }))?;
        let (Some(middle), up) = (Place::read(&bounds["Origin"]), bounds["BoxExtent"]["Z"].float()) else { continue };
        let (low, top) = (middle.z - up, middle.z + up);
        if middle.flat(to) > ABOUT.1 || to.z - low < HIGH.0 || to.z - top > HIGH.1 {
            continue;
        }
        // (It leans: where it is at the height it is felt for.)
        let share = FEELS.0 / up.max(FEELS.0);
        let at = Place { x: base.x + (middle.x - base.x) * share, y: base.y + (middle.y - base.y) * share, z: low + FEELS.0 };
        let sides: Vec<f64> = (0..FEELS.2).map(|i| f64::from(i) * 360.0 / f64::from(FEELS.2)).collect();
        let line = |yaw: &f64| {
            let from = off(at, *yaw, FEELS.1);
            let place = |p: Place| json!({ "X": p.x, "Y": p.y, "Z": p.z });
            let args = json!({ "WorldContextObject": me.body, "Start": place(from), "End": place(at), "ProfileName": "PlayerPawn", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true });
            Ask::call("default:KismetSystemLibrary", "LineTraceSingleByProfile", args)
        };
        let met = bridge.ask(&sides.iter().map(line).collect::<Vec<_>>())?;
        let its = |v: &Value| v["return"].flag() && reference(&v["OutHit"]["HitObjectHandle"]["Actor"]).is_some_and(|id| id == thing.id);
        let felt = |(yaw, v): (&f64, &Value)| {
            let normal = Place::read(&v["OutHit"]["ImpactNormal"])?;
            Some((Place::read(&v["OutHit"]["ImpactPoint"])?, normal.y.atan2(normal.x).to_degrees(), yaw + 180.0))
        };
        let felt: Vec<(Place, f64, f64)> = sides.iter().zip(&met).filter(|(_, v)| its(v)).filter_map(felt).collect();
        if let Some(ladder) = hold(&felt, to) {
            log_debug!(LOG, "a ladder leads up there: {:.0} m high, its foot at {:.0} {:.0}", up * 2.0 / 100.0, ladder.foot.x, ladder.foot.y);
            return Ok(Some(ladder));
        }
    }
    Ok(None)
}

impl Walker {
    /// Takes the ladder on the way to a place that one leads up to.
    pub(super) fn ladder(&mut self, bridge: &Bridge, me: &Me, goal: Place, now: Instant) -> Result<Next, BridgeError> {
        if me.at.flat(goal) > ABOUT.0 {
            self.rungs = None;
            return Ok(Next::On);
        }
        let mut rungs = match self.rungs.filter(|rungs| rungs.to.far(goal) < ABOUT.1 / 2.0) {
            Some(rungs) => rungs,
            None => Rungs { to: goal, ladder: find(bridge, me, goal)?, since: None, jumped: None, tries: 0 },
        };
        self.rungs = Some(rungs);
        let up = me.at.flat(goal) < THERE.0 && (goal.z - me.at.z).abs() < THERE.1 && !me.climbing;
        let Some(ladder) = rungs.ladder.filter(|_| !up && rungs.tries < TRIES.1) else { return Ok(Next::On) };
        let Some(since) = rungs.since else {
            if me.climbing || me.falling || me.at.flat(ladder.foot) > FOOT.1 {
                return Ok(Next::Foot(ladder.foot, FOOT.1 * 0.8));
            }
            rungs.since = Some(now);
            self.rungs = Some(rungs);
            return self.ladder(bridge, me, goal, now);
        };
        if now - since > TRIES.0 || !me.climbing && !me.falling && me.at.flat(ladder.foot) > FOOT.1 * 3.0 {
            log_debug!(LOG, "not up the ladder: {:.0} m short", (goal.z - me.at.z) / 100.0);
            (rungs.since, rungs.tries) = (None, rungs.tries + 1);
            self.rungs = Some(rungs);
            return Ok(Next::On);
        }
        let mut inputs: Vec<Input> = ["A", "S", "D", "LeftShift"].map(Input::Release).to_vec();
        inputs.push(Input::Look([ladder.yaw, PITCH]));
        // (Turned to it first: a jump aside goes past.)
        if me.climbing || super::turn(me.view[0], ladder.yaw).abs() < 15.0 {
            inputs.push(Input::Hold("W", HOLD));
            if !me.climbing && !me.falling && rungs.jumped.is_none_or(|at| now - at > TRIES.2) {
                inputs.push(Input::Tap("SpaceBar"));
                rungs.jumped = Some(now);
            }
        }
        self.rungs = Some(rungs);
        bridge.input(&inputs)?;
        Ok(Next::Up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ladder_is_taken_hold_of_on_the_side_away_from_the_platform() {
        let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
        // (A ladder south of the platform: its face looks south, its back north, its side east.)
        let felt = [(at(0.0, 10.0), 90.0, 270.0), (at(0.0, -10.0), -90.0, 90.0), (at(8.0, -10.0), -90.0, 130.0), (at(15.0, 0.0), 0.0, 180.0)];
        let ladder = hold(&felt, at(0.0, 300.0)).unwrap();
        assert!(ladder.foot.far(at(0.0, -10.0 - FOOT.0)) < 1.0, "{ladder:?}");
        assert!(super::super::turn(ladder.yaw, 90.0).abs() < 0.1, "looking at it");
        assert_eq!(hold(&felt[..1], at(0.0, 300.0)), None, "only its back");
    }
}
