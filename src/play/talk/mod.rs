//! The missions under way, and the people who give them: it goes to those near by who have something to be done or a reward to
//! give, and talks to whoever a mission leads to until they have no more to say.

pub(super) mod tower;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use self::tower::DOOR;
use super::camp::palbox;
use super::goals::missions::{self, Giver, Mission, Task};
use super::senses::{Bag, Me};
use super::walk::{self, Progress};
use super::{menus, pals, pause, soon, Goal, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.talk");

/// How near somebody the character talks to them.
const TALK: f64 = 200.0;
/// How long it turns to somebody and steps up to them at the most, and how many things they may have to say.
const FACES: (Duration, u32) = (Duration::from_millis(3000), 80);
/// From how far off it looks where somebody really stands, and how far from their mark that may be.
const SEEN: f64 = 3000.0;
/// See [`SEEN`].
const STRAYS: f64 = 500.0;
/// How much higher or lower than the character somebody stands at the most whom it talks to.
const LEVEL: f64 = 160.0;
/// The same of a mission's mark where nobody is seen: what is to be looked at there may lie some way from it.
const MARKED: f64 = 600.0;
/// What the classes of people are called, in part: most are characters like others, but a boss who was beaten is a thing one can talk to.
const PEOPLE: [&str; 2] = ["NPC", "Talkable"];

/// Whether somebody of this class can be talked to.
fn talks(class: &str) -> bool {
    PEOPLE.iter().any(|part| class.contains(part))
}
/// The window where somebody is given a Pal; and in it the button for the first of those that go with the character (the others'
/// names end in a number), who is chosen, and the button that delivers.
const SUBMIT: (&str, &str, &str, &str) = (
    "WBP_QuestPalSubmit_C",
    "WBP_Ingame_QuestSubmit.WBP_BoxPalList_Party.WBP_PalCommonCharacterSlotButton",
    "WBP_Ingame_QuestSubmit.CurrentSelectedIndividualId",
    "WBP_Ingame_QuestSubmit.WBP_CommonButton_Confirm.WBP_PalInvisibleButton",
);
/// The window that shows a Pal from near.
const DETAILS: &str = "WBP_PalStatusPopup_C";
/// The missions that ask for so many kinds of Pals to have been caught, and for so many bosses to have been beaten (their texts
/// tell how many).
const PAYS: [&str; 2] = ["Sub_PaldexReward", "Sub_BossDefeatReward"];
/// How near to somebody it is when it is counted how long it takes to get to them, and how long that may take for somebody who
/// may have something to be done, and for somebody a mission leads to.
const HANGS: (f64, Duration, Duration) = (1500.0, Duration::from_secs(45), Duration::from_secs(120));
/// How far from somebody it stands to talk to them from another side, and how near that place is near enough.
const SIDE: (f64, f64) = (140.0, 80.0);
/// How far it goes to somebody to ask whether they have something to be done, and how many seconds later it asks again: somebody it
/// has done something for, and anybody else.
const ASKS: (f64, i64, i64) = (60_000.0, 3 * 3600, 24 * 3600);
/// Who is there only once so many towers' bosses are beaten.
const LATER: [(&str, i64); 1] = [("Sub_Zoe", 1)];
/// What the window of a talk is called.
pub(super) const TALKS: &str = "TalkWindow";
/// The window of a talk.
const WINDOW: &str = "WBP_TalkWindow_C";
/// What a trader has one choose from.
const SHOP: [&str; 2] = ["Buy", "Leave"];
/// The words by which a question is known that has a price.
const COSTS: [&str; 8] = ["pay", "gold", "coins", "price", "buy", "sell", "trade", "fee"];
/// What the game asks before it takes what a mission wants delivered.
const GIVES: &str = "Once delivered";

/// What it counts under how often it talked to somebody for a mission.
fn said(mission: &str) -> String {
    format!("{mission} said")
}

/// The time now, in seconds since 1970.
pub(super) fn seconds() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64
}

/// Whom to ask for something to be done: those near by who were not met lately, and whose mission is not under way or done; the
/// nearest first, but before them the one it is on its way to, or it would turn round half-way for another.
fn asks(givers: &[Giver], at: Place, goes: Option<&str>, known: impl Fn(&str) -> bool) -> Vec<Mission> {
    let mut near: Vec<&Giver> = givers.iter().filter(|g| at.flat(g.at) < ASKS.0 && !known(g.id)).collect();
    near.sort_by(|a, b| (goes != Some(a.id)).cmp(&(goes != Some(b.id))).then(at.flat(a.at).total_cmp(&at.flat(b.at))));
    near.into_iter().map(|g| Mission { id: g.id, what: String::new(), task: Task::Meet(g.at) }).collect()
}

/// The place beside somebody who stands `at` a place and `faces` some way: before them, and then the next side round.
fn beside(at: Place, faces: f64, side: u32) -> Place {
    let (sin, cos) = (faces + 90.0 * f64::from(side)).to_radians().sin_cos();
    Place { x: at.x + cos * SIDE.0, y: at.y + sin * SIDE.0, z: at.z }
}

/// Takes what was asked for to whom the map marks, or else back to who asked for it, once the pack has all of it: `has` tells
/// how many there are of an item.
fn hand_over(missions: &mut [Mission], marks: &BTreeMap<String, Place>, givers: &[Giver], has: impl Fn(&str) -> i64) {
    for mission in missions {
        let Task::Have(items) = &mission.task else { continue };
        let Some(to) = marks.get(mission.id).copied().or_else(|| givers.iter().find(|g| g.id == mission.id).map(|g| g.at)) else { continue };
        if items.iter().all(|(what, n)| has(what) >= *n) {
            mission.task = Task::Go(to);
        }
    }
}

/// The first number in a text.
fn number(text: &str) -> Option<i64> {
    text.split(|c: char| !c.is_ascii_digit()).find(|part| !part.is_empty())?.parse().ok()
}

impl Player {
    /// Reads the missions under way, and tells in the log of those that are new, and of those done; after them come the people
    /// who may have more.
    pub(super) fn look_to_missions(&mut self, me: &Me, book: missions::Book) -> Result<(), BridgeError> {
        let missions::Book { mut now, over, marks } = book;
        if self.givers.is_none() {
            self.givers = Some(missions::givers(&self.bridge)?);
        }
        let givers = self.givers.as_deref().unwrap_or_default();
        if now.iter().any(|m| matches!(m.task, Task::Have(_))) {
            let bag = Bag::look(&self.bridge, me)?;
            hand_over(&mut now, &marks, givers, |what| bag.count(what));
        }
        // (Who pays for so many is gone to once there are as many.)
        let has = [self.deeds.records.caught.len() as i64, self.deeds.records.bosses];
        let short = |m: &Mission| PAYS.iter().zip(has).any(|(id, has)| m.id == *id && number(&m.what).is_some_and(|asked| asked > has));
        // (Until then it sees to it that there are: bosses it goes after one by one, new kinds it looks for anyway.)
        now.iter_mut().filter(|m| short(m)).for_each(|m| m.task = if m.id == PAYS[1] { Task::Bosses } else { Task::Other });
        if self.names.is_empty() {
            self.names = missions::names(&self.bridge)?;
        }
        missions::shown(&mut now, &self.names);
        let given = |m: &&Mission| !matches!(m.task, Task::Meet(_));
        for done in self.missions.iter().filter(given).filter(|old| !now.iter().any(|m| m.id == old.id)) {
            log_info!(LOG, "mission done: {} ({})", done.id, done.what);
            self.course.clear();
        }
        for new in now.iter().filter(|m| !self.missions.iter().any(|old| old.id == m.id && old.what == m.what)) {
            log_info!(LOG, "mission: {} ({}), {:?}", new.id, new.what, new.task);
            // (Something else is asked now: what was tried before for it does not count any more.)
            if self.missions.iter().any(|old| old.id == new.id) {
                for what in [new.id.to_string(), said(new.id)] {
                    self.tries.remove(&what);
                    self.aside.remove(&what);
                    self.memory.aside.remove(&what);
                }
            }
        }
        let goes = match &self.journey {
            Some(Goal::Go(id, _)) => Some(*id),
            _ => None,
        };
        let lately = |id: &str| seconds() - if over.iter().any(|done| whose(done) == whose(id)) { ASKS.1 } else { ASKS.2 };
        let early = |id: &str| LATER.iter().any(|(who, bosses)| *who == id && self.deeds.records.bosses < *bosses);
        let known = |id: &str| now.iter().any(|m| m.id == id) || over.iter().any(|done| done == id) || early(id) || self.memory.met.get(id).is_some_and(|at| *at > lately(id));
        let more = asks(givers, me.at, goes, known);
        now.extend(more);
        self.missions = now;
        Ok(())
    }

    /// Who stands at a place, or a few steps from it: where they are, and which way they face. (Who is not brought to life yet is kept
    /// 30 m above where they belong.)
    fn person(&self, place: Place) -> Result<Option<(Place, f64)>, BridgeError> {
        let all = self.bridge.find("PalNPC", &["RootComponent.RelativeLocation", "RootComponent.RelativeRotation.Yaw", "bIsPalActiveActor"], None)?;
        let near = all.iter().filter(|who| who.value(2).flag()).filter_map(|who| Some((Place::read(who.value(0))?, who.value(1).float()))).filter(|(at, _)| at.flat(place) < STRAYS);
        Ok(near.min_by(|a, b| a.0.flat(place).total_cmp(&b.0.flat(place))))
    }

    /// Remembers that somebody was asked, if `id` is one of those who may have something to be done.
    fn met(&mut self, id: &'static str) {
        if self.missions.iter().any(|m| m.id == id && matches!(m.task, Task::Meet(_))) {
            self.memory.met.insert(id.to_string(), seconds());
            self.memory.save();
        }
    }

    /// Goes where a mission leads, and talks to who is there until they have no more to say.
    pub(super) fn go_and_talk(&mut self, me: &Me, mission: &'static str, place: Place) -> Result<Step, BridgeError> {
        let who = if me.at.flat(place) < SEEN { self.person(place)? } else { None };
        // (Some are there only once something else was done: who is not to be seen from near by is not gone to.)
        let meets = self.missions.iter().any(|m| m.id == mission && matches!(m.task, Task::Meet(_)));
        if who.is_none() && meets && me.at.flat(place) < SEEN * 0.8 {
            if self.tried(mission, 8, "nobody is there") {
                self.met(mission);
            }
            return Ok(Step::Acted);
        }
        let place = who.map_or(place, |(at, _)| at);
        // (Somebody it does not get to, close as they are, is left for a while: there is enough to do elsewhere.)
        if me.at.flat(place) > HANGS.0 || self.visit.is_none_or(|(id, _)| id != mission) {
            self.visit = Some((mission, Instant::now()));
        } else if self.visit.is_some_and(|(_, since)| since.elapsed() > if meets { HANGS.1 } else { HANGS.2 }) {
            self.visit = None;
            self.walker.stop(&self.bridge)?;
            self.put_aside(mission, "it takes too long to get to them");
            return Ok(Step::Acted);
        }
        // (Not offered a talk where it stood it goes to another side of them, the front first: a counter may be between them.)
        let tries = self.tries.get(mission).copied().unwrap_or(0);
        let side = who.filter(|_| tries > 0).map(|(at, faces)| beside(at, faces, tries - 1));
        // (Right under somebody on a platform it is not with them, nor on the cliff over what a mission wants looked at.)
        let under = (place.z - me.at.z).abs() > if who.is_some() { LEVEL } else { MARKED };
        // (Nor is it on the other side of their wall: nobody talks through that.)
        let close = who.is_some() && !under && me.at.flat(place) <= TALK * 1.5;
        if close && self.walker.walled_off(&self.bridge, me, place)? && !self.tried(&format!("{mission} walled off"), 200, "no way in to them is found") {
            if self.walker.to(&self.bridge, me, place, SIDE.1)? == Progress::Stuck {
                self.put_aside(mission, "no way leads in to them");
            }
            return Ok(Step::Acted);
        }
        if me.at.flat(place) > TALK || under || side.is_some_and(|side| me.at.flat(side) > SIDE.1) {
            let (to, near) = side.map_or((place, TALK * 0.8), |side| (side, SIDE.1 * 0.8));
            match self.walker.to(&self.bridge, me, to, near)? {
                Progress::Stuck if side.is_some() => {
                    if self.tried(mission, 5, "nobody there has anything to say") {
                        self.met(mission);
                    }
                }
                Progress::Stuck => self.put_aside(mission, "no way leads there"),
                Progress::There if under => {
                    self.tried(mission, 8, "no way leads up there");
                }
                _ => {}
            }
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        let shows = self.missions.iter().find(|m| m.id == mission).and_then(|m| if let Task::Show(kinds, _) | Task::Bring(kinds, _) = &m.task { Some(kinds.clone()) } else { None });
        if let Some(kinds) = shows {
            if !self.show(&kinds)? {
                self.tried(mission, 3, "the Pal they want to see does not come out");
                return Ok(Step::Acted);
            }
            // (In the next fight it is looked at who of them is the one for that.)
            self.out = false;
        }
        // (The game offers a talk once the character faces them: the view takes a moment to turn, and then a step closer helps.)
        let since = Instant::now();
        let mut offered = None;
        while offered.is_none() && since.elapsed() < FACES.0 {
            let Some(now) = Me::look(&self.bridge)? else { return Ok(Step::Waited) };
            let yaw = now.at.yaw(place);
            let mut inputs = vec![Input::Look([yaw, 0.0])];
            if walk::turn(now.view[0], yaw).abs() < 12.0 && now.at.flat(place) > 90.0 {
                inputs.push(Input::Hold("W", 100));
            }
            self.bridge.input(&inputs)?;
            pause(50);
            // (A statue beside them would only open the map.)
            offered = now.offered.filter(|(_, who)| talks(who) || who.contains(DOOR.0));
        }
        let Some((_, who)) = offered else {
            if self.tried(mission, 5, "nobody there has anything to say") {
                self.met(mission);
            }
            return Ok(Step::Acted);
        };
        log_info!(LOG, "talking to a {who}");
        let mut before = self.texts()?;
        if who.contains(DOOR.0) {
            self.bridge.input(&[Input::Stop, Input::Hold("F", DOOR.1)])?;
            pause(DOOR.1);
            if !self.let_in(me)? {
                self.close()?;
                self.put_aside(mission, "the door of the tower does not open");
            }
            return Ok(Step::Acted);
        } else {
            self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        }
        soon(900, || Ok(self.menu()?.is_some()))?;
        let mut talked = false;
        for _ in 0..FACES.1 {
            let menu = self.menu()?;
            let now = self.texts()?;
            let said: Vec<&String> = now.iter().filter(|text| !before.contains(text)).collect();
            if !said.is_empty() {
                log_debug!(LOG, "{}: {said:?}", menu.as_deref().unwrap_or("no menu"));
            }
            if menu.is_none() {
                break;
            }
            // (The key may have opened something else that stands there: the map, at a statue.)
            talked |= menu.as_deref().is_some_and(|menu| menu.contains(TALKS) || menu == SUBMIT.0);
            if self.bridge.shown(SUBMIT.0)?.is_some() {
                // (The key that goes on with a talk would only show one of them from near.)
                let kinds = self.missions.iter().find(|m| m.id == mission).and_then(|m| if let Task::Give(kinds, _) = &m.task { Some(kinds.clone()) } else { None });
                if !self.give(&kinds.unwrap_or_default())? {
                    break;
                }
                before = now;
                continue;
            }
            if self.leaves(&now)? {
                before = now;
                soon(1200, || Ok(self.menu()?.is_none()))?;
                continue;
            }
            if self.answer(true)? {
                before = now;
                soon(1200, || Ok(!self.asks()?))?;
                continue;
            }
            self.bridge.input(&[Input::Tap("F")])?;
            // (The key first has all of what is said shown at once, and then goes on to the next: either way something else is on screen.)
            pause(120);
            soon(600, || Ok(self.menu()?.is_none() || self.texts()? != now))?;
            before = now;
        }
        self.close()?;
        self.camp.1 = None;
        if talked {
            self.met(mission);
        }
        // (Asked the same again they say the same again.)
        let times = self.tries.entry(said(mission)).or_insert(0);
        *times += 1;
        if *times >= 2 || !talked {
            self.tries.remove(&said(mission));
            self.put_aside(mission, "nothing comes of talking to them now");
        }
        Ok(Step::Acted)
    }

    /// Sends out a Pal of one of these kinds, of those that go with the character: goes through them to it with the key, and calls
    /// back first whoever else is out. Whether it is out.
    fn show(&self, kinds: &[&str]) -> Result<bool, BridgeError> {
        let Some(holder) = super::camp::party(&self.bridge)? else { return Ok(false) };
        let places: Vec<Ask> = (0..palbox::PARTY).map(|i| Ask::call(&holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect();
        let slots: Vec<String> = self.bridge.ask(&places)?.iter().map(|v| reference(&v["return"]).unwrap_or_default()).collect();
        let own = palbox::those(&self.bridge, slots.iter().filter(|slot| !slot.is_empty()).cloned().collect())?;
        let Some(pal) = own.iter().find(|pal| !pal.out && kinds.iter().any(|kind| pal.is(kind))) else { return Ok(false) };
        let Some(place) = slots.iter().position(|slot| *slot == pal.slot).map(|i| i as i64) else { return Ok(false) };
        for _ in 0..8 {
            let told = self.bridge.ask(&[Ask::call(&holder, "GetSpawnedOtomoID", Value::Null), Ask::call(&holder, "GetSelectedOtomoID", Value::Null)])?;
            let (out, chosen) = (told[0]["return"].int(), told[1]["return"].int());
            if out == place && reference(&self.bridge.call(&holder, "TryGetSpawnedOtomo", Value::Null)?["return"]).is_some() {
                return Ok(true);
            }
            if chosen != place {
                self.bridge.input(&[Input::Tap("Three")])?;
                soon(350, || Ok(self.bridge.call(&holder, "GetSelectedOtomoID", Value::Null)?["return"].int() != chosen))?;
                continue;
            }
            log_info!(LOG, "sending out the {} for them to see", pal.kind);
            self.bridge.input(&[Input::Hold("E", pals::SEND.0)])?;
            pause(pals::SEND.0);
            soon(1200, || Ok(reference(&self.bridge.call(&holder, "TryGetSpawnedOtomo", Value::Null)?["return"]).is_some()))?;
        }
        Ok(false)
    }

    /// In the window where somebody is given a Pal: chooses the weakest of these kinds among those that go with the character, and
    /// delivers it. Whether it was.
    fn give(&self, kinds: &[&str]) -> Result<bool, BridgeError> {
        let Some(window) = self.bridge.shown(SUBMIT.0)? else { return Ok(false) };
        pause(600);
        // (The key that ended the talk may have opened this over it.)
        if self.bridge.shown(DETAILS)?.is_some() {
            self.bridge.input(&[Input::Tap("Escape")])?;
            pause(700);
        }
        let places = ["", "_1", "_2", "_3", "_4"].map(|n| format!("{}{n}", SUBMIT.1));
        let paths: Vec<String> = places.iter().flat_map(|at| [format!("{at}.WBP_PalInvisibleButton"), format!("{at}.MyCharacterSlotWidget.TargetSlot")]).collect();
        let told = self.bridge.get(&window, &paths.iter().map(String::as_str).collect::<Vec<_>>())?;
        let all: Vec<(String, String)> = told.chunks(2).filter_map(|v| Some((reference(&v[0])?, reference(&v[1])?))).collect();
        let own = palbox::those(&self.bridge, all.iter().map(|(_, slot)| slot.clone()).collect())?;
        let Some(pal) = own.iter().filter(|pal| kinds.contains(&pal.kind.as_str())).min_by_key(|pal| pal.level) else {
            log_info!(LOG, "none of those with it is what was asked for: {:?}", own.iter().map(|pal| pal.kind.as_str()).collect::<Vec<_>>());
            return Ok(false);
        };
        let Some((button, _)) = all.iter().find(|(_, slot)| *slot == pal.slot) else { return Ok(false) };
        self.bridge.call(button, "HandleButtonClicked", Value::Null)?;
        pause(700);
        let told = self.bridge.get(&window, &[SUBMIT.2, SUBMIT.3])?;
        let (chosen, Some(deliver)) = (told[0].list().len(), reference(&told[1])) else { return Ok(false) };
        if chosen != 1 {
            log_info!(LOG, "{chosen} are chosen to be given away, and not the one {}: leaving it", pal.kind);
            return Ok(false);
        }
        log_info!(LOG, "giving them a {} of level {}", pal.kind, pal.level);
        self.bridge.call(&deliver, "HandleButtonClicked", Value::Null)?;
        // (It may ask once more.)
        for _ in 0..10 {
            pause(300);
            let ui = self.bridge.ui()?;
            if ui.iter().any(|w| w.text.trim() == "Yes") {
                let asks: Vec<&str> = ui.iter().map(|w| w.text.trim()).filter(|text| text.len() > 15).collect();
                log_debug!(LOG, "asked once more: {:?}", &asks[asks.len().saturating_sub(4)..]);
                menus::press(&self.bridge, &ui, "Yes")?;
            }
            if self.bridge.shown(SUBMIT.0)?.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether a question is on the screen that is answered with yes or no.
    fn asks(&self) -> Result<bool, BridgeError> {
        let ui = self.bridge.ui()?;
        Ok(["Yes", "No"].iter().all(|text| ui.iter().any(|w| w.text.trim() == *text)))
    }

    /// Answers a question that is on the screen: what a mission asked for it gives, and when it `helps` whoever asks it agrees to what
    /// they want done; to anything else it says no. Whether there was one.
    pub(super) fn answer(&self, helps: bool) -> Result<bool, BridgeError> {
        let ui = self.bridge.ui()?;
        let says = |text: &str| ui.iter().any(|w| w.text.trim() == text);
        if !(says("Yes") && says("No")) {
            return Ok(false);
        }
        let gives = ui.iter().any(|w| w.text.contains(GIVES));
        let agrees = helps && !ui.iter().any(|w| costs(&w.text));
        let how = match (gives, agrees) {
            (true, _) => "handing over what was asked for",
            (_, true) => "agreeing to what is asked for",
            _ => "saying no to a question",
        };
        log_info!(LOG, "{how}");
        menus::press(&self.bridge, &ui, if gives || agrees { "Yes" } else { "No" })
    }

    /// Leaves a trader who asks what it will be: of what there is to choose the last, which is what the button calls. Whether one asks.
    /// (The key that goes on with a talk does nothing there.)
    fn leaves(&self, texts: &[String]) -> Result<bool, BridgeError> {
        if !trades(texts) {
            return Ok(false);
        }
        let Some(window) = self.bridge.shown(WINDOW)? else { return Ok(false) };
        let told = self.bridge.get(&window, &["IsChoiceMode", "DIsplayChoiceMsgIDList"])?;
        let last = told[1].list().len() as i64 - 1;
        if !told[0].flag() || last < 0 {
            return Ok(false);
        }
        log_info!(LOG, "buying nothing");
        self.bridge.call(&window, "OnChoiced", json!({ "Index": last }))?;
        Ok(true)
    }

    /// Whether a talk hangs that no window shows any more, which it then leaves: as long as it lasts the character does not
    /// move. (Seen twice, for it is over a moment later as a rule.)
    pub(super) fn hangs(&mut self) -> Result<bool, BridgeError> {
        let talks = self.bridge.call("first:PalPlayerCharacter", "GetTalkMode", Value::Null)?["return"].flag();
        self.hung = if talks { self.hung + 1 } else { 0 };
        if self.hung < 2 {
            return Ok(false);
        }
        self.hung = 0;
        self.leave_talk()?;
        Ok(true)
    }

    /// Leaves the talk it is in, as the game does when somebody goes away from one.
    pub(super) fn leave_talk(&self) -> Result<(), BridgeError> {
        log_info!(LOG, "leaving a talk that does not end");
        for talk in self.bridge.find("PalNPCTalkFlowComponent", &["Token"], None)? {
            if talk.value(0).as_object().is_some_and(|token| token.values().any(|v| v.int() != 0)) {
                self.bridge.call(&talk.id, "CancelTalkFlow", Value::Null)?;
            }
        }
        pause(600);
        for window in self.bridge.find(WINDOW, &[], None)? {
            if self.bridge.call(&window.id, "IsActivated", Value::Null)?["return"].flag() {
                self.bridge.call(&window.id, "Close", Value::Null)?;
            }
        }
        Ok(())
    }

    /// What is written on screen.
    fn texts(&self) -> Result<Vec<String>, BridgeError> {
        Ok(self.bridge.ui()?.into_iter().map(|w| w.text).filter(|text| !text.trim().is_empty()).collect())
    }
}

/// Whether what is on screen is what a trader has one choose from.
fn trades(texts: &[String]) -> bool {
    SHOP.iter().all(|word| texts.iter().any(|text| text.trim() == *word))
}

/// Whether what is said is about money, or about parting with something: nobody's mission is begun by agreeing to that.
fn costs(said: &str) -> bool {
    let said = said.to_lowercase();
    COSTS.iter().any(|word| said.split(|c: char| !c.is_alphanumeric()).any(|one| one == *word))
}

/// Whose mission it is, by its name: those of one person differ in their number only.
fn whose(id: &str) -> &str {
    id.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_missions_of_one_person_go_together() {
        assert_eq!(whose("Sub_Farmer01"), whose("Sub_Farmer04"));
        assert_ne!(whose("Sub_Farmer01"), whose("Sub_Nomad03"));
        assert_eq!(whose("Sub_Zoe"), "Sub_Zoe");
    }

    #[test]
    fn it_agrees_to_help_and_not_to_pay() {
        assert!(!costs("How about it? Could you look into that for me?") && !costs("Changed your mind about looking into the Free Pal Alliance?"));
        assert!(costs("Will you pay 500 for it?") && costs("It is yours for 300 Gold.") && costs("Sell this Pal?"));
    }

    #[test]
    fn it_goes_to_the_nearest_who_was_not_asked_lately_and_does_not_turn_round() {
        let giver = |id: &'static str, x: f64| Giver { id, at: Place { x, y: 0.0, z: 0.0 } };
        let all = [giver("far", 90_000.0), giver("b", 5000.0), giver("a", 3000.0), giver("met", 100.0)];
        let whom = |goes: Option<&str>| asks(&all, Place::default(), goes, |id| id == "met").iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(whom(None), ["a", "b"]);
        assert_eq!(whom(Some("b")), ["b", "a"], "on its way to one it goes on to them");
    }

    #[test]
    fn it_steps_before_somebody_and_then_to_their_other_sides() {
        let at = Place { x: 100.0, y: 0.0, z: 5.0 };
        let (front, next, back) = (beside(at, 0.0, 0), beside(at, 0.0, 1), beside(at, 0.0, 2));
        assert!((front.x - 240.0).abs() < 0.01 && front.y.abs() < 0.01);
        assert!((next.y - 140.0).abs() < 0.01 && (back.x + 40.0).abs() < 0.01);
    }

    #[test]
    fn a_mission_tells_how_many_kinds_it_wants() {
        assert_eq!((number("Record 20 Pal types in the Palpedia"), number("Talk to the Farmer")), (Some(20), None));
    }

    #[test]
    fn what_was_asked_for_is_taken_back_when_it_has_all_of_it() {
        let farmer = Giver { id: "Sub_Farmer04", at: Place { x: 5.0, y: 0.0, z: 0.0 } };
        let officer = Place { x: 900.0, y: 0.0, z: 0.0 };
        let after = |money: i64, marks: &BTreeMap<String, Place>| {
            let mut all = [Mission { id: "Sub_Farmer04", what: String::new(), task: Task::Have(vec![("Money", 5000)]) }];
            hand_over(&mut all, marks, std::slice::from_ref(&farmer), |_| money);
            all[0].task.clone()
        };
        assert_eq!(after(5000, &BTreeMap::new()), Task::Go(farmer.at));
        assert_eq!(after(5000, &BTreeMap::from([("Sub_Farmer04".to_string(), officer)])), Task::Go(officer), "to whom the map marks");
        assert_eq!(after(4999, &BTreeMap::new()), Task::Have(vec![("Money", 5000)]));
    }

    #[test]
    fn a_trader_is_known_by_what_there_is_to_choose() {
        let on = |texts: &[&str]| trades(&texts.iter().map(|text| text.to_string()).collect::<Vec<_>>());
        assert!(on(&["113m", "Buy", "Sell", "Leave"]));
        assert!(!on(&["Yes", "No"]) && !on(&["Leave"]));
    }
}
