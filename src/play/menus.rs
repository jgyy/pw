//! The menus before the world: from the title to the bot's own world, which is made when there is none.
//!
//! The menus are told apart by their (English) texts, and their buttons pressed through the function a click calls.
//! No other world is ever entered, changed or deleted.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::Step;
use crate::base::{named, JsonExt};
use crate::bridge::model::{button, says, Widget};
use crate::bridge::{Bridge, BridgeError, Input};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.menus");

/// The list of the worlds on this computer.
const WORLDS: &str = "first:PalUILocalWorldSelectBase";
/// The text shown while a world loads.
const LOADING: &str = "Now Loading...";

/// The way through the menus.
#[derive(Debug, Default)]
pub struct Menus {
    /// what was pressed last
    pressed: String,
    /// when the world was told to start
    entered: Option<Instant>,
    /// since when the list of worlds has shown none of the bot's
    missing: Option<Instant>,
    /// whether the world was made on this way through the menus
    made: bool,
    /// how often it asked for an easier world
    eased: u32,
}

/// How hard the world is that it makes, in the game's word for it; what the setting is called; the arrow that makes it easier, by its
/// name; the class of the button on that; and how often that is pressed at the most.
const EASE: (&str, &str, &str, &str, u32) = ("Casual", "Difficulty", "WBP_OptionSettings_ListContentLArrow", "WBP_PalCommonButton_C", 6);

/// The button that makes the world to be made a step easier.
fn easier(ui: &[Widget]) -> Option<&Widget> {
    let arrow = ui.iter().position(|w| w.name == EASE.2)?;
    ui.iter().find(|w| usize::try_from(w.within).is_ok_and(|up| up == arrow) && w.class == EASE.3)
}

/// How long the list of worlds is given to settle on the one chosen.
const SETTLE: u64 = 1500;
/// How long the bot's world must be missing from the list before it is made (the list fills a moment after it opens).
const MISSING: Duration = Duration::from_secs(3);
/// How long a world may take to begin loading once it was told to start.
const BEGIN: Duration = Duration::from_secs(40);

/// What a scene says that can be left out, and how long the key for that is held, in milliseconds.
const SKIP: (&str, u64) = ("] Skip", 2500);
/// The sign that shows which key something is done with, where its picture is, and how the names of the pictures begin.
const KEY: (&str, &str, &str) = ("WBP_PlayerInputKeyGuideIcon_C", "Image_32.Brush.ResourceObject", "T_KeyGuide_Keyboard_");
/// What the pictures call keys that the game calls something else.
const CALLED: [(&str, &str); 4] = [("Space", "SpaceBar"), ("Esc", "Escape"), ("Shift", "LeftShift"), ("Ctrl", "LeftControl")];

/// The sign of the key that goes with the first text that has `part` in it: the one in the same part of the screen.
fn sign<'a>(ui: &'a [Widget], part: &str) -> Option<&'a Widget> {
    let of = ui.iter().position(|w| w.text.contains(part))?;
    let above = |at: usize| std::iter::successors(Some(at), |at| usize::try_from(ui[*at].within).ok().filter(|up| up < at)).collect::<Vec<_>>();
    let own = above(of);
    let apart = |at: usize| above(at).iter().find_map(|up| own.iter().position(|o| o == up)).unwrap_or(usize::MAX);
    ui.iter().enumerate().filter(|(_, w)| w.class == KEY.0).min_by_key(|(at, _)| apart(*at)).map(|(_, w)| w)
}

/// The key a picture of one stands for.
fn key(picture: &str) -> Option<&str> {
    let name = picture.strip_prefix(KEY.2)?;
    Some(CALLED.iter().find(|(shown, _)| *shown == name).map_or(name, |(_, key)| key))
}

/// Leaves out the scene that is played, when the game offers that.
pub fn skip(bridge: &Bridge) -> Result<(), BridgeError> {
    let ui = bridge.ui()?;
    let Some(sign) = sign(&ui, SKIP.0) else { return Ok(()) };
    let picture = bridge.get(&sign.id, &[KEY.1])?;
    let Some(key) = key(picture[0]["name"].s()) else {
        log_info!(LOG, "the scene can be left out, but with which key? {}", picture[0]);
        return Ok(());
    };
    log_info!(LOG, "leaving out the scene, with {key}");
    bridge.input(&[Input::Hold(named(key), SKIP.1)])?;
    super::pause(SKIP.1);
    Ok(())
}

/// Whether the screen shows that something loads.
pub fn loading(ui: &[Widget]) -> bool {
    says(ui, LOADING)
}

/// What to do in a menu.
#[derive(Debug, PartialEq, Eq)]
enum Do {
    /// press the button with this text
    Press(&'static str),
    /// choose the bot's world in the list
    Choose,
    /// start the world chosen
    Enter,
    /// write the new world's name
    NameWorld,
    /// write the character's name
    NameCharacter,
    /// make the new world a step easier
    Ease,
    /// nothing yet
    Wait,
}

/// What to do on this screen: `pressed` was pressed last, `chosen` is the world chosen in the list.
fn decide(ui: &[Widget], world: &str, pressed: &str, chosen: &str) -> Do {
    let shows = |text: &str| says(ui, text);
    if loading(ui) {
        Do::Wait
    } else if shows("Yes") && shows("No") {
        // (Only a question that the bot's own press brought up is agreed to.)
        if ["OK", "Start Game", "Confirm"].contains(&pressed) {
            Do::Press("Yes")
        } else {
            Do::Press("No")
        }
    } else if ui.iter().any(|w| w.class.contains("NameWindow")) || shows("Confirm") && shows("Cancel") {
        if pressed == "name" {
            Do::Press("Confirm")
        } else {
            Do::NameWorld
        }
    } else if ui.iter().any(|w| w.class.contains("PlayerNameEdit")) {
        if pressed == "character" {
            Do::Press("Confirm")
        } else {
            Do::NameCharacter
        }
    } else if shows("CHARACTER CREATION") {
        // (The window for the name opens over it by itself, a moment later; without it the character has no name.)
        if pressed == "Confirm" {
            Do::Press("Start Game")
        } else {
            Do::Wait
        }
    } else if shows("Create New World") {
        if chosen == world {
            Do::Enter
        } else if shows(world) {
            Do::Choose
        } else {
            Do::Press("Create New World")
        }
    } else if shows(EASE.1) && !shows(EASE.0) {
        Do::Ease
    } else if shows("OK") {
        Do::Press("OK")
    } else if shows("Start Game") {
        Do::Press("Start Game")
    } else {
        Do::Wait
    }
}

/// What is done on the screen a dead character sees.
#[derive(Debug, PartialEq, Eq)]
pub enum Rise {
    /// press the button with this text
    Press(&'static str),
    /// rise at this place (an icon on the map)
    At(String),
    /// nothing yet
    Wait,
}

/// Where a dead character may rise, by the class of the icon on the map, the best first: at its camp, where the world
/// began for it, at a statue it knows.
const PLACES: [&str; 3] = ["WBP_Map_IconCamp_C", "WBP_WorldMap_Icon_Respawn_C", "WBP_Map_IconFTTower_C"];

/// How a dead character comes back: it asks to, chooses the place on the map that opens, and agrees.
pub fn rise(ui: &[Widget]) -> Rise {
    if says(ui, "Yes") && says(ui, "No") {
        return Rise::Press("Yes");
    }
    if ui.iter().any(|w| w.class == "WBP_Map_Base_C") {
        let icon = PLACES.iter().find_map(|class| ui.iter().find(|w| w.class == *class));
        return icon.map_or(Rise::Wait, |w| Rise::At(w.id.clone()));
    }
    ["Respawn", "OK"].into_iter().find(|text| says(ui, text)).map_or(Rise::Wait, Rise::Press)
}

/// Presses the button with a text; whether there was one.
pub fn press(bridge: &Bridge, ui: &[Widget], text: &str) -> Result<bool, BridgeError> {
    let Some(found) = button(ui, text) else { return Ok(false) };
    bridge.call(&found.id, "HandleButtonClicked", Value::Null)?;
    Ok(true)
}

impl Menus {
    /// Whether a world was told to start and never began to load: nothing but another start of the game helps then.
    pub fn jammed(&self) -> bool {
        self.entered.is_some_and(|at| at.elapsed() > BEGIN)
    }

    /// Whether the world was made on this way through the menus.
    pub fn made(&self) -> bool {
        self.made
    }

    /// Takes one step towards the world called `world` (with a character called `name`, where it has to be made).
    pub fn step(&mut self, bridge: &Bridge, ui: &[Widget], world: &str, name: &str) -> Result<Step, BridgeError> {
        let chosen = match bridge.get(WORLDS, &["Selected World Name"]) {
            Ok(v) => v[0].s().to_string(),
            Err(BridgeError::Refused(_)) => String::new(),
            Err(e) => return Err(e),
        };
        let what = match decide(ui, world, &self.pressed, &chosen) {
            // (A world harder than it should be is better than none.)
            Do::Ease if self.eased >= EASE.4 || easier(ui).is_none() => Do::Press("OK"),
            what => what,
        };
        // (Told to start a second time before it has begun to load, the game jams and starts no world any more.)
        if what == Do::Enter && self.entered.is_some() {
            return Ok(Step::Waited);
        }
        if what != Do::Press("Create New World") {
            self.missing = None;
        } else if self.missing.get_or_insert_with(Instant::now).elapsed() < MISSING {
            return Ok(Step::Waited);
        }
        let done = match &what {
            Do::Wait => {
                self.entered = None;
                return Ok(Step::Waited);
            }
            Do::Enter => {
                super::pause(SETTLE);
                self.entered = Some(Instant::now());
                press(bridge, ui, "Start Game")?.then_some("Enter")
            }
            Do::Press(text) => press(bridge, ui, text)?.then_some(*text),
            Do::Choose => press(bridge, ui, world)?.then_some("world"),
            Do::NameWorld => write(bridge, ui, world)?.then_some("name"),
            Do::NameCharacter => write(bridge, ui, name)?.then_some("character"),
            Do::Ease => {
                self.eased += 1;
                easier(ui).map(|arrow| bridge.call(&arrow.id, "HandleButtonClicked", Value::Null)).transpose()?.map(|_| "easier")
            }
        };
        if let Some(done) = done {
            log_info!(LOG, "{what:?}");
            self.pressed = done.to_string();
            self.made |= what == Do::NameCharacter;
        }
        // (A menu takes a moment to come up.)
        super::pause(700);
        Ok(Step::Acted)
    }
}

/// Writes a text into the box on screen; whether there was one.
fn write(bridge: &Bridge, ui: &[Widget], text: &str) -> Result<bool, BridgeError> {
    let Some(entry) = ui.iter().rfind(|w| w.kind == "input" && w.size.is_some_and(|s| s[0] > 0.0)) else { return Ok(false) };
    bridge.call(&entry.id, "SetText", json!({ "InText": text }))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_for_something_is_read_off_the_sign_beside_it() {
        let one = |class: &str, text: &str, within: i64| Widget { class: class.into(), text: text.into(), within, id: format!("{class} {within}"), ..Widget::default() };
        let ui = [one("Game", "", -1), one("Guide", "", 0), one(KEY.0, "", 1), one("Scene", "", 0), one(KEY.0, "", 3), one("Text", "[Hold] Skip", 3)];
        assert_eq!(sign(&ui, SKIP.0), Some(&ui[4]));
        assert_eq!(sign(&ui[..5], SKIP.0), None);
        assert_eq!((key("T_KeyGuide_Keyboard_F"), key("T_KeyGuide_Keyboard_Space"), key("T_MenuKeyGuide_MouseWheelAxis")), (Some("F"), Some("SpaceBar"), None));
    }

    /// A screen with these texts.
    fn screen(texts: &[&str]) -> Vec<Widget> {
        crate::bridge::model::widgets(&json!(texts.iter().map(|t| json!({"ref": "1.1.1", "kind": "text", "text": t, "at": [0, 0], "size": [9, 9]})).collect::<Vec<_>>()))
    }

    #[test]
    fn the_bot_s_world_is_chosen_before_it_is_started() {
        let worlds = screen(&["Create New World", "palbot", "Start Game"]);
        assert_eq!(decide(&screen(&["Start Game", "Settings"]), "palbot", "", ""), Do::Press("Start Game"));
        assert_eq!(decide(&worlds, "palbot", "Start Game", ""), Do::Choose);
        assert_eq!(decide(&worlds, "palbot", "world", "palbot"), Do::Enter);
        assert_eq!(decide(&screen(&["Now Loading...", "Start Game"]), "palbot", "", ""), Do::Wait);
    }

    #[test]
    fn a_world_is_made_when_there_is_none_of_the_name() {
        assert_eq!(decide(&screen(&["Create New World", "mine", "Start Game"]), "palbot", "", "mine"), Do::Press("Create New World"));
        assert_eq!(decide(&screen(&["Confirm", "Cancel"]), "palbot", "Create New World", ""), Do::NameWorld);
        assert_eq!(decide(&screen(&["Confirm", "Cancel"]), "palbot", "name", ""), Do::Press("Confirm"));
    }

    #[test]
    fn the_world_it_makes_is_an_easy_one() {
        let settings = |now: &str| screen(&["World Settings", "Difficulty", now, "OK", "Cancel", "Start Game"]);
        assert_eq!(decide(&settings("Normal"), "palbot", "Confirm", ""), Do::Ease);
        assert_eq!(decide(&settings("Casual"), "palbot", "easier", ""), Do::Press("OK"));
        let one = |name: &str, class: &str, within: i64| Widget { name: name.into(), class: class.into(), within, ..Widget::default() };
        let ui = [one("WBP_OptionSettings_ListContentRArrow", "", -1), one("a", EASE.3, 0), one(EASE.2, "", -1), one("dummy", "Button", 2), one("b", EASE.3, 2)];
        assert_eq!(easier(&ui).map(|w| w.name.as_str()), Some("b"));
        assert_eq!(easier(&ui[..2]), None);
    }

    #[test]
    fn the_character_is_named_before_it_starts() {
        let creation = screen(&["CHARACTER CREATION", "Start Game"]);
        let mut naming = screen(&["CHARACTER CREATION", "Start Game", "Confirm"]);
        naming[2].class = "WBP_CharaCre_PlayerNameEdit_C".into();
        assert_eq!(decide(&creation, "palbot", "Yes", ""), Do::Wait, "the window for the name is not there yet");
        assert_eq!(decide(&naming, "palbot", "Yes", ""), Do::NameCharacter);
        assert_eq!(decide(&naming, "palbot", "character", ""), Do::Press("Confirm"));
        assert_eq!(decide(&creation, "palbot", "Confirm", ""), Do::Press("Start Game"));
    }

    #[test]
    fn the_dead_rise_at_the_camp() {
        let icon = |id: &str, class: &str| json!({"ref": id, "kind": "other", "class": class, "text": "", "at": [0, 0], "size": [9, 9]});
        let map = |icons: &[Value]| {
            let mut all = vec![icon("1.1.1", "WBP_Map_Base_C"), json!({"ref": "2.2.2", "kind": "text", "text": "Respawn", "at": [0, 0], "size": [9, 9]})];
            all.extend(icons.iter().cloned());
            crate::bridge::model::widgets(&json!(all))
        };
        assert_eq!(rise(&screen(&["DEFEAT", "Respawn"])), Rise::Press("Respawn"));
        assert_eq!(rise(&map(&[])), Rise::Wait, "the button under the map does nothing any more");
        let (start, camp) = (icon("3.3.3", "WBP_WorldMap_Icon_Respawn_C"), icon("4.4.4", "WBP_Map_IconCamp_C"));
        assert_eq!(rise(&map(std::slice::from_ref(&start))), Rise::At("3.3.3".into()));
        assert_eq!(rise(&map(&[start, camp])), Rise::At("4.4.4".into()));
        assert_eq!(rise(&screen(&["Respawn here?", "Yes", "No"])), Rise::Press("Yes"));
    }

    #[test]
    fn only_its_own_questions_are_agreed_to() {
        assert_eq!(decide(&screen(&["Delete this world?", "Yes", "No"]), "palbot", "", ""), Do::Press("No"));
        assert_eq!(decide(&screen(&["Yes", "No"]), "palbot", "OK", ""), Do::Press("Yes"));
    }
}
