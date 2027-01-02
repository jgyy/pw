//! Going after a boss out in the land: to where it is, its Pals got ready for it, and at it.

use std::time::Duration;

use super::super::senses::{Me, Other};
use super::super::walk::Progress;
use super::super::wilds::chiefs::BOSS;
use super::super::{pals, Player, Step};
use crate::bridge::model::Place;
use crate::bridge::BridgeError;
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.bosses");

/// How far from its place a boss walks about, how near that place the character goes, and from how near it begins with it.
const ABOUT: (f64, f64, f64) = (7000.0, 300.0, 1000.0);
/// From how many sides its place is looked at when it is not to be seen, and from how far off.
const SIDES: u32 = 4;
/// See [`SIDES`].
const ROUND: f64 = 1500.0;
/// How long it leaves the place of one alone that is not there: one that was beaten is back after a while.
const GONE: Duration = Duration::from_secs(3600);

/// The boss that is at this place, of those to be seen.
fn there<'a>(all: impl Iterator<Item = &'a Other>, place: Place) -> Option<&'a Other> {
    all.filter(|o| !o.owned && o.kind.starts_with(BOSS) && o.at.flat(place) < ABOUT.0).min_by(|a, b| a.at.flat(place).total_cmp(&b.at.flat(place)))
}

/// Where the place of a boss is looked at from: the place itself first, and then from one side after the other.
fn side(place: Place, looked: u32) -> Place {
    if looked == 0 {
        return place;
    }
    let (sin, cos) = (f64::from(looked) * 360.0 / f64::from(SIDES)).to_radians().sin_cos();
    Place { x: place.x + cos * ROUND, y: place.y + sin * ROUND, z: place.z }
}

impl Player {
    /// Goes to where a boss is, and begins with it. (Once it fights, it is fought as anybody else who does.)
    pub(in crate::play) fn go_for(&mut self, me: &Me, name: &str, place: Place) -> Result<Step, BridgeError> {
        let boss = there(self.near.0.iter().chain(&self.afar), place).cloned();
        let Some(boss) = boss else {
            // (It comes out a while after somebody has come near, and may be behind something: the place is looked at from all sides.)
            let looked = self.tries.get(name).copied().unwrap_or(0);
            match self.walker.to(&self.bridge, me, side(place, looked), ABOUT.1)? {
                Progress::Walking => {}
                // (It may be behind a door there.)
                Progress::There if looked == 0 => match self.gate(place)? {
                    Some(gate) if gate.alive => return self.go_in(me, name, &gate),
                    Some(_) => self.put_aside_for(name, "it is not back in its realm yet", GONE),
                    None => drop(self.tries.insert(name.to_string(), 1)),
                },
                Progress::Stuck if looked == 0 => self.put_aside_for(name, "no way leads there", GONE),
                Progress::There | Progress::Stuck if looked < SIDES => {
                    self.tries.insert(name.to_string(), looked + 1);
                }
                _ => {
                    self.tries.remove(name);
                    self.put_aside_for(name, "it is not there now", GONE);
                }
            }
            return Ok(Step::Acted);
        };
        if self.drilled.as_deref() != Some(boss.id.as_str()) {
            log_info!(LOG, "the {} of level {} is {:.0} m off, with {:.0} health", boss.kind, boss.level, me.at.far(boss.at) / 100.0, boss.health);
            self.drilled = Some(boss.id.clone());
            self.duel.worth = self.drill(&boss.kind)?;
        }
        if me.at.far(boss.at) < ABOUT.2 || boss.fights && me.at.far(boss.at) < pals::ATTACK {
            return self.defend(me, &boss);
        }
        if self.walker.to(&self.bridge, me, boss.at, ABOUT.2 * 0.8)? == Progress::Stuck {
            self.put_aside_for(name, "it cannot be got to", GONE);
        }
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_place_is_looked_at_from_all_sides() {
        let place = Place { x: 100.0, y: 200.0, z: 300.0 };
        assert_eq!(side(place, 0), place);
        let all: Vec<Place> = (1..=SIDES).map(|looked| side(place, looked)).collect();
        assert!(all.iter().all(|at| (at.flat(place) - ROUND).abs() < 1.0));
        assert!(all[0].flat(all[2]) > ROUND * 1.9, "the other side");
    }

    #[test]
    fn the_boss_is_the_one_near_its_place() {
        let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
        let one = |kind: &str, x: f64, owned: bool| Other { kind: kind.into(), at: at(x), owned, ..Other::default() };
        let all = [one("Deer", 10.0, false), one("BOSS_Deer", 20.0, true), one("BOSS_Deer", 900.0, false), one("BOSS_Deer", 9000.0, false)];
        assert_eq!(there(all.iter(), at(0.0)).map(|o| o.at.x), Some(900.0), "neither its own nor one of another place");
        assert!(there(all.iter(), at(50_000.0)).is_none());
    }
}
