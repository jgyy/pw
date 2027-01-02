//! Playing: from the menus into the bot's world, and there one small step after another. Each step looks at how things
//! are and does the next bit of what matters most (see [`goals`]); nothing blocks for longer than a moment, so that a
//! hurt or hungry character is seen to at once.

mod camp;
mod care;
pub(crate) mod deeds;
mod fight;
mod gather;
mod goals;
mod lore;
mod memory;
mod menus;
mod pals;
mod roads;
pub mod senses;
mod talk;
mod wait;
mod walk;
mod weigh;
mod wilds;

use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::base::{JsonExt, FASTER};
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};
use camp::Building;
use gather::job::Job;
use goals::missions::{self, Mission, Task};
use goals::Goal;
use lore::Lore;
use memory::Memory;
use menus::{Menus, Rise};
use senses::{Me, Other};
use wait::{beat, pause, soon, until};
use walk::{Progress, Walker};
use wilds::lairs;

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

/// How often it is after one of a kind without getting it until it leaves that kind alone.
const HUNTS: u32 = 5;
/// To how many places where a kind lives it goes in vain before it does something else for a while.
const VAINLY: u32 = 3;
/// What guards are called, how near one of them no Pal is hunted, and how near any other peaceful person.
const GUARDS: (&str, f64, f64) = ("Police", 4500.0, 1500.0);
/// How long what could not be got is left alone.
const LEAVE: Duration = Duration::from_secs(10 * 60);
/// How often the character's state is told in the log.
const TELL: Duration = Duration::from_secs(60);
/// How near what the character dropped it takes it back.
const NEAR: f64 = 160.0;
/// How long the menus and loading screens may take before the world is there (a new one takes some two minutes).
const OUTSIDE: Duration = Duration::from_secs(5 * 60);
/// How many Pals of a kind are caught (the game gives extra experience for the first ten).
const ENOUGH: i64 = 10;
/// How often the camp, the missions and the records are looked at, and how often on a long walk, where nothing changes them
/// (it takes most of a second, which the keys are not held for).
const LOOK: (Duration, Duration) = (Duration::from_millis(2500), Duration::from_secs(15));
/// How far from its Palbox something still belongs to the camp (or from the character, before there is one).
const CAMP: f64 = 6000.0;
/// How often it looks up where wild Pals live, and how near such a place it must come to see who is there.
const ROAMS: Duration = Duration::from_secs(20);
/// See [`ROAMS`].
const HAUNT: f64 = 1500.0;
/// How near it goes to an effigy or a note before it takes it, and how long one is left that it does not get to: it lies there for good,
/// and there are others.
const COLLECTS: (f64, Duration) = (150.0, Duration::from_secs(2 * 3600));
/// How long it may take to get to one, and how fast it comes nearer to it at the least, in centimetres a second: some lie on top of a cliff
/// that no way leads up, and what it has set out for waits meanwhile.
const DALLIES: (Duration, f64) = (Duration::from_secs(15), 400.0);
/// How near a Pal is that it is in the middle of a fight with, and how near a boss, which it shoots at from afar.
const FIGHTS: (f64, f64) = (1000.0, 4000.0);
/// For how long nobody is looked for where it has looked about: new ones come only after a while.
const OVERLOOKED: Duration = Duration::from_secs(8 * 60);
/// How near a Pal of a kind that was never caught is for the character to turn aside for it.
const FRESH: f64 = 3000.0;
/// How near its Palbox the character is at the camp: what it makes there takes from the chests.
const AT_CAMP: f64 = 3000.0;
/// How far the character looks for danger, and how often.
const DANGER: (f64, Duration) = (4500.0, Duration::from_millis(700 / FASTER));
/// What sets how fast the game runs, and how often that is looked at.
const CLOCK: &str = "default:GameplayStatics";
/// See [`CLOCK`].
const PACES: Duration = Duration::from_secs(5);
/// How many levels above its own make somebody too strong for the character.
const STRONGER: i64 = 4;
/// How far about it minds where those live who attack on sight.
const FORESEES: f64 = 200_000.0;
/// How near to each other people who shoot keep for them to be a gang, and for how long it is kept in mind where they were.
const GANG: (f64, Duration) = (3000.0, Duration::from_secs(20 * 60));
/// How near one may be to what the character goes to get, and to the way there.
const CLEAR: f64 = 1300.0;
/// The health under which the character gets away from whatever is near.
const HURT: f64 = 0.5;
/// How much of its health the character loses from one look to the next for that to be told of.
const HURTS: f64 = 0.04;
/// The window of a chest, or of what somebody dropped.
const CHEST: &str = "WBP_ItemChest_C";
/// How long it lies there before it is given up, when a Pal goes along that can get it up again.
const HELPED: Duration = Duration::from_secs(6);
/// How long after a press on the screen of the dead the same one is made again.
const AGAIN: Duration = Duration::from_secs(5);
/// The tools for trees and for rocks, by a part of their class's name.
const TOOLS: (&str, &str) = ("_Axe", "_Pick");
/// How near where it died the character looks for what it dropped.
const GRAVE: f64 = 900.0;
/// What the survival guide is called in the menu, and the mission that asks for it to be opened.
const GUIDE: [&str; 2] = ["Survival Guide", "Guide"];
/// See [`GUIDE`].
const GUIDED: &str = "Main_OpenSurvivalGuide";
/// How far the character gets in one step only when it is taken there: brought back from the dead.
const LEAP: f64 = 6000.0;
/// How long the character follows its way before all that matters is weighed again, and how far from its end at the least, or
/// from the building it leads to.
const STRIDES: (Duration, f64, f64) = (Duration::from_millis(2500), 300.0, 500.0);
/// How long the character goes on with a Pal before all that matters is weighed again.
const WEIGH: Duration = Duration::from_secs(4);
/// How high above its feet the character's eyes are.
const EYES: f64 = 80.0;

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
    /// where it can travel from and to, and when that was looked at
    roads: (roads::Roads, Option<Instant>),
    /// the trip it has set out for
    trip: Option<roads::Trip>,
    /// what is being gathered
    job: Option<Job>,
    /// what it was just striking, from where, and when
    struck_at: Option<(gather::Find, Place, Instant)>,
    /// whether it has just broken a rock or a tree, and goes straight on to the next
    more: bool,
    /// places left alone, and until when
    left: HashMap<(i64, i64), Instant>,
    /// what each kind of Pal is called on screen, once it was looked up
    names: Vec<(String, &'static str)>,
    /// what did not go well, and until when it is left aside
    aside: HashMap<String, Instant>,
    /// how often a place was left alone with nothing got
    vain: HashMap<(i64, i64), u32>,
    /// where wild Pals live, and when that was looked up
    haunts: (Vec<wilds::Haunt>, Option<Instant>),
    /// when it was last seen to that the game runs as fast as it is meant to
    paced: Option<Instant>,
    /// the bosses out in the land
    chiefs: Vec<wilds::chiefs::Chief>,
    /// the boss whom its Pals were got ready for
    drilled: Option<String>,
    /// how likely a sphere holds the Pal it is after: that Pal, its health then and at the most, and the chance
    odds: Option<(String, f64, f64, f64)>,
    /// the kind it is looking for, and where
    sought: Option<(String, Place)>,
    /// who is to be seen further off
    afar: Vec<Other>,
    /// the nearest area it never was in, and ground in it
    area: Option<(String, Place)>,
    /// the nearest effigies and notes it never took
    prizes: Vec<wilds::prizes::Prize>,
    /// what can be researched at the lab
    projects: Vec<camp::lab::Project>,
    /// since when it has been where it is
    still: wait::Still,
    /// since when it is in a sealed realm, and whether it saw the boss of it
    sealed: Option<(Instant, bool)>,
    /// the one it is on its way to, and until when it may take
    prize: Option<(String, Instant)>,
    /// where people were seen who shoot, and when
    gangs: Vec<(Place, Instant)>,
    /// where it runs to, and how long it keeps to that
    refuge: Option<(Place, Instant)>,
    /// how high the body of each kind of Pal is over its feet
    bodies: HashMap<String, fight::aim::Body>,
    /// where those it runs from were last seen fighting, when, and whether they are too strong for it one by one
    threat: Option<(Place, Instant, bool)>,
    /// where those were who were after it when it ran, and when they last were
    ran: Vec<(Place, Instant)>,
    /// since when it is badly hurt, and gets well before anything else
    mending: Option<Instant>,
    /// until when it takes no other remedy
    dosed: Option<Instant>,
    /// how it goes with the Pal it is after
    chase: Option<pals::Chase>,
    /// when it last looked, on a long walk, for what is worth turning aside for
    looked: Option<Instant>,
    /// when something was last taken in passing
    passed: Option<Instant>,
    /// how often something was tried since it was last left aside
    tries: HashMap<String, u32>,
    /// what the character knows to make
    lore: Lore,
    /// how the camp stands, and when that was last looked at
    camp: (camp::Camp, Option<Instant>),
    /// the clearing chosen for the camp
    site: Option<Place>,
    /// where the next building is to go up, and which: kept while it walks there, for another place is the nearest at each step;
    /// and whether the ground there was known when it was chosen
    spot: Option<(&'static str, Place, bool)>,
    /// what is remembered from run to run
    memory: Memory,
    /// when the character's state was last told
    told: Option<Instant>,
    /// what was wanted last (told when it changes)
    goal: Option<Goal>,
    /// where it was last on its way to: a meal or a fight in between changes nothing about that
    journey: Option<Goal>,
    /// what it has set out for, and what it turned round for
    course: goals::course::Course,
    /// those who raid the base, and when that was looked at
    raiders: (Vec<Other>, Option<Instant>),
    /// who is near, and when they were last looked for
    near: (Vec<Other>, Option<Instant>),
    /// whether a scene was playing
    scene: bool,
    /// the sphere that has shut about a Pal and may not hold it
    thrown: Option<pals::Thrown>,
    /// the achievements and the game's records
    deeds: deeds::Deeds,
    /// the missions under way
    missions: Vec<Mission>,
    /// the people who have something to be done, once they were looked up
    givers: Option<Vec<missions::Giver>>,
    /// who attacks on sight, and where they live, once that is known
    hunters: lairs::Hunters,
    /// the buildings about it when all was weighed last
    built: Vec<Building>,
    /// what each level of a base asks for, once that is known
    aims: Option<Vec<camp::level::Aim>>,
    /// those of them where now somebody is out who is too strong
    perils: Vec<Place>,
    /// how often in a row it was found in a talk that no window shows
    hung: u32,
    /// whether the character is running away
    fleeing: bool,
    /// whom it fights off
    foe: Option<String>,
    /// when it last looked to having a Pal out to help
    sent: Option<Instant>,
    /// when it last called one back
    called: Option<Instant>,
    /// when it was last looked whether a menu was left open
    cleared: Option<Instant>,
    /// where it was at the last step
    last: Option<Place>,
    /// the Pal struck last, what health it had then, and how much a blow takes
    struck: (Option<(String, f64)>, f64),
    /// whether its own Pal is out and strikes too
    out: bool,
    /// how it stands in the fight with the boss of a tower
    duel: talk::tower::Duel,
    /// the mission whose people it is close to, and since when
    visit: Option<(&'static str, Instant)>,
    /// how much health a second of its blows takes, and when that was looked at
    arms: (f64, Option<Instant>),
    /// how much health a blow of what it has in hand takes at the most, and how much one of the gentlest that it has
    hand: (f64, f64),
    /// what the last repair was short of
    lacks: Vec<(String, i64)>,
    /// where those are that blow themselves up
    bombs: Vec<Place>,
    /// since when those near are about to
    fuses: HashMap<String, Instant>,
    /// when it last rolled out of the way
    rolled: Option<Instant>,
    /// when all that matters was last weighed
    weighed: Option<Instant>,
    /// what was worked on last, and how far it had come
    worked: Option<(String, f64)>,
    /// whether it has learnt something that it has not looked at yet
    unseen: bool,
    /// the place beside the expedition station that it makes for, and since when
    station: Option<(Place, Instant)>,
    /// how much health it had at the last look
    health: Option<f64>,
    /// what it has on its back now, as a share of what it can carry
    load: f64,
    /// the most of its health that one blow took in this fight, and when that was
    sore: Option<(f64, Instant)>,
    /// whether the character's death was counted
    dead: Option<Instant>,
    /// the Pal it was last busy catching, and when that was
    prey: Option<(String, Instant)>,
    /// the chest it last looked into from afar, and when
    peeked: Option<(String, Instant)>,
    /// where a building was to go up in vain: no way led there, or it could not stand there
    unfit: Vec<Place>,
    /// since when it lies there
    lies: Option<Instant>,
    /// what was pressed last to bring it back, and when
    pressed: Option<(Rise, Instant)>,
    /// since when a menu or a loading screen has been up
    outside: Option<Instant>,
    /// whether the world is being played (not a menu or a loading screen)
    pub in_world: bool,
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
            roads: (roads::Roads::default(), None),
            trip: None,
            job: None,
            struck_at: None,
            more: false,
            site: None,
            spot: None,
            left: HashMap::new(),
            names: Vec::new(),
            aside: HashMap::new(),
            vain: HashMap::new(),
            haunts: (Vec::new(), None),
            paced: None,
            chiefs: Vec::new(),
            drilled: None,
            gangs: Vec::new(),
            odds: None,
            sought: None,
            afar: Vec::new(),
            area: None,
            prizes: Vec::new(),
            projects: Vec::new(),
            still: wait::Still::default(),
            sealed: None,
            prize: None,
            refuge: None,
            bodies: HashMap::new(),
            threat: None,
            ran: Vec::new(),
            mending: None,
            dosed: None,
            chase: None,
            looked: None,
            passed: None,
            tries: HashMap::new(),
            lore: Lore::default(),
            camp: (camp::Camp::default(), None),
            memory: Memory::load(state_dir),
            told: None,
            goal: None,
            journey: None,
            course: goals::course::Course::default(),
            raiders: (Vec::new(), None),
            near: (Vec::new(), None),
            scene: false,
            thrown: None,
            deeds: deeds::Deeds::default(),
            missions: Vec::new(),
            givers: None,
            hunters: lairs::Hunters::default(),
            built: Vec::new(),
            aims: None,
            perils: Vec::new(),
            hung: 0,
            fleeing: false,
            foe: None,
            sent: None,
            called: None,
            cleared: None,
            last: None,
            struck: (None, 0.0),
            out: false,
            duel: talk::tower::Duel::default(),
            arms: (0.0, None),
            hand: (0.0, 0.0),
            visit: None,
            lacks: Vec::new(),
            rolled: None,
            bombs: Vec::new(),
            fuses: HashMap::new(),
            weighed: None,
            worked: None,
            unseen: true,
            station: None,
            health: None,
            load: 0.0,
            sore: None,
            dead: None,
            lies: None,
            unfit: Vec::new(),
            peeked: None,
            prey: None,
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

    /// Whether the character is in the air: left to itself now it would fall to its death.
    pub fn aloft(&self) -> bool {
        self.in_world && matches!(Me::look(&self.bridge), Ok(Some(me)) if (me.falling || me.gliding) && !me.down)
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
            let now = talk::seconds();
            self.aside = self.memory.aside.iter().filter_map(|(what, until)| Some((what.clone(), Instant::now() + Duration::from_secs(u64::try_from(until - now).ok()?)))).collect();
            self.in_world = true;
            self.outside = None;
            return Ok(Step::Acted);
        };
        let me = Me { tells: self.arms.0, backed: self.camp.0.going.len(), ..me };
        if self.playing()? {
            self.scene = true;
            menus::skip(&self.bridge)?;
            return Ok(Step::Waited);
        }
        if std::mem::take(&mut self.scene) {
            // (A new world begins with a scene; where the character stood before it, no way led anywhere.)
            log_info!(LOG, "the scene is over");
            (self.job, self.goal, self.walker) = (None, None, self.walker.reset());
            (self.left, self.aside, self.tries) = (HashMap::new(), HashMap::new(), HashMap::new());
        }
        if self.told.is_none_or(|at| at.elapsed() > TELL) {
            log_info!(LOG, "{me}");
            self.unseen = true;
            self.told = Some(Instant::now());
        }
        if me.down {
            return self.rise(&me);
        }
        if self.lies.take().is_some() && self.dead.is_none() {
            log_info!(LOG, "its {} got it up again", camp::palbox::REVIVES);
        }
        self.dead = None;
        let me = Me { sore: self.feel_hurt(&me), ..me };
        self.keep_pace()?;
        if self.clear()? {
            return Ok(Step::Acted);
        }
        if self.last.replace(me.at).is_some_and(|last| last.far(me.at) > LEAP) {
            // (Brought back at the camp: what it was about to do was where it died.)
            (self.job, self.goal, self.walker, self.near.1) = (None, None, Walker::default(), None);
        }
        // (With one near that is about to blow up it looks more often.)
        let often = if self.fuses.is_empty() { DANGER.1 } else { DANGER.1 / 4 };
        if self.near.1.is_none_or(|at| at.elapsed() > often) {
            self.look_about(&me)?;
        }
        // (In a tower there is nowhere to run to, and the boss stands a good many blows more than it would take on elsewhere.)
        if let Some(boss) = self.boss() {
            return self.brave(&me, &boss);
        }
        if self.shut_in(&me) {
            return Ok(Step::Waited);
        }
        let danger = self.danger(&me);
        if let Some(from) = danger {
            let step = self.flee(&me, from);
            self.fleeing = true;
            return step;
        }
        self.fleeing = false;
        // (One that it is out to catch is struck, or has a sphere thrown at it, as it is.)
        let foe = self.fought(&me).filter(|o| !self.hunts(&me, &o.id)).cloned();
        if let Some(foe) = foe {
            self.watch()?;
            return self.defend(&me, &foe);
        }
        self.foe = None;
        self.act(&me)
    }

    /// Has the game run as fast as it is meant to. (Each world begins at its own pace, and a scene may have set it back.)
    fn keep_pace(&mut self) -> Result<(), BridgeError> {
        if self.paced.is_some_and(|at| at.elapsed() < PACES) {
            return Ok(());
        }
        let world = || ("WorldContextObject".to_string(), Value::from("first:PalPlayerCharacter"));
        let now = self.bridge.call(CLOCK, "GetGlobalTimeDilation", Value::Object([world()].into_iter().collect()))?["return"].float();
        if (now - FASTER as f64).abs() > 0.01 {
            self.bridge.call(CLOCK, "SetGlobalTimeDilation", Value::Object([world(), ("TimeDilation".to_string(), Value::from(FASTER as f64))].into_iter().collect()))?;
            log_info!(LOG, "the game runs {FASTER} times as fast now, it was {now:.1}");
        }
        self.paced = Some(Instant::now());
        Ok(())
    }

    /// Looks who is near. (One in a sphere that has shut is told of as if it still fought; it does nothing until it is out.)
    fn look_about(&mut self, me: &Me) -> Result<(), BridgeError> {
        self.look_at_arms()?;
        let mut near = senses::others(&self.bridge, me.at, wilds::SEEN.1)?;
        near.retain(|o| self.thrown.as_ref().is_none_or(|thrown| thrown.pal.id != o.id));
        self.afar = near.iter().filter(|o| me.at.far(o.at) >= FRESH).cloned().collect();
        near.retain(|o| me.at.far(o.at) < DANGER.0);
        // (Where people shoot is kept in mind: the next way leads around it.)
        let now = Instant::now();
        let armed: Vec<Place> = near.iter().filter(|o| o.armed()).map(|o| o.at).collect();
        self.gangs.retain(|(at, seen)| seen.elapsed() < GANG.1 && !armed.iter().any(|other| other.far(*at) < GANG.0 / 3.0));
        self.gangs.extend(armed.into_iter().map(|at| (at, now)));
        // (And where those are that blow themselves up, as far as they can be seen.)
        self.bombs = near.iter().chain(&self.afar).filter(|o| o.bomb()).map(|o| o.at).collect();
        self.fuses.retain(|id, _| near.iter().any(|o| o.id == *id && o.lit));
        for one in near.iter().filter(|o| o.lit && !o.owned) {
            self.fuses.entry(one.id.clone()).or_insert(now);
        }
        self.walker.shun = self.shunned(me);
        self.near = (near, Some(Instant::now()));
        Ok(())
    }

    /// Whether this is the Pal it is out to catch, and it is well enough to go on with that.
    fn hunts(&self, me: &Me, id: &str) -> bool {
        me.health > HURT && !self.aside.contains_key(id) && matches!(&self.goal, Some(Goal::Catch(pal)) if pal.id == id)
    }

    /// Whether the game shows a scene, in which the character does nothing.
    fn playing(&self) -> Result<bool, BridgeError> {
        let scenes = reference(&self.bridge.get("first:PalPlayerController", &["CutsceneComponent"])?[0]);
        let Some(scenes) = scenes else { return Ok(false) };
        Ok(self.bridge.call(&scenes, "IsPlayingCutscene", Value::Null)?["return"].flag())
    }

    /// Looks where somebody is out now who is too strong, and attacks on sight.
    fn look_for_lairs(&mut self, me: &Me) -> Result<(), BridgeError> {
        if self.hunters.lairs.is_empty() {
            self.hunters = lairs::hunters(&self.bridge)?;
            log_info!(LOG, "{} places are known where somebody attacks on sight", self.hunters.lairs.len());
        }
        let night = wilds::gets_dark(&self.bridge)?;
        let perils = lairs::perils(&self.hunters.lairs, me.at, FORESEES, night, me.level + STRONGER);
        if perils.len() != self.perils.len() {
            log_debug!(LOG, "{} places to keep away from within {:.0} m, by {}", perils.len(), FORESEES / 100.0, if night { "night" } else { "day" });
        }
        self.walker.lairs.clone_from(&perils);
        self.perils = perils;
        Ok(())
    }

    /// Brings a dead character back; but for a while it lies there, when somebody goes along who can get it up again.
    fn rise(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let since = self.lies.get_or_insert_with(Instant::now).elapsed();
        if self.dead.is_none() && since < HELPED && self.camp.0.goes(camp::palbox::REVIVES) {
            return Ok(Step::Waited);
        }
        if self.dead.is_none() {
            self.dead = Some(Instant::now());
            (self.job, self.goal, self.walker) = (None, None, Walker::default());
            // (Started anew while it lies there, it is the same death.)
            if self.memory.grave.is_none_or(|grave| grave.far(me.at) > NEAR) {
                self.memory.deaths += 1;
            }
            self.memory.grave = Some(me.at);
            self.camp.1 = None;
            self.memory.save();
            log_info!(LOG, "the character died ({} times so far)", self.memory.deaths);
        }
        let what = menus::rise(&self.bridge.ui()?);
        // (What a press brings up takes a moment; pressed again and again it may never come. Nor does it when the presses fall
        // in step with the screen closing and opening: after a while they come at another pace.)
        let again = if self.dead.is_some_and(|at| at.elapsed() > AGAIN * 4) { AGAIN / 2 } else { AGAIN };
        if what == Rise::Wait || self.pressed.as_ref().is_some_and(|(last, at)| *last == what && at.elapsed() < again) {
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
        self.watch()?;
        if self.stir(me)? {
            return Ok(Step::Acted);
        }
        if let Some(pal) = self.engaged(me) {
            return self.catch(me, &pal);
        }
        if let Some(foe) = self.wards(me, STRIDES.0 * 4) {
            return self.defend(me, &foe);
        }
        self.feel_ill(me);
        if self.ails() {
            self.take_remedy(me)?;
            if let Some(step) = self.withdraw(me)? {
                return Ok(step);
            }
        }
        self.pass(me)?;
        if self.job.is_some() {
            return self.go_on(me);
        }
        if std::mem::take(&mut self.more) {
            if let Some(Goal::Gather(wanted)) = self.goal.clone().filter(|_| self.weighed.is_some_and(|at| at.elapsed() < STRIDES.0 * 4)) {
                return self.look_for(me, &wanted);
            }
        }
        // (Weighing everything takes as long as running two metres does, and a corner is missed by less: on a long walk it does so
        // now and then, and the steps between only follow the way. Where that winds it waits: run on unseeing there it ends below.)
        let every = if self.walker.winds(me.at) { STRIDES.0 * 4 } else { STRIDES.0 };
        if let Some(goal) = self.goal.clone().filter(|goal| self.walks(me, goal) && self.weighed.is_some_and(|at| at.elapsed() < every)) {
            let buildings = std::mem::take(&mut self.built);
            let step = self.carry_out(me, goal, &buildings);
            self.built = buildings;
            return step;
        }
        let (goal, bag, buildings) = self.weigh(me)?;
        // (Where a Pal it is on its way to walks to, its way leads from then on.)
        // (An effigy by the way is a detour and no journey: what it set out for it goes on with after that.)
        if matches!(goal, Goal::Seek(..) | Goal::Visit(..) | Goal::Go(..) | Goal::Boss(..) | Goal::Defend(_)) {
            self.journey = Some(goal.clone());
        } else if matches!(goal, Goal::Build(_) | Goal::Make(..) | Goal::Work(_) | Goal::Station(..) | Goal::Upgrade(_) | Goal::Research(..) | Goal::Expedite(_) | Goal::Hatch(_))
            && self.memory.camp.is_some_and(|camp| me.at.flat(camp) < AT_CAMP)
        {
            // (Busy at the base it has set out for nowhere: all there is to do there comes first again.)
            self.journey = None;
        }
        if matches!(
            goal,
            Goal::Build(_) | Goal::Make(..) | Goal::Repair(_) | Goal::Store(..) | Goal::Regain(_) | Goal::Station(..) | Goal::Upgrade(_) | Goal::Research(..) | Goal::Expedite(_) | Goal::Hatch(_)
        ) && self.attacked(me)?
        {
            self.close()?;
            return Ok(Step::Acted);
        }
        if let Some(to) = goal.leads().filter(|to| me.at.flat(*to) > CAMP / 2.0 && !matches!(goal, Goal::Defend(_))) {
            let to = self.by_way_of(me, to);
            if self.turn_aside(me, to, &goals::besides(&bag, &self.lore))? {
                return Ok(Step::Acted);
            }
        }
        let step = self.carry_out(me, goal, &buildings);
        self.built = buildings;
        step
    }

    /// Whether the character is still on its way to where this is done, and not about to be there.
    fn walks(&self, me: &Me, goal: &Goal) -> bool {
        match goal {
            Goal::Build(what) if !camp::ANYWHERE.contains(what) => self.memory.camp.is_some_and(|camp| me.at.flat(camp) > CAMP / 2.0),
            _ => goal.leads().is_some_and(|to| me.at.flat(to) > if goal.at().is_some() { STRIDES.2 } else { STRIDES.1 }),
        }
    }

    /// Does the next bit of this, or goes on to where it is done.
    fn carry_out(&mut self, me: &Me, goal: Goal, buildings: &[Building]) -> Result<Step, BridgeError> {
        if let Some(step) = self.travels(me, &goal)? {
            return Ok(step);
        }
        match goal {
            Goal::Gather(wanted) => self.look_for(me, &wanted),
            Goal::Work(at) => self.work(me, &at),
            Goal::Make(what, n, bench) => self.make(me, what, n, &bench),
            Goal::Build(what) => self.build(me, what, buildings),
            Goal::Catch(pal) => self.catch(me, &pal),
            Goal::Defend(foe) => self.ward_off(me, &foe),
            Goal::Station(palbox, along) => self.station(me, &palbox, along),
            Goal::Upgrade(palbox) => self.upgrade(me, &palbox),
            Goal::Research(lab, what) => self.research(me, &lab, what),
            Goal::Expedite(station) => self.expedite(me, &station),
            Goal::Hatch(nest) => self.hatch(me, &nest),
            Goal::Learn(what) => {
                self.lore.learn(&self.bridge, me, what)?;
                self.unseen = true;
                self.tried(what, 2, "it is not learnt");
                Ok(Step::Waited)
            }
            Goal::Eat(slot) => self.eat(me, &slot),
            Goal::Feed(slot, pal) => self.feed(&slot, &pal),
            Goal::Use(slot, item, pal) => self.use_up(me, &slot, &item, pal.as_deref()),
            Goal::Wear(new, old, item) => self.wear(&new, &old, &item),
            Goal::Repair(bench) => self.repair(me, &bench),
            Goal::Grow => self.grow(me),
            Goal::Guide => self.open_guide(),
            Goal::Glide => self.glide(),
            Goal::Store(chest, all) => self.store(me, &chest, &all, buildings),
            Goal::Regain(chest) => self.regain(me, &chest),
            Goal::Shed(all) => self.shed(me, &all),
            goal => self.travel(me, goal),
        }
    }

    /// Goes on to where a goal leads; whatever else a goal asks for is not done here.
    fn travel(&mut self, me: &Me, goal: Goal) -> Result<Step, BridgeError> {
        match goal {
            Goal::Visit(area, place) => {
                match self.walker.to(&self.bridge, me, place, HAUNT / 5.0)? {
                    Progress::Walking => {}
                    Progress::There => self.put_aside(&area, "it is not noticed there"),
                    Progress::Stuck => self.put_aside(&area, "no way leads there"),
                }
                Ok(Step::Acted)
            }
            Goal::Collect(name, place) => {
                let long = DALLIES.0 + Duration::from_secs_f64(me.at.far(place) / DALLIES.1);
                let (_, until) = self.prize.take_if(|(old, _)| *old == name).unwrap_or_else(|| (name.clone(), Instant::now() + long));
                self.prize = Some((name.clone(), until));
                if Instant::now() > until {
                    self.put_aside_for(&name, "it takes too long to get there", COLLECTS.1);
                    return Ok(Step::Acted);
                }
                let why = match self.walker.to(&self.bridge, me, place, COLLECTS.0)? {
                    Progress::Walking => return Ok(Step::Acted),
                    Progress::There if self.take_up(place)? => return Ok(Step::Acted),
                    Progress::There => "it is not to be had there",
                    Progress::Stuck => "no way leads there",
                };
                self.put_aside_for(&name, why, COLLECTS.1);
                Ok(Step::Acted)
            }
            Goal::Seek(kind, place) => {
                // (One that walks about is not run after at every step it takes: it is near enough to where it was.)
                let same = self.sought.as_ref().filter(|(old, at)| *old == kind && at.far(place) < HAUNT && me.at.flat(*at) > HAUNT * 2.0).map(|(_, at)| *at);
                let place = same.unwrap_or(place);
                let before = self.sought.replace((kind.clone(), place));
                if before.as_ref().is_none_or(|(old, at)| *old != kind || at.far(place) > HAUNT) {
                    log_debug!(LOG, "to a {kind} {:.0} m off at {:.0} {:.0}, before that to {before:?}", me.at.flat(place) / 100.0, place.x, place.y);
                }
                let why = match self.walker.to(&self.bridge, me, place, HAUNT)? {
                    Progress::Walking => return Ok(Step::Acted),
                    Progress::There => format!("there is no {kind} here to be caught now"),
                    Progress::Stuck => "no way leads there".to_string(),
                };
                // (One that was seen there is left aside itself: it walks on, and would be run after from place to place.)
                let seen = self.near.0.iter().chain(&self.afar).filter(|pal| pal.kind == kind && pal.at.far(place) < HAUNT * 2.0).map(|pal| pal.id.clone());
                for name in seen.chain([wilds::name(place)]).collect::<Vec<_>>() {
                    self.put_aside(&name, &why);
                }
                // (Where they live there are none at this time of day, as like as not: it does not go from one such place to the next for ever.)
                self.tried(&pals::hunt(&kind), VAINLY, "there are none where it looked");
                Ok(Step::Acted)
            }
            Goal::Boss(name, place) => self.go_for(me, &name, place),
            Goal::Leave(out) => self.go_out(me, out),
            Goal::Fetch(grave) => self.fetch(me, grave),
            Goal::Go(mission, place) => self.go_and_talk(me, mission, place),
            Goal::Home(camp) => {
                if self.walker.to(&self.bridge, me, camp, AT_CAMP * 0.5)? == Progress::Stuck {
                    self.put_aside("Home", "no way leads to the camp");
                }
                Ok(Step::Acted)
            }
            _ => Ok(Step::Waited),
        }
    }

    /// Whether somebody is at the character now: then nothing is built, made or repaired until they are dealt with.
    fn attacked(&mut self, me: &Me) -> Result<bool, BridgeError> {
        self.look_about(me)?;
        let now = Me::look(&self.bridge)?.map_or(me.health, |now| now.health);
        let who = self.near.0.iter().find(|o| pals::at_it(o, me.at)).map(|o| o.kind.clone());
        if let Some(who) = &who {
            log_info!(LOG, "attacked by a {who} (health {:.0}%): nothing is built now", now * 100.0);
        }
        Ok(who.is_some() || now < me.health - 0.02)
    }

    /// Whether a mission asks for a Pal of this kind to be caught: none for somebody who can be given one that it has already.
    fn hunted(&self, kind: &str) -> bool {
        let has = || self.camp.0.going.iter().chain(&self.camp.0.waits).any(|one| one == kind);
        self.wanted(kind) && !has() || self.missions.iter().any(|m| matches!(m.task, Task::Catch(Some(wanted)) if wanted == kind))
    }

    /// Whether somebody asks to be given a Pal of this kind, or to be shown one.
    fn wanted(&self, kind: &str) -> bool {
        self.missions.iter().any(|m| m.task.asks().contains(&kind))
    }

    /// Whether somebody asks for this Pal: by its kind, or by what it can do.
    fn wants(&self, pal: &camp::palbox::Own) -> bool {
        self.missions.iter().any(|m| m.task.asks().iter().any(|what| pal.is(what)))
    }

    /// Opens the survival guide, which a mission asks for, and closes it again.
    fn open_guide(&mut self) -> Result<Step, BridgeError> {
        self.walker.stop(&self.bridge)?;
        self.bridge.input(&[Input::Tap("Escape")])?;
        pause(900);
        let pressed = GUIDE.iter().find_map(|text| self.bridge.ui().and_then(|ui| menus::press(&self.bridge, &ui, text)).ok().filter(|done| *done)).is_some();
        pause(1500);
        self.close()?;
        self.camp.1 = None;
        self.tried(GUIDED, 3, if pressed { "the game does not count it" } else { "it is not in the menu" });
        Ok(Step::Acted)
    }

    /// Eats something, as choosing it in the pack does.
    fn eat(&mut self, me: &Me, slot: &str) -> Result<Step, BridgeError> {
        let who = self.bridge.get(&me.parameter, &["IndividualId"])?[0].take();
        self.bridge.call(slot, "RequestUseToCharacter", json!({ "TargetCharacterID": who, "UseNum": 1 }))?;
        if soon(200, || Ok(Me::look(&self.bridge)?.is_some_and(|now| now.food > me.food)))? {
            self.tries.remove("Eat");
        } else {
            self.tried("Eat", 20, "it does not fill");
        }
        Ok(Step::Acted)
    }

    /// Gets back what the character carried when it died: goes there, and takes everything out of the bag.
    fn fetch(&mut self, me: &Me, grave: Place) -> Result<Step, BridgeError> {
        // (It may have rolled some way off: what counts is where it is now, as soon as that can be seen.)
        let bag = if me.at.flat(grave) < GRAVE * 5.0 { gather::bag(&self.bridge, grave)? } else { None };
        if bag.is_none() && me.at.flat(grave) > GRAVE {
            if self.walker.to(&self.bridge, me, grave, GRAVE * 0.7)? == Progress::Stuck {
                self.put_aside("Fetch", "no way leads to what was dropped");
            }
            return Ok(Step::Acted);
        }
        let Some(at) = bag else {
            log_info!(LOG, "what was dropped is no longer there");
            self.memory.grave = None;
            self.memory.save();
            return Ok(Step::Acted);
        };
        if me.at.flat(at) > NEAR {
            if self.walker.to(&self.bridge, me, at, NEAR * 0.8)? == Progress::Stuck {
                self.put_aside("Fetch", "no way leads to what was dropped");
            }
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        self.bridge.input(&[Input::Look([me.at.yaw(at), me.at.pitch(at, EYES).clamp(-15.0, 15.0)])])?;
        soon(300, || Ok(Me::look(&self.bridge)?.is_some_and(|now| now.offered.is_some())))?;
        self.bridge.input(&[Input::Tap("F")])?;
        let took = soon(1200, || menus::press(&self.bridge, &self.bridge.ui()?, "Take All"))?;
        let had = me.load;
        soon(600, || Ok(Me::look(&self.bridge)?.is_some_and(|now| now.load > had)))?;
        if self.bridge.shown(CHEST)?.is_some() {
            self.bridge.input(&[Input::Tap("Escape")])?;
            soon(500, || Ok(self.bridge.shown(CHEST)?.is_none()))?;
        }
        if took {
            log_info!(LOG, "took back what was dropped");
            // (What a mission asks for may be among it: where that leads is looked at anew.)
            self.camp.1 = None;
        }
        self.tried("Fetch", 4, "the bag does not empty");
        Ok(Step::Acted)
    }

    /// Spends a point on the character: by turns on stamina, what it can carry, health, and what it can carry again. (All that it does
    /// takes stamina: running, climbing, gliding and stepping aside from blows; and with the ore for a sword on its back it can hardly run.)
    fn grow(&mut self, me: &Me) -> Result<Step, BridgeError> {
        let point = ["最大SP", "所持重量", "最大HP", "所持重量"][usize::try_from(me.points + me.level).unwrap_or(0) % 4];
        self.bridge.call("first:PalPlayerController", "AddPlayerStatusPoint_ToServer", json!({ "AddStatusPointArray": [{ "StatusName": point, "StatusPoint": 1 }] }))?;
        if soon(500, || Ok(Me::look(&self.bridge)?.is_some_and(|now| now.points < me.points)))? {
            self.tries.remove("Grow");
        } else {
            self.tried("Grow", 5, "the point is not spent");
        }
        Ok(Step::Waited)
    }

    /// Leaves something aside for a while.
    fn put_aside(&mut self, what: &str, why: &str) {
        self.put_aside_for(what, why, LEAVE);
    }

    /// Leaves something aside for so long.
    fn put_aside_for(&mut self, what: &str, why: &str, long: Duration) {
        log_info!(LOG, "left aside for now: {what} ({why})");
        self.leave_for(what, long);
    }

    /// Leaves something aside for so long from now on, whatever it was before.
    fn leave_for(&mut self, what: &str, long: Duration) {
        self.tries.remove(what);
        self.aside.insert(what.to_string(), Instant::now() + long);
        // (Started anew it does not go back to it at once either.)
        let now = talk::seconds();
        self.memory.aside.retain(|_, until| *until > now);
        self.memory.aside.insert(what.to_string(), now + long.as_secs() as i64);
        self.memory.save();
        // (What comes instead is chosen at once, or it would stand there until the next time everything is weighed.)
        self.weighed = None;
    }

    /// Whether it has given up hunting this kind for now.
    fn given_up(&self, kind: &str) -> bool {
        self.aside.contains_key(&pals::hunt(kind))
    }

    /// Counts one more try at something; after `most` of them it is left aside. Whether it is now.
    fn tried(&mut self, what: &str, most: u32, why: &str) -> bool {
        let tries = self.tries.entry(what.to_string()).or_insert(0);
        *tries += 1;
        let over = *tries >= most;
        if over {
            self.put_aside(what, why);
        }
        over
    }

    /// Takes a tool in hand that is not broken; whether there is one.
    fn wield(&mut self, tool: &str) -> Result<bool, BridgeError> {
        let all = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.spawnedWeaponsArray"])?;
        let all: Vec<String> = all[0].list().iter().filter(|v| v["class"].s().contains(tool)).filter_map(reference).collect();
        let left = self.bridge.ask(&all.iter().map(|id| Ask::call(id, "GetDurability", Value::Null)).collect::<Vec<_>>())?;
        let whole: Vec<String> = all.into_iter().zip(left).filter(|(_, v)| v["return"].as_f64().is_none_or(|left| left > 0.0)).map(|(id, _)| id).collect();
        self.hold(&whole)
    }

    /// Takes one of these tools or weapons in hand, turning the wheel until it is there; whether it is.
    fn hold(&mut self, whole: &[String]) -> Result<bool, BridgeError> {
        for _ in 0..8 {
            let told = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.spawnedWeaponsArray", "ShooterComponent.HasWeapon"])?;
            let is = |v: &Value| reference(v).is_some_and(|id| whole.contains(&id));
            if is(&told[1]) {
                return Ok(true);
            }
            if !told[0].list().iter().any(is) {
                break;
            }
            self.bridge.input(&[Input::Tap("MouseScrollDown")])?;
            let had = reference(&told[1]);
            soon(500, || Ok(reference(&self.bridge.get("first:PalPlayerCharacter", &["ShooterComponent.HasWeapon"])?[0]).is_some_and(|now| Some(now) != had)))?;
        }
        Ok(false)
    }
}
