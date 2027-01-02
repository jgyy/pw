//! What the bot remembers from one run to the next: `memory.json` in its state folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::{lenient, JsonExt};
use crate::bridge::model::Place;
use crate::log_warning;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.memory");

/// What is remembered.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    /// the world this is about
    #[serde(deserialize_with = "lenient::string")]
    pub world: String,
    /// where the camp is (its Palbox)
    #[serde(deserialize_with = "camp", skip_serializing_if = "Option::is_none")]
    pub camp: Option<Place>,
    /// where the character died last and what it carried still lies
    #[serde(deserialize_with = "camp", skip_serializing_if = "Option::is_none")]
    pub grave: Option<Place>,
    /// how often the character died
    #[serde(deserialize_with = "lenient::int")]
    pub deaths: i64,
    /// who it went to see whether they have something to be done, and when (in seconds since 1970)
    #[serde(deserialize_with = "met")]
    pub met: BTreeMap<String, i64>,
    /// what did not go well, and until when it is left aside (in seconds since 1970)
    #[serde(deserialize_with = "met")]
    pub aside: BTreeMap<String, i64>,
    /// where it got stuck, and how often (`-350900 268500`)
    #[serde(deserialize_with = "met")]
    pub hard: BTreeMap<String, i64>,
    /// what lay in the camp's chests when it was last there, by the names in small letters: out in the land nobody tells it
    #[serde(deserialize_with = "met")]
    pub stored: BTreeMap<String, i64>,
    /// where it is kept
    #[serde(skip)]
    file: PathBuf,
}

/// A place: none where it is missing or something else.
fn camp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Place>, D::Error> {
    Ok(lenient::Obj::<Place>::deserialize(d)?.0)
}

/// Who was met, or what is left aside, and when: nothing where it is missing or something else.
fn met<'de, D: serde::Deserializer<'de>>(d: D) -> Result<BTreeMap<String, i64>, D::Error> {
    let all = serde_json::Value::deserialize(d)?;
    Ok(all.as_object().into_iter().flatten().map(|(who, at)| (who.clone(), at.int())).collect())
}

/// How near two places where it got stuck count as one, and how often it got stuck there for it to keep away from then on.
const HARD: (f64, i64) = (600.0, 2);

/// The place written in a key of [`Memory::hard`].
fn written(key: &str) -> Option<Place> {
    let (x, y) = key.split_once(' ')?;
    Some(Place { x: x.parse().ok()?, y: y.parse().ok()?, z: 0.0 })
}

impl Memory {
    /// Notes that it got stuck at a place.
    pub fn stuck(&mut self, at: Place) {
        let near = self.hard.keys().find(|key| written(key).is_some_and(|other| other.flat(at) < HARD.0)).cloned();
        *self.hard.entry(near.unwrap_or_else(|| format!("{:.0} {:.0}", at.x, at.y))).or_insert(0) += 1;
        self.save();
    }

    /// Where it got stuck more than once, and how often.
    pub fn hard(&self) -> Vec<(Place, i64)> {
        self.hard.iter().filter(|(_, times)| **times >= HARD.1).filter_map(|(key, times)| Some((written(key)?, *times))).collect()
    }

    /// Reads what is remembered in `state_dir`; nothing where there is no file, or none that can be read.
    pub fn load(state_dir: &Path) -> Memory {
        let file = state_dir.join("memory.json");
        let read = std::fs::read(&file).ok().map(|raw| serde_json::from_slice::<Memory>(&raw));
        let memory = match read {
            Some(Ok(memory)) => memory,
            Some(Err(e)) => {
                log_warning!(LOG, "could not read {} ({e}): starting afresh", file.display());
                Memory::default()
            }
            None => Memory::default(),
        };
        Memory { file, ..memory }
    }

    /// Begins with a world: what is remembered of another, or of one of the same name before this one was made, is
    /// forgotten.
    pub fn begin(&mut self, world: &str, made: bool) {
        if made || !self.world.is_empty() && self.world != world {
            *self = Memory { file: std::mem::take(&mut self.file), ..Memory::default() };
        }
        self.world = world.to_string();
        self.save();
    }

    /// Writes it down (by a file of its own put in place, so that a stop half-way leaves the old one).
    pub fn save(&self) {
        let tmp = self.file.with_extension("new");
        let written = serde_json::to_string_pretty(self).map_err(std::io::Error::from).and_then(|text| std::fs::write(&tmp, text)).and_then(|()| std::fs::rename(&tmp, &self.file));
        if let Err(e) = written {
            log_warning!(LOG, "could not write {}: {e}", self.file.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_remembered_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let mut memory = Memory::load(dir.path());
        assert_eq!((memory.camp, memory.deaths), (None, 0));
        memory.camp = Some(Place { x: 1.0, y: 2.0, z: 3.0 });
        memory.met.insert("Sub_Farmer01".into(), 7);
        memory.aside.insert("Grass_5".into(), 9);
        memory.save();
        assert_eq!(Memory::load(dir.path()), memory);
        std::fs::write(dir.path().join("memory.json"), r#"{"camp": 7, "deaths": "3"}"#).unwrap();
        let odd = Memory::load(dir.path());
        assert_eq!((odd.camp, odd.deaths), (None, 3));
    }

    #[test]
    fn where_it_got_stuck_twice_it_keeps_away_from() {
        let dir = tempfile::tempdir().unwrap();
        let mut memory = Memory::load(dir.path());
        let at = |x: f64| Place { x, y: -20.4, z: 7.0 };
        memory.stuck(at(100.0));
        memory.stuck(at(9000.0));
        assert!(memory.hard().is_empty());
        memory.stuck(at(400.0));
        assert_eq!(Memory::load(dir.path()).hard(), [(Place { x: 100.0, y: -20.0, z: 0.0 }, 2)]);
    }

    #[test]
    fn another_world_begins_with_nothing_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let mut memory = Memory { deaths: 2, ..Memory::load(dir.path()) };
        memory.begin("palbot", false);
        assert_eq!((memory.world.as_str(), memory.deaths), ("palbot", 2), "what was there before is about it");
        memory.begin("palbot", false);
        assert_eq!(memory.deaths, 2);
        memory.begin("palbot", true);
        assert_eq!(memory.deaths, 0, "made anew");
        memory.deaths = 1;
        memory.begin("other", false);
        assert_eq!(Memory::load(dir.path()), memory);
        assert_eq!((memory.world.as_str(), memory.deaths), ("other", 0));
    }
}
