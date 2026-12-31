//! Playing: from the menus into the bot's world, and there one small step after another. Each step looks at how things
//! are and does the next bit of what matters most (see [`goals`]); nothing blocks for longer than a moment, so that a
//! hurt or hungry character is seen to at once.

mod camp;
mod gather;
mod goals;
mod lore;
mod memory;
mod menus;
mod pals;
pub mod senses;
mod walk;

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};
use gather::{Find, How};
use goals::{Goal, Sight};
use lore::Lore;
use memory::Memory;
use menus::{Menus, Rise};
use senses::{Bag, Me, Other};
use walk::{Progress, Walker};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.play");

/// What a step came to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// something was done
    Acted,
    /// there was nothing to do but wait
    Waited,
}

/// How far the character looks for things to gather, a little at first and further when there is nothing.
const REACHES: [f64; 4] = [2500.0, 6000.0, 15000.0, 40000.0];
/// How near something is taken or struck without a way to it; and what counts as the same place to stand.
const BESIDE: f64 = 300.0;
/// How many things in a row no way must lead to for the character to be what is cut off.
const CUT_OFF: usize = 4;
/// How long what could not be got is left alone.
const LEAVE: Duration = Duration::from_secs(10 * 60);
/// How long one find may take from beginning to end.
const PATIENCE: Duration = Duration::from_secs(75);
/// How often the character's state is told in the log.
const TELL: Duration = Duration::from_secs(60);
/// How near is near enough to take something, to open it, and to strike it.
const NEAR: (f64, f64, f64) = (100.0, 160.0, 170.0);
/// How long the menus and loading screens may take before the world is there (a new one takes some two minutes).
const OUTSIDE: Duration = Duration::from_secs(5 * 60);
/// How many Pals of a kind are caught (the game gives extra experience for the first ten).
const ENOUGH: u32 = 10;
/// How often the camp is looked at.
const LOOK: Duration = Duration::from_secs(8);
/// How far from its Palbox something still belongs to the camp (or from the character, before there is one).
const CAMP: f64 = 6000.0;
/// How far the character looks for danger, and how often.
const DANGER: (f64, Duration) = (4500.0, Duration::from_millis(700));
/// How many levels above its own make somebody too strong for the character.
const STRONGER: i64 = 4;
/// How near somebody too strong may be to the character, and to the way to what it goes to get.
const WIDE: (f64, f64) = (1800.0, 2400.0);
/// The health under which the character gets away from whatever is near.
const HURT: f64 = 0.5;
/// How long after a press on the screen of the dead the same one is made again.
const AGAIN: Duration = Duration::from_secs(5);
/// How many strikes are made at something before what matters most is weighed again, and how often that is done with
/// nothing coming of it before it is left alone.
const STRIKES: u32 = 7;
/// See [`STRIKES`].
const ROUNDS: u32 = 3;
/// The tools for trees and for rocks, by a part of their class's name.
const TOOLS: (&str, &str) = ("_Axe", "_Pick");
/// How near where it died the character looks for what it dropped.
const GRAVE: f64 = 900.0;
/// How high above its feet the character's eyes are.
const EYES: f64 = 80.0;

/// Something being gathered.
#[derive(Debug)]
struct Job {
    /// what
    find: Find,
    /// since when
    since: Instant,
    /// how often it was struck or grasped at
    tries: u32,
}

/// The player.
pub struct Player {
    /// the connection to the game
    bridge: Bridge,
    /// the world played in
    world: String,
    /// the world the game is in, when that is another
    elsewhere: Option<String>,
    /// the character's name in a world that is made
    name: String,
    /// the way through the menus
    menus: Menus,
    /// the walk under way
    walker: Walker,
    /// what is being gathered
    job: Option<Job>,
    /// what no way led to, and from where, since something was last within reach
    refused: Vec<(Place, Find)>,
    /// places left alone, and until when
    left: HashMap<(i64, i64), Instant>,
    /// what did not go well, and until when it is left aside
    aside: HashMap<String, Instant>,
    /// what was struck last, and how much of what it gives the character had then
    struck: Option<(String, i64)>,
    /// how often something was tried since it was last left aside
    tries: HashMap<String, u32>,
    /// what the character knows to make
    lore: Lore,
    /// how the camp stands, and when that was last looked at
    camp: (camp::Camp, Option<Instant>),
    /// the clearing chosen for the camp
    site: Option<Place>,
    /// what is remembered from run to run
    memory: Memory,
    /// when the character's state was last told
    told: Option<Instant>,
    /// what was wanted last (told when it changes)
    goal: Option<Goal>,
    /// who is near, and when they were last looked for
    near: (Vec<Other>, Option<Instant>),
    /// whether a scene was playing
    scene: bool,
    /// whether the character is running away
    fleeing: bool,
    /// whether the character's death was counted
    dead: Option<Instant>,
    /// what was pressed last to bring it back, and when
    pressed: Option<(Rise, Instant)>,
    /// since when a menu or a loading screen has been up
    outside: Option<Instant>,
    /// whether the world is being played (not a menu or a loading screen)
    pub in_world: bool,
}

/// Waits a moment, less when the bot is told to stop.
fn pause(milliseconds: u64) {
    crate::base::sleep(Duration::from_millis(milliseconds)).ok();
}

/// The key a place is remembered by (half a metre square).
fn spot(at: Place) -> (i64, i64) {
    ((at.x / 50.0).round() as i64, (at.y / 50.0).round() as i64)
}

impl Player {
    /// A player of `world`, with what it remembers in `state_dir`.
    pub fn new(bridge: Bridge, state_dir: &Path, world: &str, name: &str) -> Player {
        Player {
            bridge,
            world: world.into(),
            name: name.into(),
            elsewhere: None,
            menus: Menus::default(),
            walker: Walker::default(),
            job: None,
            refused: Vec::new(),
            site: None,
            left: HashMap::new(),
            aside: HashMap::new(),
            struck: None,
            tries: HashMap::new(),
            lore: Lore::default(),
            camp: (camp::Camp::default(), None),
            memory: Memory::load(state_dir),
            told: None,
            goal: None,
            near: (Vec::new(), None),
            scene: false,
            fleeing: false,
            dead: None,
            pressed: None,
            outside: None,
            in_world: false,
        }
    }

    /// Forgets the game that was played, which is gone: the next one begins at its title.
    pub fn leave(&mut self) {
        (self.in_world, self.outside, self.dead, self.job, self.goal) = (false, None, None, None, None);
        (self.menus, self.walker, self.near, self.elsewhere) = (Menus::default(), Walker::default(), (Vec::new(), None), None);
    }

    /// The world the game is in, when it is not the bot's.
    pub fn elsewhere(&self) -> Option<&str> {
        self.elsewhere.as_deref()
    }

    /// Whether the menus, a loading screen or the screen of the dead have led nowhere for so long that the game must be stuck there.
    pub fn stuck(&self) -> bool {
        self.menus.jammed() || [self.outside, self.dead].iter().flatten().any(|since| since.elapsed() > OUTSIDE)
    }

    /// Takes one step.
    pub fn step(&mut self) -> Result<Step, BridgeError> {
        let me = Me::look(&self.bridge)?;
        let Some(me) = me.filter(|_| self.in_world) else {
            let ui = self.bridge.ui()?;
            // (While a world loads its character is there already.)
            if Me::look(&self.bridge)?.is_none() || menus::loading(&ui) {
                self.in_world = false;
                self.outside.get_or_insert_with(Instant::now);
                return self.menus.step(&self.bridge, &ui, &self.world, &self.name);
            }
            let open = self.bridge.get("first:PalGameStateInGame", &["WorldName"])?[0].s().to_string();
            if open != self.world {
                // (It is told a moment after the character is there.)
                self.elsewhere = Some(open).filter(|open| !open.is_empty());
                return Ok(Step::Waited);
            }
            log_info!(LOG, "in the world \"{open}\"");
            self.memory.begin(&self.world, self.menus.made());
            self.in_world = true;
            self.outside = None;
            return Ok(Step::Acted);
        };
        if self.playing()? {
            self.scene = true;
            return Ok(Step::Waited);
        }
        if std::mem::take(&mut self.scene) {
            // (A new world begins with a scene; where the character stood before it, no way led anywhere.)
            log_info!(LOG, "the scene is over");
            (self.job, self.goal, self.walker) = (None, None, Walker::default());
            (self.left, self.aside, self.tries) = (HashMap::new(), HashMap::new(), HashMap::new());
        }
        if self.told.is_none_or(|at| at.elapsed() > TELL) {
            log_info!(LOG, "{me}");
            self.told = Some(Instant::now());
        }
        if me.down {
            return self.rise(&me);
        }
        self.dead = None;
        if self.near.1.is_none_or(|at| at.elapsed() > DANGER.1) {
            self.near = (senses::others(&self.bridge, me.at, DANGER.0)?, Some(Instant::now()));
        }
        let danger = self.danger(&me);
        if let Some(from) = danger {
            let step = self.flee(&me, from);
            self.fleeing = true;
            return step;
        }
        self.fleeing = false;
        self.act(&me)
    }

    /// Whether the game shows a scene, in which the character does nothing.
    fn playing(&self) -> Result<bool, BridgeError> {
        let scenes = reference(&self.bridge.get("first:PalPlayerController", &["CutsceneComponent"])?[0]);
        let Some(scenes) = scenes else { return Ok(false) };
        Ok(self.bridge.call(&scenes, "IsPlayingCutscene", Value::Null)?["return"].flag())
    }

    /// The nearest of those too strong for the character.
    fn strong(&self, me: &Me) -> impl Iterator<Item = &Other> {
        let most = me.level + STRONGER;
        self.near.0.iter().filter(move |o| !o.owned && o.level > most)
    }

    /// Where danger is: somebody too strong too near, or, when hurt, whoever is near.
    fn danger(&self, me: &Me) -> Option<Place> {
        // (Once running it gets well away, or it would turn back at the edge of the danger again and again.)
        let wide = if self.fleeing { WIDE.0 * 1.5 } else { WIDE.0 };
        let strong = self.strong(me).find(|o| me.at.far(o.at) < wide);
        strong.or_else(|| self.near.0.iter().find(|o| me.health < HURT && !o.owned && me.at.far(o.at) < wide / 2.0)).map(|o| o.at)
    }

    /// Runs away from a place.
    fn flee(&mut self, me: &Me, from: Place) -> Result<Step, BridgeError> {
        if !self.fleeing {
            log_info!(LOG, "danger {:.0} m away: running (health {:.0}%)", me.at.far(from) / 100.0, me.health * 100.0);
        }
        if let Some(job) = self.job.take() {
            self.left.insert(spot(job.find.at), Instant::now() + LEAVE);
        }
        let far = me.at.flat(from).max(1.0);
        let to = |turn: f64| {
            let (x, y) = ((me.at.x - from.x) / far, (me.at.y - from.y) / far);
            let (sin, cos) = turn.to_radians().sin_cos();
            Place { x: me.at.x + (x * cos - y * sin) * 2500.0, y: me.at.y + (x * sin + y * cos) * 2500.0, z: me.at.z }
        };
        // (Straight away where that goes; where it does not, to a side.)
        for turn in [0.0, 50.0, -50.0, 100.0, -100.0] {
            if self.walker.to(&self.bridge, me, to(turn), 100.0)? != Progress::Stuck {
                break;
            }
        }
        Ok(Step::Acted)
    }

    /// Brings a dead character back.
    fn rise(&mut self, me: &Me) -> Result<Step, BridgeError> {
        if self.dead.is_none() {
            self.dead = Some(Instant::now());
            (self.job, self.goal, self.walker) = (None, None, Walker::default());
            self.memory.deaths += 1;
            self.memory.grave = Some(me.at);
            self.memory.save();
            log_info!(LOG, "the character died ({} times so far)", self.memory.deaths);
        }
        let what = menus::rise(&self.bridge.ui()?);
        // (What a press brings up takes a moment; pressed again and again it may never come.)
        if what == Rise::Wait || self.pressed.as_ref().is_some_and(|(last, at)| *last == what && at.elapsed() < AGAIN) {
            return Ok(Step::Waited);
        }
        match &what {
            Rise::Press(text) => {
                menus::press(&self.bridge, &self.bridge.ui()?, text)?;
            }
            Rise::At(icon) => {
                let button = reference(&self.bridge.get(icon, &["WBP_PalCommonButton"])?[0]).unwrap_or_default();
                self.bridge.call(&button, "HandleButtonClicked", Value::Null)?;
            }
            Rise::Wait => {}
        }
        log_info!(LOG, "to rise again: {what:?}");
        self.pressed = Some((what, Instant::now()));
        Ok(Step::Acted)
    }

    /// Does the next bit of what matters most.
    fn act(&mut self, me: &Me) -> Result<Step, BridgeError> {
        if self.job.is_some() {
            return self.go_on(me);
        }
        let bag = Bag::look(&self.bridge, me)?;
        self.lore.look(&self.bridge, me, goals::things())?;
        // (Once there is a camp, what is built counts there; before that, wherever the character is.)
        let mut buildings = camp::buildings(&self.bridge, self.memory.camp.unwrap_or(me.at), CAMP)?;
        buildings.sort_by(|a, b| me.at.far(a.at).total_cmp(&me.at.far(b.at)));
        let now = Instant::now();
        self.aside.retain(|_, until| *until > now);
        let mut pals = pals::catchable(&self.near.0, me);
        // (Nothing is begun with a Pal but in good health; what was begun goes on until it hurts too much.)
        pals.retain(|p| me.health > pals::FIT || matches!(&self.goal, Some(Goal::Catch(at)) if at.id == p.id));
        let strong: Vec<Place> = self.strong(me).map(|o| o.at).collect();
        pals.retain(|p| !strong.iter().any(|at| me.at.passes(p.at, *at) < WIDE.0) && !self.aside.contains_key(&p.id) && self.memory.caught.get(&p.kind).is_none_or(|n| *n < ENOUGH));
        if self.camp.1.is_none_or(|at| at.elapsed() > LOOK) {
            self.camp = (camp::camp(&self.bridge)?, Some(Instant::now()));
        }
        let goal =
            goals::next(&Sight { me, bag: &bag, lore: &self.lore, buildings: &buildings, camp: &self.camp.0, pals: &pals, grave: self.memory.grave, aside: &|what| self.aside.contains_key(what) });
        // (A Pal that walks, or a bench at another stage, is the same goal.)
        if self.goal.as_ref().map(Goal::to_string) != Some(goal.to_string()) {
            log_info!(LOG, "{goal}; carrying {:?}", bag.all());
            self.goal = Some(goal.clone());
        }
        match goal {
            Goal::Gather(wanted) => self.look_for(me, &wanted),
            Goal::Work(at) => self.work(me, &at),
            Goal::Make(what, n, bench) => self.make(me, what, n, &bench),
            Goal::Build(what) => self.build(me, what, &buildings),
            Goal::Catch(pal) => self.catch(me, &pal),
            Goal::Station(palbox) => self.station(me, &palbox),
            Goal::Upgrade(palbox) => self.upgrade(me, &palbox),
            Goal::Learn(what) => {
                self.lore.learn(&self.bridge, me, what)?;
                self.tried(what, 2, "it is not learnt");
                Ok(Step::Waited)
            }
            Goal::Fetch(grave) => self.fetch(me, grave),
            Goal::Eat(slot) => self.eat(me, &slot),
            Goal::Grow => self.grow(me),
        }
    }

    /// Eats something, as choosing it in the pack does.
    fn eat(&mut self, me: &Me, slot: &str) -> Result<Step, BridgeError> {
        let who = self.bridge.get(&me.parameter, &["IndividualId"])?[0].take();
        self.bridge.call(slot, "RequestUseToCharacter", json!({ "TargetCharacterID": who, "UseNum": 1 }))?;
        self.tried("Eat", 20, "it does not fill");
        Ok(Step::Waited)
    }

    /// Gets back what the character carried when it died: goes there, and takes everything out of the bag.
    fn fetch(&mut self, me: &Me, grave: Place) -> Result<Step, BridgeError> {
        if me.at.flat(grave) > GRAVE {
            if self.walker.to(&self.bridge, me, grave, GRAVE * 0.7)? == Progress::Stuck {
                self.put_aside("Fetch", "no way leads to what was dropped");
            }
            return Ok(Step::Acted);
        }
        let bag = gather::bag(&self.bridge, grave)?;
        let Some(at) = bag else {
            log_info!(LOG, "what was dropped is no longer there");
            self.memory.grave = None;
            self.memory.save();
            return Ok(Step::Acted);
        };
        if me.at.flat(at) > NEAR.1 {
            if self.walker.to(&self.bridge, me, at, NEAR.1 * 0.8)? == Progress::Stuck {
                self.put_aside("Fetch", "no way leads to what was dropped");
            }
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        self.bridge.input(&[Input::Look([me.at.yaw(at), me.at.pitch(at, EYES).clamp(-60.0, 30.0)])])?;
        pause(300);
        self.bridge.input(&[Input::Tap("F")])?;
        pause(900);
        let took = menus::press(&self.bridge, &self.bridge.ui()?, "Take All")?;
        pause(600);
        if self.bridge.shown("WBP_ItemChest_C")?.is_some() {
            self.bridge.input(&[Input::Tap("Escape")])?;
            pause(500);
        }
        if took {
            log_info!(LOG, "took back what was dropped");
        }
        self.tried("Fetch", 4, "the bag does not empty");
        Ok(Step::Acted)
    }

    /// Spends a point on the character: by turns on health, strength and what it can carry.
    fn grow(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let point = ["最大HP", "所持重量", "攻撃力"][usize::try_from(me.points + me.level).unwrap_or(0) % 3];
        self.bridge.call("first:PalPlayerController", "AddPlayerStatusPoint_ToServer", json!({ "AddStatusPointArray": [{ "StatusName": point, "StatusPoint": 1 }] }))?;
        self.tried("Grow", 5, "the point is not spent");
        Ok(Step::Waited)
    }

    /// Leaves something aside for a while.
    fn put_aside(&mut self, what: &str, why: &str) {
        log_info!(LOG, "left aside for now: {what} ({why})");
        self.tries.remove(what);
        self.aside.insert(what.to_string(), Instant::now() + LEAVE);
    }

    /// Counts one more try at something; after `most` of them it is left aside.
    fn tried(&mut self, what: &str, most: u32, why: &str) {
        let tries = self.tries.entry(what.to_string()).or_insert(0);
        *tries += 1;
        if *tries >= most {
            self.put_aside(what, why);
        }
    }

    /// Picks the nearest thing that gives one of what is wanted.
    fn look_for(&mut self, me: &Me, wanted: &[&str]) -> Result<Step, BridgeError> {
        let now = Instant::now();
        self.left.retain(|_, until| *until > now);
        let strong: Vec<Place> = self.strong(me).map(|o| o.at).collect();
        for reach in REACHES {
            let finds = gather::about(&self.bridge, me.at, reach)?;
            // (What lies much higher or lower is a detour as long as several times that height.)
            let cost = |f: &Find| me.at.flat(f.at) + 3.0 * (me.at.z - f.at.z).abs();
            let best = finds
                .into_iter()
                .filter(|f| wanted.contains(&f.gives) && !self.left.contains_key(&spot(f.at)) && !strong.iter().any(|at| me.at.passes(f.at, *at) < WIDE.1))
                .min_by(|a, b| cost(a).total_cmp(&cost(b)));
            let Some(find) = best else { continue };
            if me.at.far(find.at) > BESIDE && !walk::reaches(&self.bridge, me, find.at)? && !walk::astray(&self.bridge, me)? {
                log_debug!(LOG, "for {}: {:.0} m away, but no way leads there", find.gives, me.at.far(find.at) / 100.0);
                self.left.insert(spot(find.at), now + LEAVE);
                self.refused.push((me.at, find));
                self.refused.retain(|(from, _)| from.far(me.at) < BESIDE);
                // (No way to any of them: it is the character that is cut off, on a ledge perhaps. Straight at the nearest,
                // then, over the edge; the others are as good as they were.)
                if self.refused.len() >= CUT_OFF {
                    let all: Vec<Find> = self.refused.drain(..).map(|(_, find)| find).collect();
                    for find in all.iter().skip(1) {
                        self.left.remove(&spot(find.at));
                    }
                    log_debug!(LOG, "cut off here: straight on");
                    self.job = all.into_iter().next().map(|find| Job { find, since: now, tries: 0 });
                }
                return Ok(Step::Acted);
            }
            self.refused.clear();
            log_debug!(LOG, "for {}: {:.0} m away", find.gives, me.at.far(find.at) / 100.0);
            self.job = Some(Job { find, since: now, tries: 0 });
            return Ok(Step::Acted);
        }
        Ok(Step::Waited)
    }

    /// Ends the gathering of one thing: it was got, or it is left alone for a while.
    fn end(&mut self, got: bool, why: &str) -> Result<Step, BridgeError> {
        self.walker.stop(&self.bridge)?;
        if let Some(job) = self.job.take() {
            log_debug!(LOG, "{} {} after {:.0} s: {why}", if got { "got" } else { "left" }, job.find.gives, job.since.elapsed().as_secs_f64());
            self.left.insert(spot(job.find.at), Instant::now() + LEAVE);
        }
        Ok(Step::Acted)
    }

    /// Takes a tool in hand, turning the wheel until it is there; whether there is one.
    fn wield(&mut self, tool: &str) -> Result<bool, BridgeError> {
        for _ in 0..8 {
            let told = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.spawnedWeaponsArray", "ShooterComponent.HasWeapon"])?;
            let is = |v: &serde_json::Value| v["class"].s().contains(tool);
            if is(&told[1]) {
                return Ok(true);
            }
            if !told[0].list().iter().any(is) {
                break;
            }
            self.bridge.input(&[Input::Tap("MouseScrollDown")])?;
            pause(500);
        }
        Ok(false)
    }

    /// Goes on with what is being gathered.
    fn go_on(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let Some(job) = &mut self.job else { return Ok(Step::Waited) };
        if job.since.elapsed() > PATIENCE + Duration::from_secs_f64(me.at.flat(job.find.at) / 300.0) {
            return self.end(false, "it takes too long");
        }
        let near = match job.find.how {
            How::Take => NEAR.0,
            How::Open => NEAR.1,
            How::Strike => NEAR.2,
        };
        // (Once at it, small steps aside do not count as having left.)
        let near = if job.tries > 0 { near * 1.4 } else { near };
        if me.at.flat(job.find.at) > near {
            let goal = job.find.at;
            return match self.walker.to(&self.bridge, me, goal, near)? {
                Progress::Stuck => self.end(false, "it cannot be got to"),
                Progress::Walking | Progress::There => Ok(Step::Acted),
            };
        }
        if job.tries % 3 == 0 && !gather::still(&self.bridge, &job.find)? {
            return self.end(true, "it is gone");
        }
        job.tries += 1;
        if job.tries == 1 && job.find.how == How::Strike {
            let tool = if job.find.gives == "Wood" { TOOLS.0 } else { TOOLS.1 };
            self.wield(tool)?;
        }
        let Some(job) = &self.job else { return Ok(Step::Waited) };
        let look = Input::Look([me.at.yaw(job.find.at), me.at.pitch(job.find.at, EYES).clamp(-60.0, 30.0)]);
        let (most, act, pause) = match job.find.how {
            How::Take => (9, Input::Tap("F"), 250),
            How::Open => (4, Input::Hold("F", 2500), 2600),
            How::Strike => (STRIKES, Input::Hold("LeftMouseButton", 700), 500),
        };
        if job.tries > most {
            if job.find.how != How::Strike {
                return self.end(false, "it does not give");
            }
            // (There may be enough of it by now: what matters most is weighed again. If it is this still, on it goes.)
            let (key, has) = (format!("strike {:?}", spot(job.find.at)), Bag::look(&self.bridge, me)?.count(job.find.gives));
            if self.struck.replace((key.clone(), has)).is_some_and(|(last, had)| last == key && has > had) {
                self.tries.remove(&key);
            }
            let rounds = self.tries.entry(key.clone()).or_insert(0);
            *rounds += 1;
            if *rounds > ROUNDS {
                self.tries.remove(&key);
                return self.end(false, "it does not give");
            }
            self.job = None;
            return Ok(Step::Acted);
        }
        self.bridge.input(&[look, act])?;
        self::pause(pause);
        Ok(Step::Acted)
    }
}
