//! What is collected all over the world and counts for the achievements: the effigies, each kind for itself, and the notes. Each
//! lies where it lies from the beginning, and is gone for good once it is taken.

use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError};
use crate::play::gather;
use crate::play::senses::Me;

/// What of all that lies about in the world is collected.
pub const COLLECTED: [&str; 2] = ["Relic", "Note"];
/// How far about the character all of the world is.
const WORLD: f64 = 2.0e6;
/// How many of them are thought about, the nearest.
const MANY: usize = 60;

/// An effigy or a note that was not taken yet.
#[derive(Debug, Clone, PartialEq)]
pub struct Prize {
    /// what it goes by, for it has no name: what it is, and where
    pub name: String,
    /// where it is
    pub at: Place,
}

impl Prize {
    /// What lies at a place.
    pub fn new(what: &str, at: Place) -> Prize {
        Prize { name: format!("{what} {:.0} {:.0}", at.x, at.y), at }
    }
}

/// The nearest of those not taken yet.
pub fn prizes(bridge: &Bridge, me: &Me) -> Result<Vec<Prize>, BridgeError> {
    let mut all = gather::about(bridge, me.at, WORLD, &COLLECTED)?;
    all.retain(|find| COLLECTED.contains(&find.gives));
    all.sort_by(|a, b| me.at.flat(a.at).total_cmp(&me.at.flat(b.at)));
    Ok(all.iter().take(MANY).map(|find| Prize::new(find.gives, find.at)).collect())
}
