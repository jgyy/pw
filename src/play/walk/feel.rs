//! Feeling ahead: rocks, trees and walls that the game's navigation knows nothing of are gone around before the character
//! runs into them, as a player would who sees them.

use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::play::senses::Me;
use serde_json::{json, Value};

/// How far ahead it feels, in centimetres.
const AHEAD: f64 = 450.0;
/// What it feels with: a ball about as wide as the character, this big, and so far above its middle. (What is lower than a
/// knee it steps onto.)
const BALL: (f64, f64) = (32.0, 5.0);
/// How steep what it meets has to be to stand in the way: the part of its face that looks up, at the most.
const FACE: f64 = 0.64;
/// Where there has to be ground for it to turn that way: so far off, and from so far above its middle to so far below.
const GROUND: (f64, f64, f64) = (200.0, 60.0, 330.0);
/// The turns it chooses among, in degrees.
const TURNS: [f64; 13] = [0.0, 12.0, -12.0, 25.0, -25.0, 45.0, -45.0, 67.0, -67.0, 90.0, -90.0, 115.0, -115.0];
/// By how much it turns back at a time once it is past what stood in the way, in degrees: all at once it would run into the next
/// bit of it, and turn aside again.
const BACK: f64 = 15.0;
/// What a turn to the other side than the last costs, in degrees: it goes about a thing on one side of it.
const OTHER: f64 = 70.0;
/// How much of the way has to be free, where none is free all the way, for a turn to be worth it.
const SOME: f64 = 0.5;

/// How far apart the ground is measured where something steep is met straight ahead, how much higher each of these places may be
/// than the one before for it to walk up there, and how steep the whole of it, as the height by the way.
const STEPS: (f64, f64, f64) = (40.0, 58.0, 1.15);
/// How far the character's middle is above its feet, and from how far above the slope it can walk the ground is looked for.
const FEET: (f64, f64) = (88.0, 120.0);

/// How far what comes next may be from where it looks until it looks elsewhere, in degrees: more than half of the 45 the keys
/// lead off in, or the view would go to and fro where the way lies between two of them.
const LEANS: f64 = 38.0;

/// Where to look while it runs along `yaw`, when what comes next on its way lies along `ahead`: as near to that as the keys allow,
/// which lead off in steps of 45 degrees from where it looks; so many of those it `leans` aside, and goes on to. (Around a tree, or
/// a corner of a few steps, it goes sideways with the keys, as a player does, and does not turn its head for it to the one side
/// and back to the other.)
pub fn gaze(yaw: f64, ahead: f64, leans: &mut f64) -> f64 {
    let aside = super::turn(yaw, ahead);
    if (aside - *leans * 45.0).abs() > LEANS {
        *leans = (aside / 45.0).round().clamp(-3.0, 3.0);
    }
    yaw + *leans * 45.0
}

/// Whether the ground at these heights, one step after the other from its feet on, is one it walks up (a rock it can walk over has
/// steep faces as well).
fn walks_up(feet: f64, heights: &[Option<f64>]) -> bool {
    let mut last = feet;
    let steps = heights.iter().all(|z| {
        let up = z.map_or(f64::MAX, |z| z - last);
        last = z.unwrap_or(last);
        up.abs() < STEPS.1
    });
    steps && !heights.is_empty() && last - feet < STEPS.0 * STEPS.2 * heights.len() as f64
}

/// The turn to take when the way is free so far (1: all the way) at each of the `turns`; `last` is the one it took before.
fn choose(free: &[(f64, f64)], last: f64) -> f64 {
    let costs = |turn: f64| turn.abs() + if turn * last < 0.0 { OTHER } else { 0.0 };
    let clear = free.iter().filter(|(_, far)| *far >= 1.0).map(|(turn, _)| *turn).min_by(|a, b| costs(*a).total_cmp(&costs(*b)));
    clear.unwrap_or_else(|| free.iter().filter(|(_, far)| *far > SOME).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0.0, |(turn, _)| *turn))
}

/// The turn it takes when it would best take `turn` and took `last` before: aside at once, and back bit by bit.
fn eased(turn: f64, last: f64) -> f64 {
    if turn.abs() < last.abs() && turn * last >= 0.0 {
        let back = last.abs() - BACK;
        if back < BACK / 2.0 {
            turn
        } else {
            back.max(turn.abs()) * last.signum()
        }
    } else {
        turn
    }
}

/// How far to turn aside from `yaw` to get by what stands in the way within the next `left` centimetres; none when nothing
/// does, or when it cannot be got by.
pub fn veer(bridge: &Bridge, me: &Me, yaw: f64, left: f64, last: f64) -> Result<f64, BridgeError> {
    let far = left.min(AHEAD);
    if far < BALL.0 * 2.0 {
        return Ok(0.0);
    }
    let from = Place { z: me.at.z + BALL.1, ..me.at };
    let ball = |turn: f64| {
        let (sin, cos) = (yaw + turn).to_radians().sin_cos();
        let to = Place { x: from.x + cos * far, y: from.y + sin * far, z: from.z };
        Ask::call(
            "default:KismetSystemLibrary",
            "SphereTraceSingle",
            json!({ "WorldContextObject": me.body, "Start": from.vector(), "End": to.vector(), "Radius": BALL.0, "TraceChannel": "TraceTypeQuery1", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true }),
        )
    };
    // (A way aside must not lead off a ledge; straight on may be meant to.)
    let ground = |turn: f64| {
        let (sin, cos) = (yaw + turn).to_radians().sin_cos();
        let off = far.min(GROUND.0);
        let at = |z: f64| json!({ "X": me.at.x + cos * off, "Y": me.at.y + sin * off, "Z": me.at.z + z });
        Ask::call(
            "default:KismetSystemLibrary",
            "LineTraceSingle",
            json!({ "WorldContextObject": me.body, "Start": at(GROUND.1), "End": at(-GROUND.2), "TraceChannel": "TraceTypeQuery1", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true }),
        )
    };
    let met = bridge.ask(&TURNS.map(ball).into_iter().chain(TURNS.map(ground)).collect::<Vec<_>>())?;
    let (met, under) = met.split_at(TURNS.len().min(met.len()));
    let stands = |v: &Value| v["return"].flag() && v["OutHit"]["ImpactNormal"]["Z"].float() < FACE;
    // (What is met straight ahead may be the side of a rock that the way leads up on.)
    if met.first().is_some_and(stands) {
        let (sin, cos) = yaw.to_radians().sin_cos();
        let down = |i: usize| {
            let off = STEPS.0 * i as f64;
            let at = |z: f64| json!({ "X": me.at.x + cos * off, "Y": me.at.y + sin * off, "Z": me.at.z - FEET.0 + z });
            Ask::call(
                "default:KismetSystemLibrary",
                "LineTraceSingle",
                json!({ "WorldContextObject": me.body, "Start": at(off * STEPS.2 + FEET.1), "End": at(-GROUND.2), "TraceChannel": "TraceTypeQuery1", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true }),
            )
        };
        let told = bridge.ask(&(1..=(far / STEPS.0) as usize).map(down).collect::<Vec<_>>())?;
        let heights: Vec<Option<f64>> = told.iter().map(|v| v["return"].flag().then(|| v["OutHit"]["ImpactPoint"]["Z"].float())).collect();
        if walks_up(me.at.z - FEET.0, &heights) {
            return Ok(0.0);
        }
    }
    let free = met.iter().zip(under).zip(TURNS).map(|((v, under), turn)| {
        if turn != 0.0 && !under["return"].flag() {
            return 0.0;
        }
        if stands(v) {
            (v["OutHit"]["Distance"].float() / far).min(0.99)
        } else {
            1.0
        }
    });
    Ok(eased(choose(&TURNS.into_iter().zip(free).collect::<Vec<_>>(), last), last))
}

#[cfg(test)]
mod tests {
    use super::super::turn;
    use super::*;

    #[test]
    fn a_rock_it_can_walk_up_does_not_stand_in_the_way() {
        let heights = |all: &[f64]| all.iter().map(|z| Some(*z)).collect::<Vec<_>>();
        assert!(walks_up(6098.0, &heights(&[6118.0, 6149.0, 6183.0, 6218.0, 6253.0, 6289.0, 6321.0])), "the way up to the base");
        assert!(!walks_up(0.0, &heights(&[0.0, 2.0, 150.0, 155.0])), "a boulder");
        assert!(!walks_up(0.0, &heights(&[55.0, 110.0, 165.0, 220.0])), "a face that is steep all the way");
        assert!(!walks_up(0.0, &heights(&[10.0, 20.0, -200.0])) && !walks_up(0.0, &[Some(5.0), None]) && !walks_up(0.0, &[]));
    }

    #[test]
    fn it_goes_about_what_stands_in_the_way() {
        let free = |blocked: &[f64]| TURNS.map(|turn| (turn, if blocked.contains(&turn) { 0.3 } else { 1.0 }));
        assert_eq!(choose(&free(&[]), 45.0), 0.0, "straight on when nothing does");
        assert_eq!(choose(&free(&[0.0]), 0.0).abs(), 12.0);
        assert_eq!(choose(&free(&[0.0, 12.0]), 0.0), -12.0);
        assert_eq!(choose(&free(&[0.0, 12.0]), 12.0), 25.0, "it stays on the side it took");
        assert_eq!(choose(&TURNS.map(|turn| (turn, 0.2)), 0.0), 0.0, "in a corner it goes on: it jumps, or climbs");
        assert_eq!(choose(&TURNS.map(|turn| (turn, if turn == 45.0 { 0.8 } else { 0.2 })), 0.0), 45.0);
    }

    #[test]
    fn past_what_stood_in_the_way_it_turns_back_bit_by_bit() {
        assert_eq!((eased(45.0, 0.0), eased(-25.0, 12.0)), (45.0, -25.0), "aside at once");
        assert_eq!((eased(0.0, 45.0), eased(0.0, -45.0)), (30.0, -30.0));
        assert_eq!((eased(25.0, 30.0), eased(0.0, 15.0), eased(0.0, 0.0)), (25.0, 0.0, 0.0));
    }

    #[test]
    fn it_goes_around_things_without_turning_its_head_for_it() {
        let once = |yaw: f64, ahead: f64| gaze(yaw, ahead, &mut 0.0);
        assert_eq!([once(10.0, 10.0), once(25.0, 10.0), once(40.0, 10.0)], [10.0, 25.0, 40.0], "along the way, give or take");
        assert_eq!([once(80.0, 10.0), once(55.0, 10.0), once(-80.0, 10.0)], [-10.0, 10.0, 10.0], "aside with the keys");
        for yaw in [-170.0, -95.0, -50.0, 3.0, 60.0, 130.0, 179.0] {
            let view = once(yaw, 0.0);
            assert!((turn(view, yaw) / 45.0).fract().abs() < 1e-9 && view.abs() <= 45.0, "the keys lead exactly there: {yaw} {view}");
        }
    }

    #[test]
    fn the_view_does_not_go_to_and_fro_between_two_ways_to_hold_it() {
        let mut leans = 0.0;
        let views: Vec<f64> = [24.0, 20.0, 25.0, 19.0, 26.0].iter().map(|ahead| gaze(0.0, *ahead, &mut leans)).collect();
        assert_eq!(views, [0.0; 5]);
        assert_eq!(gaze(0.0, 50.0, &mut leans), 45.0);
        let views: Vec<f64> = [24.0, 20.0, 25.0, 19.0, 26.0].iter().map(|ahead| gaze(0.0, *ahead, &mut leans)).collect();
        assert_eq!(views, [45.0; 5], "and the one it holds it keeps");
    }
}
