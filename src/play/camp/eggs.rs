//! The base's incubator: an egg that was found out in the land is put into it, kept warm until somebody hatches, and who that is comes
//! along. It is the only way to some kinds, and a large egg holds a strong one.

use std::time::Duration;

use serde_json::{json, Value};

use super::super::goals::pack::EGG;
use super::super::senses::{Bag, Me};
use super::super::{pause, soon, Player, Step};
use super::{Building, LOG};
use crate::base::JsonExt;
use crate::bridge::model::reference;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_info;

/// The building, and the part of it that holds the egg.
pub const NEST: &str = "HatchingPalEgg";
/// How long what is done there takes to show, in milliseconds.
const TAKES: u64 = 2500;
/// How long the key is held to take out who has hatched, and how long until it is shown who that is, in milliseconds.
const HOLDS: u64 = 2200;
/// See [`HOLDS`].
const SHOWN: u64 = 700;
/// For how long it is left alone once no egg goes in: there is none, or none that it takes.
const NONE_LEFT: Duration = Duration::from_secs(1200);

/// How it stands at the incubator.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Nest {
    /// there is none that could be told of
    #[default]
    None,
    /// there is no egg in it
    Empty,
    /// there is one, which is not hatched yet
    Warm,
    /// somebody has hatched
    Hatched,
}

impl Nest {
    /// How it stands with so many eggs in it, and its work `done` or not.
    fn read(eggs: i64, done: bool) -> Nest {
        match (eggs, done) {
            (_, true) => Nest::Hatched,
            (0, false) => Nest::Empty,
            _ => Nest::Warm,
        }
    }
}

/// How it stands at the first incubator of the base that is finished, when it has one.
pub fn look(bridge: &Bridge, buildings: &[Building]) -> Result<Nest, BridgeError> {
    let Some(nest) = buildings.iter().find(|one| one.what == NEST && one.done) else { return Ok(Nest::None) };
    let Some(model) = reference(&bridge.get(&nest.id, &["MapObjectModel.ConcreteModel"])?[0]) else { return Ok(Nest::None) };
    let object = |of: &str, function: &str, args: Value| Ok::<_, BridgeError>(reference(&bridge.call(of, function, args)?["return"]));
    let Some(module) = object(&model, "GetItemContainerModule", Value::Null)? else { return Ok(Nest::None) };
    let Some(container) = object(&module, "GetContainer", Value::Null)? else { return Ok(Nest::None) };
    let mut eggs = 0;
    for slot in bridge.get(&container, &["ItemSlotArray"])?[0].list().iter().filter_map(reference) {
        eggs += bridge.get(&slot, &["StackCount"])?[0].int();
    }
    let done = match object(&model, "GetWorkProgress", json!({ "SlotIndex": 0 }))? {
        Some(work) => bridge.call(&work, "IsCompleted", Value::Null)?["return"].flag(),
        None => false,
    };
    Ok(Nest::read(eggs, done && eggs > 0))
}

impl Player {
    /// Puts an egg into the incubator, or takes out who has hatched in it.
    pub(in crate::play) fn hatch(&mut self, me: &Me, nest: &Building) -> Result<Step, BridgeError> {
        if !self.at_it(me, nest)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        let now = || look(&bridge, std::slice::from_ref(nest));
        let before = now()?;
        if before == Nest::Empty {
            // (As dragging it there from the pack does. Of those in the pack the first: each of them will have its turn.)
            let egg = Bag::look(&bridge, me)?.slots.into_iter().find(|slot| slot.item.starts_with(EGG) && slot.count > 0);
            if let Some(egg) = egg {
                let what = egg.item.clone();
                self.put_into(nest, &[(egg.id, 1)])?;
                if soon(TAKES, || Ok(now()? != Nest::Empty))? {
                    log_info!(LOG, "has put the {what} into the incubator");
                } else {
                    self.tell_screen(&format!("the {what} does not go into the incubator"))?;
                    self.put_aside_for(NEST, "no egg goes into it", NONE_LEFT);
                }
            } else {
                self.put_aside_for(NEST, "there is no egg to put into it", NONE_LEFT);
            }
        } else {
            // (The key is held for it, as at the door of a tower: a tap does nothing.)
            self.bridge.input(&[Input::Stop, Input::Hold("F", HOLDS)])?;
            let out = soon(TAKES, || Ok(now()? != before))?;
            self.bridge.input(&[Input::Stop])?;
            if out {
                log_info!(LOG, "has taken out who hatched in the incubator");
                // (It is shown then who that is.)
                pause(SHOWN);
            } else {
                self.tell_screen("nobody comes out of the incubator")?;
                self.tried(NEST, 3, "nobody comes out of it");
            }
        }
        self.close()?;
        (self.camp.1, self.weighed) = (None, None);
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_known_how_it_stands_with_the_egg() {
        assert_eq!([(0, false), (1, false), (1, true)].map(|(eggs, done)| Nest::read(eggs, done)), [Nest::Empty, Nest::Warm, Nest::Hatched]);
    }
}
