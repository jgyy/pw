//! Where a sphere is thrown, and a blow struck: at the middle of a Pal's body, which for one that flies is a good way over where the
//! game says that it is (that stays on the ground, and only its body is lifted off it), and where that will be when the sphere gets there.

use serde_json::{json, Value};

use super::super::senses::Other;
use super::super::Player;
use crate::base::{JsonExt, FASTER};
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, BridgeError};

/// How far down it looks at the most to aim, in degrees.
const STEEP: f64 = -35.0;
/// Over how long it is measured how fast a Pal goes, in seconds.
const LATELY: f64 = 0.15;
/// How far up among the bones of a Pal the middle of its body is, as a share of them: many of them are in its legs; and the lowest of
/// it that is to be hit.
const BODY: (f64, f64) = (0.65, 0.1);
/// How high the feet of a Pal's body are over where the game says that it is: that is as good as nothing, but for those that fly.
pub(in crate::play) const LIFT: &str = "Mesh.RelativeLocation.Z";
/// How many bones are looked at, at the most, and how far off the first of them, which is at its feet, one is to count.
const BONES: (i64, f64) = (160, 3.0);

/// Where to look from `eye` (yaw and pitch) for the crosshair to be on the middle of what stands at `at`. (The game
/// throws at what the crosshair is on, and a sphere falls but a hand's breadth on its way: aimed any higher it flies
/// over the small ones.)
pub(in crate::play) fn aim(eye: Place, at: Place) -> [f64; 2] {
    [eye.yaw(at), eye.pitch(at, 0.0).max(STEEP)]
}

/// How fast something goes along each way, in centimetres a second of the game's, by where it has been lately and when: what the game
/// says of that itself is nothing at all while a Pal leaps at somebody. What is too long ago to count is forgotten.
pub(in crate::play) fn speed(been: &mut Vec<(f64, Place)>) -> Place {
    let Some((now, at)) = been.last().copied() else { return Place::default() };
    been.retain(|(then, _)| now - then <= LATELY);
    let (then, from) = been[0];
    let took = (now - then) * FASTER as f64;
    if took < LATELY / 2.0 {
        return Place::default();
    }
    Place { x: (at.x - from.x) / took, y: (at.y - from.y) / took, z: (at.z - from.z) / took }
}

/// How high a Pal's body is over where that is fixed to what the game moves about: how high that is itself changes as it flies.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(in crate::play) struct Body {
    /// the middle of it
    pub middle: f64,
    /// the lowest of it that is to be hit
    pub low: f64,
}

/// A Pal's body, by how high each of its bones is, the one at its feet first.
fn body(bones: &[f64]) -> Body {
    let Some(first) = bones.first() else { return Body::default() };
    let mut up: Vec<f64> = bones.iter().map(|bone| bone - first).filter(|up| up.abs() > BONES.1).collect();
    up.sort_by(f64::total_cmp);
    let at = |share: f64| up.get((up.len() as f64 * share) as usize).copied().unwrap_or(0.0);
    Body { middle: at(BODY.0), low: at(BODY.1) }
}

impl Player {
    /// Where a Pal is by the game, and how high over that the feet of its body are now; none when it is gone.
    pub(in crate::play) fn lifted(&self, id: &str) -> Result<Option<(Place, f64)>, BridgeError> {
        let told = self.bridge.get(id, &["RootComponent.RelativeLocation", LIFT])?;
        Ok(Place::read(&told[0]).map(|at| (at, told[1].float())))
    }

    /// How high the body of a Pal is over its feet. (That is the same for all of its kind.)
    pub(in crate::play) fn body(&mut self, pal: &Other) -> Result<Body, BridgeError> {
        if let Some(known) = self.bodies.get(&pal.kind) {
            return Ok(*known);
        }
        let Some(mesh) = reference(&self.bridge.get(&pal.id, &["Mesh"])?[0]) else { return Ok(Body::default()) };
        let n = self.bridge.call(&mesh, "GetNumBones", Value::Null)?["return"].int().min(BONES.0);
        let names = self.bridge.ask(&(0..n).map(|i| Ask::call(&mesh, "GetBoneName", json!({ "BoneIndex": i }))).collect::<Vec<_>>())?;
        let at = self.bridge.ask(&names.iter().map(|name| Ask::call(&mesh, "GetSocketLocation", json!({ "InSocketName": name["return"] }))).collect::<Vec<_>>())?;
        let bones: Vec<f64> = at.iter().filter_map(|v| Place::read(&v["return"])).map(|at| at.z).collect();
        let body = body(&bones);
        if !bones.is_empty() {
            self.bodies.insert(pal.kind.clone(), body);
        }
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crosshair_is_on_the_pal() {
        let eye = Place { x: 0.0, y: 0.0, z: 100.0 };
        let [yaw, pitch] = aim(eye, Place { x: 0.0, y: 400.0, z: 0.0 });
        assert!((yaw - 90.0).abs() < 1e-6 && (pitch + 14.0362).abs() < 1e-3);
        assert_eq!(aim(eye, Place { x: 0.0, y: 20.0, z: 0.0 })[1], STEEP, "it never looks straight down");
    }

    #[test]
    fn how_fast_a_pal_goes_is_seen_from_where_it_has_been() {
        let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
        let mut been = vec![(0.0, at(-900.0)), (1.0, at(0.0)), (1.05, at(20.0)), (1.1, at(40.0))];
        assert!((speed(&mut been).x - 400.0 / FASTER as f64).abs() < 1e-6, "what was long ago does not count");
        assert_eq!(been.len(), 3);
        assert_eq!((speed(&mut vec![(1.0, at(5.0))]), speed(&mut Vec::new())), (Place::default(), Place::default()), "one look tells nothing");
    }

    #[test]
    fn what_floats_is_aimed_at_where_it_floats() {
        let floats = body(&[100.0, 340.0, 353.0, 372.0, 370.0]);
        assert_eq!((floats.middle, floats.low), (270.0, 240.0), "not at the ground under it");
        let stands = body(&[0.0, 30.0, 31.0, 40.0, 92.0, 93.0, 95.0, 1.0, 200.0]);
        assert!((90.0..100.0).contains(&stands.middle) && stands.low < 40.0, "its body, and not its legs: {stands:?}");
        assert_eq!((body(&[]), body(&[5.0, 5.0])), (Body::default(), Body::default()), "nothing is known of its bones");
    }
}
