//! Going out of its way for an effigy or a note: a little on the way to somewhere, and as far as it takes when there is nothing else to
//! do.

use super::{Goal, Sight, WELL};
use crate::bridge::model::Place;

/// How many centimetres along the ground one up or down to it is worth: it may have to climb.
const STEEP: f64 = 3.0;
/// How much longer one may make the walk to where a mission leads.
const ADDS: f64 = 6_000.0;

/// The nearest of them no further off than `most`, that makes the walk `to` somewhere not much longer. (On its way to one that one
/// only gets nearer, and the detour smaller: it does not turn round half-way.)
pub fn next(sight: &Sight, to: Option<Place>, most: f64) -> Option<Goal> {
    if sight.me.health <= WELL || sight.me.load >= 1.0 {
        return None;
    }
    let far = |at: Place| sight.off(at) + (at.z - sight.me.at.z).abs() * STEEP;
    let adds = |at: Place| to.map_or(0.0, |to| far(at) + sight.roads.far(at, to) - sight.off(to));
    let near = sight.prizes.iter().filter(|one| !(sight.aside)(&one.name) && far(one.at) < most && adds(one.at) < ADDS);
    near.min_by(|a, b| far(a.at).total_cmp(&far(b.at))).map(|one| Goal::Collect(one.name.clone(), one.at))
}
