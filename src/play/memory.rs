//! What the bot remembers from one run to the next: `memory.json` in its state folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::base::lenient;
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
    /// how many Pals of each kind were caught
    pub caught: BTreeMap<String, u32>,
    /// how often the character died
    #[serde(deserialize_with = "lenient::int")]
    pub deaths: i64,
    /// where it is kept
    #[serde(skip)]
    file: PathBuf,
}

/// A place: none where it is missing or something else.
fn camp<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Place>, D::Error> {
    Ok(lenient::Obj::<Place>::deserialize(d)?.0)
}

impl Memory {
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
        memory.caught.insert("SheepBall".into(), 2);
        memory.save();
        assert_eq!(Memory::load(dir.path()), memory);
        std::fs::write(dir.path().join("memory.json"), r#"{"camp": 7, "deaths": "3"}"#).unwrap();
        let odd = Memory::load(dir.path());
        assert_eq!((odd.camp, odd.deaths), (None, 3));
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
