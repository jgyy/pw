//! Catching Pals: getting near one, aiming at it from the camera as the game does, and throwing a sphere.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use super::senses::{self, Me, Other};
use super::walk::{self, feel, steer, turn, Progress};
use super::{
    goals::{missions::Task, Goal},
    pause, Player, Step, EYES, HURT, WEIGH,
};
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, BridgeError, Input};
use crate::logging::Logger;
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.pals");

/// Where the game keeps its rules.
const SETTINGS: &str = "first:PalGameSetting";
/// How near a Pal the character throws from.
const THROW: f64 = 650.0;
/// How near a Pal is too near to throw at, and how far down it looks at the most to aim, in degrees.
const CLOSE: f64 = 330.0;
/// See [`CLOSE`].
const STEEP: f64 = -35.0;
/// How much higher or lower a Pal may stand to be thrown at, as a share of how far off it is.
const SLOPE: f64 = 0.45;
/// How many levels above its own a Pal may be to be caught.
const ABOVE: i64 = 1;
/// How far Pals are gone after.
const REACH: f64 = 4000.0;
/// How likely a sphere must be to hold a Pal, by the game's own reckoning, for one to be thrown while the Pal can still
/// be weakened; and when another blow would kill it. (One thrown at a Pal in full health holds one time in five.)
const LIKELY: (f64, f64) = (0.7, 0.35);
/// How likely it must be to hold one of a kind it never caught, when another blow would kill it, and how many spheres such a
/// one is worth: that is what the spheres are for.
const NEW: (f64, u32) = (0.1, 9);
/// How much of a Pal's health a blow is taken to cost at the most, as a share of what the last one did.
const BLOW: f64 = 1.1;
/// How many seconds' worth of its blows one of the character's own takes at the most: what took more was its Pal's.
const OWN: f64 = 2.0;
/// How likely the worst chance for a sphere is at one that a mission asks for, and how many it is worth: it may be days until the
/// next one comes by.
const ASKED: (f64, u32) = (0.04, 20);
/// The kinds of spheres, by their items' names, and what the game calls their strength.
const SPHERES: [(&str, &str); 7] = [
    ("PalSphere", "Normal"),
    ("PalSphere_Mega", "Mega"),
    ("PalSphere_Giga", "Giga"),
    ("PalSphere_Tera", "Tera"),
    ("PalSphere_Master", "Master"),
    ("PalSphere_Legend", "Legend"),
    ("PalSphere_Ultimate", "Ultimate"),
];
/// The health the character needs to begin with a Pal (it breaks off when hurt, as it does with anybody).
pub(super) const FIT: f64 = 0.75;
/// How often it is looked at what there is to strike with.
const ARMS: Duration = Duration::from_secs(10);
/// How near it strikes from.
const ARM: f64 = 190.0;
/// From how near it fights, and for how long at a time before all else is looked at again.
const BOUT: (f64, Duration) = (700.0, Duration::from_millis(2600));
/// How much of its health the character may lose in one such bout until all else is looked at again, and how long the keys stay
/// held at the most while it does that: it runs on meanwhile.
const ROUNDS: (f64, u64) = (0.2, 500);
/// For how long no blow has hit a Pal that a mission asks for, or a new one, until it is thrown a sphere that holds it so likely:
/// one that runs away gets no weaker.
const RUNS: (Duration, f64) = (Duration::from_millis(2500), 0.18);
/// How far ahead of a Pal that runs it goes, in seconds.
const AHEAD: f64 = 0.15;
/// What a Pal does besides attacking, by parts of its action's class. (Each attack has an action named after itself, such as
/// `BP_ActionAirCanon_C`: there are hundreds of them.)
const PEACE: [&str; 27] = [
    "Turn",
    "Reaction",
    "Rest",
    "Escape",
    "Discovery",
    "Encount",
    "Damage",
    "Happy",
    "Work",
    "Architecture",
    "Sleep",
    "Death",
    "Dead",
    "Dying",
    "Ceremony",
    "Spawn",
    "Mining",
    "NPC",
    "Wait",
    "Eat",
    "Idle",
    "Stun",
    "Capture",
    "Landing",
    "Jump",
    "Swim",
    "Fun",
];
/// How near an attack is rolled away from, and how often at the most.
const ROLL: (f64, Duration) = (900.0, Duration::from_millis(1800));
/// How long a Pal is gone after without getting nearer to it or a blow telling on it.
const VAIN: Duration = Duration::from_secs(10);
/// How long it strikes at one within reach without a blow telling until it steps back: right at it they go past.
const PAST: Duration = Duration::from_millis(2000);
/// How long it strikes at one within reach without a blow telling until the button is pressed anew.
const ANEW: Duration = Duration::from_millis(1000);
/// How much longer than straight on the way to a Pal may be for it to be run at: as a share, and besides.
const CLEAR: (f64, f64) = (1.3, 120.0);
/// How long it goes by the way that leads to a Pal after it ran against something.
const ROUND: Duration = Duration::from_millis(2500);
/// How much longer than straight on the way to a Pal may be for it to be gone after at all, as a share and besides, and
/// how many are looked at.
const WORTH: (f64, f64, usize) = (2.2, 1000.0, 8);
/// How many spheres one Pal is worth.
const MISSES: u32 = 4;
/// How often it tries to throw at one Pal when no sphere leaves the hand.
const HANDS: u32 = 8;
/// How many steps (blows, and steps after it) it takes at the most to weaken one.
const BLOWS: u32 = 120;
/// What it does not strike with, by parts of the classes' names: what shoots.
const SHOOTS: [&str; 5] = ["Bow", "Gun", "Rifle", "Launcher", "Grenade"];
/// How near somebody who fights is for the character to fight back.
pub(super) const ATTACK: f64 = 1100.0;
/// The health it must have left after a fight, by what it reckons, not to run from it when it is light enough to run.
const LOST: f64 = 0.08;
/// How much health a second of its blows takes from a Pal, in points, with the steps between them, for each point of damage of
/// what it strikes with (over 31 fights: 53 a second with a bat of 50); and the damage taken for granted until that is looked
/// at. And the share of its own health that a Pal of its level takes from it in a second.
const TELLS: (f64, f64) = (1.1, 50.0);
/// See [`TELLS`].
const HURTS: f64 = 0.025;
/// How the names of the kinds begin that are bosses out in the land, how many times as long they stand its blows as others with as
/// much health, and how many times as hard they strike.
const BOSS: (&str, f64, f64) = ("BOSS_", 1.8, 1.5);
/// From how far off somebody with a gun shoots, and how near to each other Pals of a kind help each other.
const SHOT: f64 = 2500.0;
/// See [`SHOT`].
const BAND: f64 = 1000.0;
/// The health under which its own Pal is to help with one it is out to catch, before others join in.
const HELP: f64 = 0.7;
/// How many seconds of its own blows a Pal must be good for to have that help from the first on.
const TOUGH: f64 = 10.0;
/// How few seconds of the character's blows one that is wanted must be good for, for no Pal to be sent out at it.
const WEAK: f64 = 5.0;
/// How long the key is held to send out the Pal that goes with the character, and how often that is tried.
pub(super) const SEND: (u64, Duration) = (300, Duration::from_secs(12));
/// How long the key is held to aim before the sphere is let go.
const AIM: Duration = Duration::from_millis(900);
/// How long it goes on aiming at a Pal that runs, until it is slower than this (in centimetres a second).
const CALM: (Duration, f64) = (Duration::from_millis(3500), 180.0);
/// How near the view must be to where it aims, in degrees, for the sphere to be let go.
const ON: f64 = 1.5;
/// How fast a sphere flies, in centimetres a second, and how long it takes to leave the hand.
const FLIES: (f64, f64) = (2500.0, 0.1);
/// How long a sphere may take to close on a Pal, or to let it out again.
const HOLDS: Duration = Duration::from_secs(12);
/// How long a sphere may take to strike.
const STRIKES: Duration = Duration::from_millis(1800);

/// A sphere that has shut about a Pal.
#[derive(Debug)]
pub(super) struct Thrown {
    /// the Pal in it
    pub(super) pal: Other,
    /// how many Pals had been caught before
    caught: i64,
    /// when it shut
    at: Instant,
}

/// How it goes with the Pal the character is after.
#[derive(Debug)]
pub(super) struct Chase {
    /// the Pal
    id: String,
    /// how near it has come to it
    nearest: f64,
    /// the health the Pal had left
    health: f64,
    /// when it last came nearer, or a blow told
    told: Instant,
    /// since when it is within reach without a blow telling
    reached: Option<Instant>,
    /// when it last ran against something on the straight way there
    blocked: Option<Instant>,
}

impl Chase {
    /// The beginning of one.
    fn new(pal: &Other, far: f64) -> Chase {
        Chase { id: pal.id.clone(), nearest: far, health: pal.health, told: Instant::now(), reached: None, blocked: None }
    }

    /// Takes in how far off the Pal is now; whether it is still worth going after.
    fn goes_on(&mut self, pal: &Other, far: f64) -> bool {
        if far < self.nearest - 100.0 || pal.health < self.health - 1.0 {
            if pal.health < self.health {
                self.reached = None;
            }
            (self.nearest, self.health, self.told) = (far.min(self.nearest), pal.health, Instant::now());
        }
        self.told.elapsed() < VAIN
    }
}

/// What the hunt for a kind is called where tries are counted.
pub(super) fn hunt(kind: &str) -> String {
    format!("{kind} hunt")
}

/// Whether an action of this class is an attack.
fn attacks(action: &str) -> bool {
    action.starts_with("BP_Action") && !PEACE.iter().any(|part| action.contains(part))
}

/// The Pals among these that are wild and not too strong to be caught.
pub fn worth_a_sphere(all: &[Other], me: &Me) -> Vec<Other> {
    all.iter().filter(|o| !o.person && !o.owned && o.level <= me.level + ABOVE).cloned().collect()
}

/// The Pals about that could be caught, the nearest first.
pub fn catchable(near: &[Other], me: &Me) -> Vec<Other> {
    near.iter().filter(|o| !o.person && !o.owned && o.level <= me.level + ABOVE && me.at.far(o.at) < REACH && (me.at.z - o.at.z).abs() < 800.0).cloned().collect()
}

/// Where to look from `eye` (yaw and pitch) for the crosshair to be on the middle of what stands at `at`. (The game
/// throws at what the crosshair is on, and a sphere falls but a hand's breadth on its way: aimed any higher it flies
/// over the small ones.)
fn aim(eye: Place, at: Place) -> [f64; 2] {
    [eye.yaw(at), eye.pitch(at, 0.0).max(STEEP)]
}

/// Who of those near is fighting the character and no stronger than `most`, when it is for the character to fight back: it
/// is well enough, or carries too much to get away.
pub(super) fn foe<'a>(near: &'a [Other], me: &Me, most: i64) -> Option<&'a Other> {
    near.iter().find(|o| at_it(o, me.at) && o.level <= most).filter(|_| stands(near, me, ATTACK) || me.load > 1.0 && !near.iter().any(|o| o.bomb() && o.fights))
}

/// How much health the next blow takes at the most, when the hardest yet took `struck` and a second of the character's own takes
/// `tells`: while its Pal is `out` that may be the Pal's.
fn hardest(struck: f64, tells: f64, out: bool) -> f64 {
    struck.max(tells).min(if out { f64::MAX } else { tells * OWN }) * BLOW
}

/// How much health a second of the character's blows takes, in points.
fn tells(me: &Me) -> f64 {
    if me.tells > 0.0 {
        me.tells
    } else {
        TELLS.0 * TELLS.1
    }
}

/// Whether the character has the health to beat all who fight within `reach` of it, one after the other: each hurts it until
/// its turn is over. (To turn its back on one that is all but beaten costs more than the last blows.)
pub(super) fn stands(near: &[Other], me: &Me, reach: f64) -> bool {
    let fights = |o: &&Other| o.fights && !o.owned && me.at.far(o.at) < if o.armed() || o.bomb() { reach.max(SHOT) } else { reach };
    if near.iter().filter(fights).any(Other::bomb) {
        return false;
    }
    let boss = |o: &Other| if o.kind.starts_with(BOSS.0) { (BOSS.1, BOSS.2) } else { (1.0, 1.0) };
    let costs = |o: &Other| (o.health / tells(me) * boss(o).0, HURTS * boss(o).1 * (o.level as f64 / me.level.max(1) as f64).powf(1.5));
    let mut foes: Vec<(f64, f64)> = near.iter().filter(fights).map(costs).collect();
    foes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (_, costs) = foes.iter().fold((0.0, 0.0), |(time, costs), (takes, hurts)| (time + takes, costs + (time + takes) * hurts));
    me.health > LOST + costs
}

/// Whether the character can take on a Pal it is not yet fighting, and those of its kind that stand by it and will help it.
pub(super) fn takes_on(near: &[Other], me: &Me, pal: &Other) -> bool {
    let band = near.iter().filter(|o| !o.owned && o.kind == pal.kind && o.at.far(pal.at) < BAND);
    stands(&band.map(|o| Other { fights: true, at: me.at, ..o.clone() }).collect::<Vec<_>>(), me, ATTACK)
}

/// Whether one of those near is fighting, and near enough to somebody at `at` for that to be who it fights.
pub(super) fn at_it(other: &Other, at: Place) -> bool {
    other.fights && !other.owned && at.far(other.at) < ATTACK
}

impl Player {
    /// Fights back: sends out a Pal to help, and strikes.
    pub(super) fn defend(&mut self, me: &Me, foe: &Other) -> Result<Step, BridgeError> {
        if self.foe.as_deref() != Some(foe.id.as_str()) {
            log_info!(LOG, "fighting off a {} of level {} (health {:.0}%)", foe.kind, foe.level, me.health * 100.0);
            self.foe = Some(foe.id.clone());
            self.job = None;
        }
        if !self.after(foe, me.at.far(foe.at)) {
            // (One that cannot be got at is left standing: what it was about to do goes on.)
            self.put_aside(&foe.id, "nothing comes of fighting it");
            return Ok(Step::Acted);
        }
        // (One of a new kind that is all but beaten is worth a sphere all the more when the character is hurt: shut in it does
        // nothing, and beaten it is lost.)
        if !foe.person && foe.level <= me.level + ABOVE && me.at.far(foe.at) < THROW && !self.aside.contains_key(&foe.id) && self.prized(foe) {
            let chance = self.chance(foe)?.unwrap_or(0.0);
            // (It is weakened first, as one that it goes after is, unless the character would not bear that.)
            let least = if me.health < super::HURT || foe.health <= self.blow(me) { NEW.0 } else { LIKELY.1 };
            if chance >= least && self.spheres(me)? > 0 {
                let most = self.bridge.call(&foe.parameter, "GetMaxHP", Value::Null)?["return"].float();
                return self.throw(me, foe, chance, most);
            }
        }
        self.send_out(me, foe)?;
        self.strike(me, foe)
    }

    /// Keeps count of how it goes with the Pal it is after, so far off; whether that is still worth it. (On a way round to it
    /// that it gets on with it comes nearer, though not in a straight line.)
    fn after(&mut self, pal: &Other, far: f64) -> bool {
        if let Some(chase) = self.chase.as_mut().filter(|chase| chase.id == pal.id && self.walker.gets_on()) {
            chase.told = Instant::now();
        }
        if self.chase.as_ref().is_none_or(|chase| chase.id != pal.id) {
            self.chase = Some(Chase::new(pal, far));
            self.struck = (None, 0.0);
        }
        let on = self.chase.as_mut().is_some_and(|chase| chase.goes_on(pal, far));
        if !on {
            self.chase = None;
        }
        on
    }

    /// Sends out the Pal that goes with the character, unless one is out already.
    pub(super) fn send_out(&mut self, me: &Me, foe: &Other) -> Result<(), BridgeError> {
        if self.sent.is_some_and(|at| at.elapsed() < SEND.1) {
            return Ok(());
        }
        // (It does not stop when one that is wanted is weak: none is sent out then, unless the character needs it badly.)
        let weak = |o: &Other| !o.owned && o.health < tells(me) * WEAK && self.prized(o);
        if me.health > super::HURT && (weak(foe) || self.near.0.iter().any(|o| at_it(o, me.at) && weak(o))) {
            return Ok(());
        }
        self.sent = Some(Instant::now());
        let Some(holder) = super::camp::party(&self.bridge)? else { return Ok(()) };
        let told = self.bridge.ask(&[Ask::call(&holder, "GetOtomoCount", Value::Null), Ask::call(&holder, "TryGetSpawnedOtomo", Value::Null)])?;
        self.out = told[0]["return"].int() > 0;
        if self.out && reference(&told[1]["return"]).is_none() {
            log_info!(LOG, "sending out a Pal to help");
            self.bridge.input(&[Input::Look([me.at.yaw(foe.at), 0.0]), Input::Hold("E", SEND.0)])?;
            pause(SEND.0 + 100);
        }
        Ok(())
    }

    /// Calls back the Pal that goes with the character, when it is out; whether it was.
    fn call_back(&mut self, me: &Me, from: &Other) -> Result<bool, BridgeError> {
        if self.called.is_some_and(|at| at.elapsed() < SEND.1) {
            return Ok(false);
        }
        let Some(holder) = super::camp::party(&self.bridge)? else { return Ok(false) };
        self.out = reference(&self.bridge.call(&holder, "TryGetSpawnedOtomo", Value::Null)?["return"]).is_some();
        if !self.out {
            return Ok(false);
        }
        log_info!(LOG, "calling its Pal back from the {}: it is weak enough", from.kind);
        (self.called, self.sent, self.out) = (Some(Instant::now()), Some(Instant::now()), false);
        self.bridge.input(&[Input::Look([me.at.yaw(from.at), 0.0]), Input::Hold("E", SEND.0)])?;
        pause(SEND.0 + 100);
        Ok(true)
    }

    /// How much health a blow takes at the most, as far as can be told: one that just began with a Pal does not know yet.
    fn blow(&self, me: &Me) -> f64 {
        hardest(self.struck.1, tells(me), self.out)
    }

    /// Stays near a Pal that a sphere has shut about, where the next one can be thrown from should it break out.
    fn stay_by(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        if me.at.far(pal.at) > THROW * 0.8 && self.walker.to(&self.bridge, me, pal.at, THROW * 0.7)? == Progress::Walking {
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        self.bridge.input(&[Input::Look([me.at.yaw(pal.at), -10.0])])?;
        Ok(Step::Waited)
    }

    /// Goes after a Pal, strikes it until it is weak (a sphere bounces off a strong one more often than not), and throws
    /// a sphere at it.
    pub(super) fn catch(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        let far = me.at.far(pal.at);
        if self.thrown.as_ref().is_some_and(|thrown| thrown.pal.id == pal.id) {
            return self.stay_by(me, pal);
        }
        if !self.after(pal, far) {
            self.walker.stop(&self.bridge)?;
            self.put_aside(&pal.id, &format!("nothing comes of going after it: {:.0} m off, {:.0} m up", me.at.flat(pal.at) / 100.0, (pal.at.z - me.at.z) / 100.0));
            return Ok(Step::Acted);
        }
        // (Asked only as its health changes: each question is a moment in which the character does nothing.)
        let (most, chance) = match self.odds.take().filter(|(id, health, ..)| *id == pal.id && (health - pal.health).abs() < 0.5) {
            Some((.., most, chance)) => (most, chance),
            None => {
                let most = self.bridge.call(&pal.parameter, "GetMaxHP", Value::Null)?["return"].float();
                (most, self.chance(pal)?.unwrap_or(1.0 - pal.health / most.max(1.0)))
            }
        };
        self.odds = Some((pal.id.clone(), pal.health, most, chance));
        if let Some((_, before)) = self.struck.0.take_if(|(id, before)| *id == pal.id && pal.health < *before) {
            self.struck.1 = self.struck.1.max(before - pal.health);
            log_debug!(LOG, "the {} has {:.0} of {most:.0} left after a blow of {:.0}: a sphere holds it at {:.0}%", pal.kind, pal.health, self.struck.1, chance * 100.0);
        }
        // (A sphere is not thrown away on one it would hardly hold: it is struck until it is weak, but not to death.)
        // (One that it only wants something of is beaten when no sphere would hold it: that leaves as much behind.)
        let (bears, prized) = (pal.health > self.blow(me), self.prized(pal));
        let runs = prized && chance >= RUNS.1 && self.chase.as_ref().is_some_and(|chase| chase.told.elapsed() > RUNS.0) && self.spheres(me)? > 0;
        if !runs && (chance < LIKELY.0 && bears || chance < LIKELY.1 && !prized) {
            self.tried(&pal.id, BLOWS, "it does not get weak");
            // (Its own Pal might beat it to death: it helps when the character is hurt, when there are more of them, and to stop one
            // that runs away.)
            let runs = !pal.fights && pal.health < most - 1.0 && far > BOUT.0;
            let tough = prized && pal.health / tells(me) > TOUGH;
            if runs || tough || me.health < HELP || self.near.0.iter().filter(|o| at_it(o, me.at)).count() > 1 {
                self.send_out(me, pal)?;
            }
            return self.strike(me, pal);
        }
        // (And the one that is out is called back from a Pal that is weak, or the next blow of its own would be the last.)
        if prized && self.call_back(me, pal)? {
            return Ok(Step::Acted);
        }
        if chance < if self.hunted(&pal.kind) { ASKED.0 } else { NEW.0 } {
            self.put_aside(&pal.id, &format!("a sphere would hold it {:.0} times in a hundred, and a blow would kill it", chance * 100.0));
            return Ok(Step::Acted);
        }
        self.throw(me, pal, chance, most)
    }

    /// Throws a sphere at a Pal that has so much health at the most, from where one gets to it: one holds it so likely.
    fn throw(&mut self, me: &Me, pal: &Other, chance: f64, most: f64) -> Result<Step, BridgeError> {
        // (Another kind of sphere holds it more or less likely.)
        self.odds = None;
        if me.at.far(pal.at) > THROW {
            // (Each step takes about a tenth of a second.)
            let steps = self.tries.entry(format!("{} afar", pal.id)).or_insert(0);
            *steps += 1;
            if *steps > 350 || self.walker.to(&self.bridge, me, pal.at, THROW * 0.8)? == Progress::Stuck {
                self.tries.remove(&format!("{} afar", pal.id));
                self.put_aside(&pal.id, "it cannot be got to");
            }
            return Ok(Step::Acted);
        }
        if (me.at.z - pal.at.z).abs() > SLOPE * me.at.flat(pal.at).max(CLOSE) {
            // (From a ledge above it the throw would have to go straight down: by the way that leads to it.)
            if self.walker.to(&self.bridge, me, pal.at, CLOSE * 1.2)? != Progress::Walking {
                self.put_aside(&pal.id, "it stands too steep for a sphere");
            }
            return Ok(Step::Acted);
        }
        if me.at.flat(pal.at) < CLOSE && !self.aside.contains_key(&format!("{} close", pal.id)) {
            // (Right at its feet the camera would look straight down: a few steps back.)
            self.bridge.input(&[Input::Look([me.at.yaw(pal.at), -10.0]), Input::Hold("S", 450)])?;
            pause(400);
            self.tried(&format!("{} close", pal.id), 12, "it keeps too close for a sphere");
            return Ok(Step::Acted);
        }
        self.walker.stop(&self.bridge)?;
        let before = self.spheres(me)?;
        let caught = self.caught()?;
        self.take_sphere(me, chance < LIKELY.1 && self.prized(pal))?;
        let since = Instant::now();
        self.bridge.input(&[Input::Hold("Q", CALM.0.as_millis() as u64 + 500)])?;
        let (mut pace, mut off) = (0.0, 0.0);
        while since.elapsed() < AIM || (pace > CALM.1 || off > ON) && since.elapsed() < CALM.0 {
            if let (Some(eye), Some((at, goes))) = (self.eye()?, self.goes(&pal.id)?) {
                // (At where it will be when the sphere gets there.)
                let time = eye.far(at) / FLIES.0 + FLIES.1;
                pace = goes.far(Place::default());
                let to = aim(eye, Place { x: at.x + goes.x * time, y: at.y + goes.y * time, z: at.z });
                let view = self.bridge.get("first:PalPlayerController", &["ControlRotation.Yaw", "ControlRotation.Pitch"])?;
                off = turn(view[0].float(), to[0]).hypot(turn(view[1].float(), to[1]));
                self.bridge.input(&[Input::Look(to)])?;
            }
            pause(40);
        }
        self.bridge.input(&[Input::Release("Q")])?;
        // (While the sphere shakes the Pal is told to be on its way into it: that is not waited for, see [`Player::watch`].)
        let thrown = Instant::now();
        while thrown.elapsed() < STRIKES {
            pause(100);
            let holding = self.held(pal)?;
            if holding || self.caught()? > caught {
                self.thrown = Some(Thrown { pal: pal.clone(), caught, at: Instant::now() });
                // (It begins anew with it should it break out, but knows how hard it strikes it.)
                (self.near.1, self.chase) = (None, Some(Chase::new(pal, me.at.far(pal.at))));
                return Ok(Step::Acted);
            }
        }
        (self.weighed, self.chase) = (None, Some(Chase::new(pal, me.at.far(pal.at))));
        let moved = self.place_of(&pal.id)?.map_or(0.0, |at| at.far(pal.at));
        let left = self.spheres(me)?;
        if left >= before {
            // (Somebody hit it just then.)
            log_info!(LOG, "no sphere left the hand for the {}: once more", pal.kind);
            self.tried(&format!("{} hand", pal.id), HANDS, "no sphere leaves the hand");
            return Ok(Step::Acted);
        }
        log_info!(
            LOG,
            "the sphere missed the {} (it would hold it at {:.0}%, {:.0}% of its health left, {} spheres of {before}; {:.1} m off, {:.1} m up, it moved {:.1} m, {:.1} m/s)",
            pal.kind,
            chance * 100.0,
            pal.health / most.max(1.0) * 100.0,
            left,
            me.at.flat(pal.at) / 100.0,
            (pal.at.z - me.at.z) / 100.0,
            moved / 100.0,
            pace / 100.0
        );
        self.missed(pal);
        Ok(Step::Acted)
    }

    /// Whether a Pal is worth more caught than beaten: one of a kind it never caught, or one that a mission wants caught.
    pub(super) fn prized(&self, pal: &Other) -> bool {
        let any = self.missions.iter().any(|m| matches!(m.task, Task::Catch(None)));
        self.deeds.records.caught.get(&pal.kind).is_none_or(|n| *n == 0) || any || self.hunted(&pal.kind)
    }

    /// Leaves out the Pals that no way leads to, or too long a one; those a sphere can be thrown at from here stay. (The
    /// nearest are looked at; the one it is after was looked at when it began.)
    pub(super) fn within_reach(&mut self, me: &Me, pals: &mut Vec<Other>) -> Result<(), BridgeError> {
        pals.truncate(WORTH.2);
        let ways = walk::ways(&self.bridge, me, &pals.iter().map(|p| p.at).collect::<Vec<_>>())?;
        let after = self.chase.as_ref().map(|chase| chase.id.as_str());
        let mut ways = ways.into_iter();
        pals.retain(|p| {
            let (far, flat) = (me.at.far(p.at), me.at.flat(p.at));
            let leads = ways.next().is_some_and(|way| way.whole && way.length < far * WORTH.0 + WORTH.1);
            leads || far < THROW && (p.at.z - me.at.z).abs() < SLOPE * flat || after == Some(p.id.as_str())
        });
        Ok(())
    }

    /// Whether nothing lies between the character and a Pal close by: the way there is about as long as it is far.
    fn clear_to(&self, me: &Me, at: Place) -> Result<bool, BridgeError> {
        let far = me.at.far(at);
        Ok(far < ARM * 1.3 || walk::ways(&self.bridge, me, &[at])?.first().is_some_and(|way| way.whole && way.length < far * CLEAR.0 + CLEAR.1))
    }

    /// The Pal the character is busy catching, as it is now: as long as all else was weighed a moment ago, that goes on.
    pub(super) fn engaged(&self, me: &Me) -> Option<Other> {
        let Some(Goal::Catch(pal)) = &self.goal else { return None };
        let on = self.job.is_none()
            && self.thrown.is_none()
            && me.health > HURT
            && self.weighed.is_some_and(|at| at.elapsed() < WEIGH)
            && ![&pal.id, &format!("{} close", pal.id)].iter().any(|what| self.aside.contains_key(*what));
        self.near.0.iter().find(|o| on && o.id == pal.id).cloned()
    }

    /// How likely the sphere in hand is to hold a Pal as it is now, by the game's own reckoning, of 1.
    fn chance(&self, pal: &Other) -> Result<Option<f64>, BridgeError> {
        const HANDLE: &str = "CharacterParameterComponent.IndividualHandle";
        let told = self.bridge.ask(&[Ask::get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.NowEquipBallItemID", HANDLE]), Ask::get(&pal.id, &[HANDLE])])?;
        let kind = SPHERES.iter().find(|(item, _)| *item == told[0][0].s()).map_or(SPHERES[0].1, |(_, kind)| kind);
        let level = self.bridge.call(SETTINGS, "GetCaptureLevelBySphereType", json!({ "SphereType": kind }))?["return"].take();
        let args = json!({ "captureItemLevel": level, "TargetHandle": told[1][0], "throwCharacterHandle": told[0][1], "bIsSneakBonus": false });
        Ok(self.bridge.call(SETTINGS, "CalcCaptureRate", args)?["return"].as_f64())
    }

    /// Where a Pal is, and how fast it goes along each way, in centimetres a second; none when it is gone.
    fn goes(&self, id: &str) -> Result<Option<(Place, Place)>, BridgeError> {
        let told = self.bridge.ask(&[Ask::get(id, &["RootComponent.RelativeLocation"]), Ask::call(id, "GetVelocity", Value::Null)])?;
        Ok(Place::read(&told[0][0]).map(|at| (at, Place::read(&told[1]["return"]).unwrap_or_default())))
    }

    /// Whether a sphere has shut about a Pal and is not done with it.
    fn held(&self, pal: &Other) -> Result<bool, BridgeError> {
        let parameter = reference(&self.bridge.get(&pal.id, &["CharacterParameterComponent"])?[0]).unwrap_or_default();
        Ok(self.bridge.ask(&[Ask::call(&parameter, "GetIsCapturedProcessing", Value::Null)])?[0]["return"].flag())
    }

    /// Looks after the sphere that shut about a Pal while the character goes on with something else: it holds, or the
    /// Pal breaks out.
    pub(super) fn watch(&mut self) -> Result<(), BridgeError> {
        let Some(Thrown { pal, caught, at }) = &self.thrown else { return Ok(()) };
        let (pal, late) = (pal.clone(), at.elapsed() > HOLDS);
        if self.caught()? > *caught {
            log_info!(LOG, "caught a {} of level {}", pal.kind, pal.level);
            self.tries.remove(&hunt(&pal.kind));
            (self.thrown, self.camp.1) = (None, None);
        } else if late || !self.held(&pal)? && self.place_of(&pal.id)?.is_some() {
            log_info!(LOG, "the {} broke out", pal.kind);
            self.thrown = None;
            self.missed(&pal);
        }
        Ok(())
    }

    /// Counts a sphere that did not hold a Pal: after a few it is left alone. (Blows are counted by themselves.)
    fn missed(&mut self, pal: &Other) {
        let most = match (self.hunted(&pal.kind), self.prized(pal)) {
            (true, _) => ASKED.1,
            (_, true) => NEW.1,
            _ => MISSES,
        };
        let count = self.tries.entry(format!("{} spheres", pal.id)).or_insert(0);
        *count += 1;
        if *count >= most {
            self.put_aside(&pal.id, "no sphere holds it");
        }
    }

    /// Goes up to a Pal, and from near by fights it.
    fn strike(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        if me.swimming && me.at.far(pal.at) < BOUT.0 {
            // (No blow is struck while swimming.)
            self.put_aside(&pal.id, "it is over water");
            // (Others of its kind are there as well.)
            if !self.hunted(&pal.kind) {
                self.tried(&hunt(&pal.kind), 2, "they live over water here");
            }
            return Ok(Step::Acted);
        }
        let blocked = self.chase.as_ref().is_some_and(|chase| chase.blocked.is_some_and(|at| at.elapsed() < ROUND));
        if me.at.far(pal.at) > BOUT.0 || (me.at.z - pal.at.z).abs() > BOUT.0 / 3.0 || me.climbing || blocked || !self.clear_to(me, pal.at)? {
            if self.walker.to(&self.bridge, me, pal.at, ARM * 0.7)? == Progress::Stuck {
                self.put_aside(&pal.id, "it cannot be got to");
            }
            return Ok(Step::Acted);
        }
        self.arm()?;
        self.struck.0 = Some((pal.id.clone(), pal.health));
        self.walker.anew();
        self.bout(me, pal)
    }

    /// What strikes the hardest of what is not broken, and its damage.
    fn best(&self) -> Result<Option<(String, i64)>, BridgeError> {
        let all = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.spawnedWeaponsArray"])?;
        let strikes = |v: &&Value| !SHOOTS.iter().any(|part| v["class"].s().contains(part));
        let all: Vec<String> = all[0].list().iter().filter(strikes).filter_map(reference).collect();
        let told = self.bridge.ask(&all.iter().flat_map(|id| ["GetDurability", "GetWeaponBaseDamage"].map(|what| Ask::call(id, what, Value::Null))).collect::<Vec<_>>())?;
        let whole = all.iter().zip(told.chunks(2)).filter(|(_, v)| v[0]["return"].as_f64().is_none_or(|left| left > 0.0));
        Ok(whole.map(|(id, v)| (id.clone(), v[1]["return"].int())).max_by_key(|(_, damage)| *damage))
    }

    /// Strikes at the boss of a tower, which is near by on level ground: no way is looked for.
    pub(super) fn strike_at_boss(&mut self, me: &Me, boss: &Other) -> Result<Step, BridgeError> {
        self.arm()?;
        self.struck = (None, 0.0);
        self.bout(me, boss)
    }

    /// Takes that in hand.
    fn arm(&mut self) -> Result<(), BridgeError> {
        if let Some((id, damage)) = self.best()? {
            self.arms = (TELLS.0 * damage as f64, Some(Instant::now()));
            self.hold(&[id])?;
        }
        Ok(())
    }

    /// Looks every now and then what it has to strike with: what it takes on depends on that.
    pub(super) fn look_at_arms(&mut self) -> Result<(), BridgeError> {
        if self.arms.1.is_none_or(|at| at.elapsed() > ARMS) {
            let before = self.arms.0;
            self.arms = (self.best()?.map_or(0.0, |(_, damage)| TELLS.0 * damage as f64), Some(Instant::now()));
            if self.arms.0 != before {
                log_debug!(LOG, "a second of its blows takes {:.0} points", self.arms.0);
            }
        }
        Ok(())
    }

    /// Fights for a moment, looking many times a second: keeps at the Pal wherever it runs, strikes as long as it is
    /// within reach, and rolls out of the way when it attacks. Over as soon as one that is to be caught is weak enough for a
    /// sphere, or the character is hurt.
    fn bout(&mut self, me: &Me, pal: &Other) -> Result<Step, BridgeError> {
        let (since, hunted) = (Instant::now(), self.foe.as_deref() != Some(pal.id.as_str()));
        let (life, mut left) = (format!("{}.SaveParameter.Hp.Value", senses::PARAMETER), pal.health);
        let prized = self.prized(pal);
        let mut attack = String::new();
        let (mut ahead, mut veers, mut full, mut anew) = ((f64::MAX, Instant::now()), 0.0, None, false);
        while since.elapsed() < BOUT.1 {
            let told = self.bridge.ask(&[
                Ask::get(&me.body, &["RootComponent.RelativeLocation", "Controller.ControlRotation.Yaw", &life]),
                Ask::get(&pal.id, &["RootComponent.RelativeLocation", &life, "ActionComponent.CurrentAction"]),
                Ask::call(&pal.id, "GetVelocity", Value::Null),
            ])?;
            let (Some(at), Some(its)) = (Place::read(&told[0][0]), Place::read(&told[1][0])) else { break };
            let (own, health) = (told[0][2].float() / senses::HEALTH_UNIT, told[1][1].float() / senses::HEALTH_UNIT);
            let full = *full.get_or_insert(own);
            if health <= 0.0 || own <= 0.0 || own < full * (1.0 - ROUNDS.0) {
                break;
            }
            if health < left - 0.5 {
                // (The blows go on until it is weak: to stop after each to think it over gives it time to strike back.)
                let now = Other { health, ..pal.clone() };
                let chance = if hunted { self.chance(&now)?.unwrap_or(1.0) } else { 0.0 };
                let held = if hunted { format!(": a sphere holds it at {:.0}%", chance * 100.0) } else { String::new() };
                log_debug!(LOG, "the {} has {health:.0} left after a blow of {:.0}{held}", pal.kind, left - health);
                self.tries.remove(&pal.id);
                // (The blows are not all alike: it is the hardest that must not kill it.)
                (self.struck, left) = ((None, self.struck.1.max(left - health)), health);
                if let Some(chase) = &mut self.chase {
                    (chase.health, chase.told, chase.reached) = (health, Instant::now(), None);
                }
                anew = false;
                if hunted && (chance >= LIKELY.0 || health <= self.blow(me) && (prized || chance >= LIKELY.1)) {
                    break;
                }
            }
            let goes = Place::read(&told[2]["return"]).unwrap_or_default();
            let to = Place { x: its.x + goes.x * AHEAD, y: its.y + goes.y * AHEAD, z: its.z };
            let (yaw, view, far) = (at.yaw(to), told[0][1].float(), at.flat(its));
            let mut inputs = vec![Input::Look([yaw, at.pitch(its, EYES).clamp(-15.0, 20.0)])];
            let action = told[1][2]["class"].s();
            let begins = action != attack && attacks(action);
            attack = action.to_string();
            if begins && far < ROLL.0 && self.rolled.is_none_or(|at| at.elapsed() > ROLL.1) {
                // (Aside, by turns to the left and to the right, and back at it at once.)
                log_debug!(LOG, "the {} begins with {action}: rolling aside", pal.kind);
                self.rolled = Some(Instant::now());
                let side = if since.elapsed().as_millis() % 2 == 0 { 90.0 } else { -90.0 };
                inputs.push(Input::Release("LeftMouseButton"));
                inputs.extend(steer(yaw + side, 180));
                inputs.push(Input::Tap("LeftControl"));
                self.bridge.input(&inputs)?;
                pause(200);
                continue;
            }
            if far < ahead.0 - 40.0 || far < ARM * 1.3 {
                ahead = (far, Instant::now());
            } else if ahead.1.elapsed() > BOUT.1 / 2 && at.far(me.at) < 60.0 {
                // (Something is in the way: by the way about it.)
                if let Some(chase) = &mut self.chase {
                    chase.blocked = Some(Instant::now());
                }
                break;
            }
            if let Some(chase) = self.chase.as_mut().filter(|chase| chase.id == pal.id) {
                let within = far < ARM * 1.3;
                chase.reached = if within { chase.reached.or(Some(Instant::now())) } else { None };
                // (Held on after it was hit or has rolled the button does nothing any more: it is pressed anew first.)
                if !anew && chase.reached.is_some_and(|at| at.elapsed() > ANEW) {
                    anew = true;
                    self.bridge.input(&[Input::Release("LeftMouseButton")])?;
                    pause(60);
                    continue;
                }
                if chase.reached.is_some_and(|at| at.elapsed() > PAST) {
                    log_debug!(LOG, "the blows go past the {}: {far:.0} cm off, {:.0} cm up, {action:?}, looking {:.0} degrees aside", pal.kind, its.z - at.z, turn(view, yaw));
                    chase.reached = None;
                    inputs.push(Input::Release("LeftMouseButton"));
                    inputs.extend(steer(yaw + 180.0, 350));
                    self.bridge.input(&inputs)?;
                    pause(380);
                    continue;
                }
            }
            // (What stands between them is gone around.)
            veers = if far > ARM * 1.6 { feel::veer(&self.bridge, &Me { at, ..me.clone() }, yaw, far - ARM, veers)? } else { 0.0 };
            // (Up to it at a run, and no further than it takes: pushed against it the blows go past.)
            // (The keys are held for as long as the way there takes: told anew many times a second, and not let go of in between when
            // it looks about.)
            let hold = if far > ARM * 0.6 { (((far - ARM * 0.6) / walk::PACE * 1000.0) as u64).clamp(120, ROUNDS.1) } else { 0 };
            inputs.extend(steer(yaw + veers, hold));
            if far > ARM * 1.6 {
                inputs.push(Input::Hold("LeftShift", hold));
            }
            if far < ARM * 1.3 {
                inputs.push(Input::Hold("LeftMouseButton", 220));
            }
            self.bridge.input(&inputs)?;
            pause(20);
        }
        // (As long as some more blows do not kill it they go on while it looks about.)
        let near = self.struck.1 * BLOW * 3.0;
        self.bridge.input(&[if hunted && left < near.max(1.0) || self.struck.1 <= 0.0 { Input::Release("LeftMouseButton") } else { Input::Hold("LeftMouseButton", ROUNDS.1) }])?;
        // (Who is near is looked at anew: what the blow did is told there.)
        self.near.1 = None;
        Ok(Step::Acted)
    }

    /// How many Pals were caught in this world.
    fn caught(&self) -> Result<i64, BridgeError> {
        let record = self.bridge.call("first:PalPlayerState", "GetRecordData", Value::Null)?;
        let record = reference(&record["return"]).unwrap_or_default();
        Ok(self.bridge.call(&record, "GetTotalPalCaptureCount", Value::Null)?["return"].int())
    }

    /// Chooses a kind of sphere there is one of, with the key that changes it: the better ones for the Pals that are `hard` to
    /// hold, and the plain ones for the rest, as far as there are any.
    fn take_sphere(&mut self, me: &Me, hard: bool) -> Result<(), BridgeError> {
        let bag = senses::Bag::look(&self.bridge, me)?;
        let (plain, better): (Vec<&str>, Vec<&str>) = SPHERES.iter().map(|(item, _)| *item).filter(|item| bag.count(item) > 0).partition(|item| *item == SPHERES[0].0);
        let fits = |item: &str| match hard {
            true => better.is_empty() || better.contains(&item),
            false => plain.is_empty() || plain.contains(&item),
        };
        for _ in 0..6 {
            let chosen = self.bridge.get("first:PalPlayerCharacter", &["LoadoutSelectorComponent.NowEquipBallItemID"])?;
            if bag.count(chosen[0].s()) > 0 && fits(chosen[0].s()) {
                break;
            }
            self.bridge.input(&[Input::Tap("Two")])?;
            pause(300);
        }
        Ok(())
    }

    /// How many spheres are left.
    fn spheres(&self, me: &Me) -> Result<i64, BridgeError> {
        Ok(senses::Bag::look(&self.bridge, me)?.spheres())
    }

    /// Where the camera is.
    fn eye(&self) -> Result<Option<Place>, BridgeError> {
        let Some(camera) = reference(&self.bridge.get("first:PalPlayerController", &["PlayerCameraManager"])?[0]) else { return Ok(None) };
        Ok(Place::read(&self.bridge.call(&camera, "GetCameraLocation", Value::Null)?["return"]))
    }

    /// Where something is now; none when it is gone.
    fn place_of(&self, id: &str) -> Result<Option<Place>, BridgeError> {
        Ok(Place::read(&self.bridge.get(id, &["RootComponent.RelativeLocation"])?[0]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_pal_s_blows_are_not_taken_for_its_own() {
        assert!(hardest(284.0, 55.0, true) > 257.0, "the Pal's next one would kill it");
        assert!(hardest(284.0, 55.0, false) < 130.0, "with the Pal called back it can be weakened further");
        assert!(hardest(0.0, 55.0, false) > 55.0);
    }

    #[test]
    fn nobody_fights_one_that_blows_itself_up() {
        let me = Me { health: 1.0, level: 10, ..Me::default() };
        let bird = Other { kind: "ColorfulBird".into(), level: 2, health: 10.0, fights: true, at: Place { x: 1500.0, y: 0.0, z: 0.0 }, ..Other::default() };
        let cat = Other { kind: "PinkCat".into(), ..bird.clone() };
        assert!(stands(std::slice::from_ref(&cat), &me, ATTACK) && !stands(&[cat, bird.clone()], &me, ATTACK));
        assert!(!takes_on(std::slice::from_ref(&bird), &me, &bird));
        assert!(foe(&[Other { at: Place::default(), ..bird.clone() }], &Me { load: 2.0, ..me.clone() }, 20).is_none());
        assert!(!Other { owned: true, ..bird }.bomb(), "one of its own is none");
    }

    #[test]
    fn an_attack_is_told_from_what_else_a_pal_does() {
        for attack in ["BP_ActionAirCanon_C", "BP_ActionElecWave_C"] {
            assert!(attacks(attack), "{attack}");
        }
        for calm in ["", "BP_ActionTurnToDirection_NotEnd_C", "BP_ActionReaction_ElectricShock_C", "BP_ActionEncount_C", "BP_ActionDamage_C", "BP_ActionEscapeStart_C"] {
            assert!(!attacks(calm), "{calm}");
        }
    }

    #[test]
    fn the_crosshair_is_on_the_pal() {
        let eye = Place { x: 0.0, y: 0.0, z: 100.0 };
        let [yaw, pitch] = aim(eye, Place { x: 0.0, y: 400.0, z: 0.0 });
        assert!((yaw - 90.0).abs() < 1e-6 && (pitch + 14.0362).abs() < 1e-3);
        assert_eq!(aim(eye, Place { x: 0.0, y: 20.0, z: 0.0 })[1], STEEP, "it never looks straight down");
    }

    #[test]
    fn a_pal_that_gets_away_is_let_go() {
        let pal = |health| Other { id: "a".into(), health, ..Other::default() };
        let mut chase = Chase::new(&pal(500.0), 2000.0);
        let long_ago = Instant::now().checked_sub(VAIN).unwrap();
        chase.told = long_ago;
        assert!(chase.goes_on(&pal(500.0), 1500.0), "it comes nearer");
        chase.told = long_ago;
        assert!(chase.goes_on(&pal(300.0), 1500.0), "a blow told");
        chase.told = long_ago;
        assert!(!chase.goes_on(&pal(300.0), 1480.0));
    }

    #[test]
    fn whoever_attacks_is_fought_unless_running_is_better() {
        let me = |health, load| Me { health, load, level: 3, ..Me::default() };
        let pal = |fights, level, x| Other { fights, level, at: Place { x, y: 0.0, z: 0.0 }, health: 200.0, ..Other::default() };
        let near = [pal(false, 1, 100.0), pal(true, 9, 200.0), pal(true, 3, 300.0), pal(true, 2, 9000.0)];
        assert_eq!(foe(&near, &me(0.9, 0.5), 5), Some(&near[2]), "not the one that grazes, nor the one too strong");
        assert_eq!(foe(&near, &me(0.1, 0.5), 5), None, "it runs while it can");
        assert_eq!(foe(&near, &me(0.1, 1.1), 5), Some(&near[2]), "too heavy to get away");
        assert_eq!(foe(&near[..1], &me(0.9, 0.5), 5), None);
    }

    #[test]
    fn only_wild_pals_not_too_strong_are_caught() {
        let me = Me { level: 2, ..Me::default() };
        let pal = |level, person, owned, x| Other { level, person, owned, at: Place { x, y: 0.0, z: 0.0 }, ..Other::default() };
        let near = [pal(2, false, false, 100.0), pal(9, false, false, 100.0), pal(1, true, false, 100.0), pal(1, false, true, 100.0), pal(1, false, false, 9000.0)];
        assert_eq!(catchable(&near, &me), near[..1]);
    }

    #[test]
    fn a_fight_is_taken_on_when_it_can_be_won() {
        let me = |health: f64| Me { health, level: 9, ..Me::default() };
        let fox = |health: f64, x: f64, fights: bool| Other { kind: "Kitsunebi".into(), level: 7, health, fights, at: Place { x, y: 0.0, z: 0.0 }, ..Other::default() };
        let gunman = |x: f64| Other { kind: "Hunter_Handgun".into(), level: 10, health: 840.0, fights: true, person: true, at: Place { x, y: 0.0, z: 0.0 }, ..Other::default() };
        assert!(stands(&[fox(224.0, 200.0, true)], &me(0.25), ATTACK), "one that is all but beaten is beaten");
        assert!(!stands(&[fox(828.0, 200.0, true)], &me(0.25), ATTACK), "one that is not is run from");
        let deer = [Other { level: 11, ..fox(1126.0, 200.0, true) }];
        let with = |tells: f64| Me { level: 12, tells, ..me(0.9) };
        assert!(stands(&deer, &with(55.0), ATTACK) && !stands(&deer, &with(27.0), ATTACK), "with a good bat, but not with a poor one");
        assert!(stands(&[fox(828.0, 2000.0, true)], &me(0.25), ATTACK) && !stands(&[fox(828.0, 2000.0, true)], &me(0.25), 2700.0), "it runs until nobody is near");
        assert!(stands(&[gunman(900.0)], &me(1.0), ATTACK) && !stands(&[gunman(900.0), gunman(1500.0)], &me(1.0), ATTACK), "one gunman, but not two");
        let all = [fox(828.0, 2000.0, false), fox(828.0, 2300.0, false), fox(828.0, 2500.0, false)];
        assert!(takes_on(&all[..2], &me(1.0), &all[0]) && !takes_on(&all, &me(1.0), &all[0]), "two of them, but not three");
    }
}
