//! Weighing what to do next: all that matters is looked at, and the goal chosen by it. Each answer of the game takes until its
//! next frame, so what does not wait for another answer is asked side by side: the character runs on unseeing meanwhile.

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::Value;

use super::camp::{self, Building};
use super::deeds::{self, Records};
use super::goals::missions::{self, Book, Mission};
use super::goals::{self, Goal, Sight};
use super::senses::{Bag, Me, Other};
use super::wilds::{self, lairs};
use super::{pals, walk, Player, AT_CAMP, CAMP, CLEAR, ENOUGH, FIGHTS, FRESH, GUARDS, HUNTS, HURT, LOG, LOOK, OVERLOOKED, ROAMS, STRIDES};
use crate::base::laps::Laps;
use crate::base::JsonExt;
use crate::bridge::model::Place;
use crate::bridge::{Bridge, BridgeError, Input};
use crate::{log_debug, log_info};

/// For how long after something else came between the Pal it was catching is still the one it is busy with.
const PREY: std::time::Duration = std::time::Duration::from_secs(8);

/// The load with which it can hardly run: then it goes to a chest whatever else it has set out for.
const CRAWLS: f64 = 0.9;

/// What the game tells at once.
struct Told {
    /// what the character carries
    bag: Bag,
    /// what is built at the camp, and where the character is: a bench put up on the way
    buildings: Vec<Building>,
    /// what is looked at now and then only
    more: Option<More>,
}

/// What is looked at now and then only.
struct More {
    /// how the camp stands
    camp: camp::Camp,
    /// its level
    level: Option<i64>,
    /// what was reached
    records: Records,
    /// the missions
    book: Book,
}

/// What a thread came to.
pub(super) fn done<T>(thread: std::thread::ScopedJoinHandle<T>) -> T {
    thread.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
}

/// Asks the game all of this side by side, what is looked at now and then only when it is `due`.
fn told(bridge: &Bridge, me: &Me, home: Option<Place>, due: bool, kept: &BTreeMap<String, i64>) -> Result<Told, BridgeError> {
    std::thread::scope(|threads| {
        let bag = threads.spawn(|| {
            let mut bag = Bag::look(bridge, me)?;
            if home.is_some_and(|home| me.at.flat(home) < AT_CAMP) {
                bag.look_into_chests(bridge, me, &goals::materials())?;
            } else if home.is_some() {
                // (Out in the land it knows what lies at home: none of that is gathered or hunted for again.)
                bag.stored = kept.clone();
            }
            Ok::<_, BridgeError>(bag)
        });
        let there = threads.spawn(|| home.map_or(Ok(Vec::new()), |home| camp::buildings(bridge, home, CAMP)));
        let more = due.then(|| {
            let (camp, level) = (threads.spawn(|| camp::camp(bridge)), threads.spawn(|| home.map_or(Ok(None), |home| camp::level::level(bridge, home))));
            (camp, level, threads.spawn(|| deeds::records(bridge)), threads.spawn(|| missions::missions(bridge)))
        });
        let mut buildings = camp::buildings(bridge, me.at, CAMP)?;
        buildings.extend(done(there)?.into_iter().filter(|b| me.at.far(b.at) > CAMP));
        let more = more.map(|(camp, level, records, book)| Ok::<_, BridgeError>(More { camp: done(camp)?, level: done(level)?, records: done(records)?, book: done(book)? }));
        Ok(Told { bag: done(bag)?, buildings, more: more.transpose()? })
    })
}

impl Player {
    /// Looks up what all it may make or build costs, and learns what is asked for first.
    fn look_up(&mut self, me: &Me) -> Result<(), BridgeError> {
        let wanted = [missions::learns(&self.missions), camp::level::learns(&self.camp.0, &self.lore)].concat();
        let things = goals::things().chain(missions::things(&self.missions)).chain(camp::level::things(&self.camp.0));
        self.lore.look(&self.bridge, me, things, &wanted)
    }

    /// Whether the character drops anything when it dies: in a world that is set to take nothing there is nothing to go back for.
    fn drops(&self) -> Result<bool, BridgeError> {
        Ok(self.bridge.call("first:PalOptionSubsystem", "GetOptionWorldSettings", Value::Null)?["return"]["DeathPenalty"].s() != "None")
    }

    /// Looks at all that matters, and chooses what to do next by it; with what is carried, and what is built, the nearest first.
    pub(super) fn weigh(&mut self, me: &Me) -> Result<(Goal, Bag, Vec<Building>), BridgeError> {
        let mut laps = Laps::start();
        for at in std::mem::take(&mut self.walker.stuck) {
            self.memory.stuck(at);
        }
        self.walker.hard = self.memory.hard();
        let walks = self.goal.as_ref().is_some_and(|goal| self.walks(me, goal));
        let due = self.camp.1.is_none_or(|at| at.elapsed() > if walks { LOOK.1 } else { LOOK.0 });
        let Told { bag, mut buildings, more } = told(&self.bridge, me, self.memory.camp, due, &self.memory.stored)?;
        if !bag.stored.is_empty() && bag.stored != self.memory.stored {
            self.memory.stored.clone_from(&bag.stored);
            self.memory.save();
        }
        self.weighed = Some(Instant::now());
        laps.lap("told");
        self.look_to_roads()?;
        self.look_up(me)?;
        self.lore.taste(&self.bridge, bag.slots.iter().map(|slot| slot.item.as_str()))?;
        laps.lap("lore");
        buildings.sort_by(|a, b| me.at.far(a.at).total_cmp(&me.at.far(b.at)));
        let now = Instant::now();
        self.aside.retain(|_, until| *until > now);
        let mut pals = pals::catchable(&self.near.0, me);
        // (Why it lets go of the one it is busy with is told: that should be for a good reason only.)
        let begun = if let Some(Goal::Catch(pal)) = &self.goal { Some(pal.id.clone()) } else { None };
        // (A bite to eat in between does not make another hunt of it: one left all but caught for that would be let go for good.)
        if let Some(id) = &begun {
            self.prey = Some((id.clone(), now));
        }
        let prey = self.prey.as_ref().filter(|(_, at)| begun.is_some() || now - *at < PREY && me.health > HURT).map(|(id, _)| id.clone());
        let busy = |p: &Other| prey.as_ref() == Some(&p.id);
        let mut lets_go: Option<&str> = None;
        let mut still = |pals: &[Other], why: &'static str| {
            if lets_go.is_none() && begun.as_ref().is_some_and(|id| !pals.iter().any(|p| p.id == *id)) {
                lets_go = Some(why);
            }
        };
        still(&pals, "it is gone, or too far off");
        // (Nothing is begun with a Pal but in good health; what was begun goes on until it hurts too much.)
        // (Nor with one whose friends would be too many for it.)
        // (One that a mission asks for and that fights it anyway is caught rather than beaten.)
        let asked = |p: &Other| me.health > HURT && self.hunted(&p.kind) && pals::at_it(p, me.at);
        pals.retain(|p| me.health > pals::FIT && pals::takes_on(&self.near.0, me, p) || asked(p) || busy(p));
        still(&pals, "it is not well enough for it");
        let strong = self.shunned(me);
        // (The one it is busy with is not let go of because others of its kind got away.)
        pals.retain(|p| !strong.iter().any(|at| me.at.passes(p.at, *at) < CLEAR) && !self.aside.contains_key(&p.id) && (busy(p) || !self.given_up(&p.kind)));
        still(&pals, "somebody too strong is near it, or it was left aside");
        // (Nor is one hunted among villagers and their guards: a blow or a sphere that goes past it and hits one of them is a crime,
        // and the guards shoot for that.)
        let people: Vec<(Place, f64)> = self.near.0.iter().filter(|o| o.person && !o.armed()).map(|o| (o.at, if o.kind.starts_with(GUARDS.0) { GUARDS.1 } else { GUARDS.2 })).collect();
        pals.retain(|p| !people.iter().any(|(at, near)| at.flat(p.at) < *near));
        still(&pals, "it is among people");
        // (Each new kind counts for more than another of one that was caught.)
        pals.sort_by_key(|p| self.deeds.records.caught.get(&p.kind).is_some_and(|n| *n > 0));
        pals.retain(|p| self.thrown.as_ref().is_none_or(|thrown| thrown.pal.id != p.id));
        still(&pals, "a sphere is on its way to it");
        self.within_reach(me, &mut pals)?;
        still(&pals, "no way leads to it");
        laps.lap("pals");
        let wild = pals.clone();
        // (One that is near and cannot be got at from here is gone to all the same: there may be a way up to it, and as soon as it is
        // left it is further off, and would be gone to again.)
        let close = self.near.0.iter().filter(|p| me.at.far(p.at) < FRESH && !people.iter().any(|(at, near)| at.flat(p.at) < *near) && !wild.iter().any(|one| one.id == p.id));
        let all: Vec<Other> = close.chain(&self.afar).cloned().collect();
        let mut afar = pals::worth_a_sphere(&all, me);
        afar.retain(|p| {
            !strong.iter().any(|at| at.flat(p.at) < walk::SHUN)
                && !self.aside.contains_key(&p.id)
                && !self.given_up(&p.kind)
                && !self.aside.contains_key(&wilds::name(p.at))
                && pals::takes_on(&all, me, p)
        });
        pals.retain(|p| self.hunted(&p.kind) || self.deeds.records.caught.get(&p.kind).is_none_or(|n| *n < ENOUGH));
        if self.haunts.1.is_none_or(|at| at.elapsed() > ROAMS) {
            self.look_for_lairs(me)?;
            if self.chiefs.is_empty() {
                self.chiefs = wilds::chiefs::chiefs(&self.bridge)?;
            }
            laps.lap("lairs");
            let mut haunts = wilds::haunts(&self.bridge, me)?;
            laps.lap("haunts");
            haunts.retain(|haunt| !strong.iter().any(|at| at.flat(haunt.at) < walk::SHUN) && lairs::safe(&self.perils, haunt.at));
            self.haunts = (haunts, Some(Instant::now()));
            self.prizes = wilds::prizes::prizes(&self.bridge, me)?;
            // (Only ground that is loaded can be felt: further off it is looked for again as it comes nearer.)
            self.area = wilds::area(&self.bridge, me, |name| self.deeds.records.areas.contains(name) || self.aside.contains_key(name))?;
        }
        if let Some(More { camp, level, records, book }) = more {
            laps.lap("areas");
            let (aim, lab) = (self.aim(level)?, self.look_at_lab(&buildings)?);
            let (trip, nest) = (camp::trips::look(&self.bridge, &buildings)?, camp::eggs::look(&self.bridge, &buildings)?);
            self.camp = (camp::Camp { aim, lab, trip, nest, ..camp }, Some(Instant::now()));
            if self.names.is_empty() {
                self.names = missions::names(&self.bridge)?;
            }
            self.deeds.look(&self.bridge, records.of_pals(&self.names))?;
            laps.lap("deeds");
            self.look_to_missions(me, book)?;
            if self.memory.grave.is_some() && !self.drops()? {
                self.memory.grave = None;
                self.memory.save();
            }
            laps.lap("missions");
            self.look_at_new()?;
            laps.lap("new");
            // (What the base and the missions have just been found to ask for has its price looked up at once: not knowing it, it would
            // set out for something else first.)
            if missions::things(&self.missions).into_iter().chain(camp::level::things(&self.camp.0)).any(|(what, _)| !self.lore.looked.contains(what)) {
                self.look_up(me)?;
            }
        }
        self.look_to_guests(me)?;
        for place in wilds::overlooks(&self.haunts.0, me.at) {
            self.aside.insert(place, now + OVERLOOKED);
        }
        // (One of a kind it never caught is worth a stop on the way to anything; the one it is after stays so.)
        pals.sort_by_key(|p| !busy(p));
        let new = pals.iter().find(|p| (busy(p) || me.at.far(p.at) < FRESH) && self.deeds.records.caught.get(&p.kind).is_none_or(|n| *n == 0)).cloned();
        let realm = self.realm(me)?;
        // (Nothing is done where somebody too strong is out: at another time of day, or once it is a match for them.)
        let safe = |at: Place| lairs::safe(&self.perils, at);
        afar.retain(|p| safe(p.at));
        let missions: Vec<Mission> = self.missions.iter().filter(|m| m.task.place().is_none_or(safe)).cloned().collect();
        // (What was dropped is left for a good while then, or it would turn back for it as soon as they are out of sight.)
        if self.memory.grave.is_some_and(|grave| strong.iter().any(|at| at.flat(grave) < walk::SHUN)) && !self.aside.contains_key("Fetch") {
            self.put_aside("Fetch", "somebody too strong is there");
        }
        let safe = |at: Place| lairs::safe(&self.perils, at);
        let fights = pals.iter().find(|p| busy(p) && p.fights && me.at.far(p.at) < if p.chief() { FIGHTS.1 } else { FIGHTS.0 });
        let chiefs: Vec<wilds::chiefs::Chief> = self.chiefs.iter().filter(|one| one.level <= me.level && !self.deeds.records.beaten.contains(&one.place) && safe(one.at)).cloned().collect();
        let prizes: Vec<wilds::prizes::Prize> = self.prizes.iter().filter(|one| safe(one.at) && !strong.iter().any(|near| near.flat(one.at) < walk::SHUN)).cloned().collect();
        let goal = goals::next(&Sight {
            realm: realm.as_ref(),
            fights,
            new: new.as_ref(),
            me,
            bag: &bag,
            lore: &self.lore,
            buildings: &buildings,
            camp: &self.camp.0,
            home: self.memory.camp,
            roads: &self.roads.0,
            pals: &pals,
            wild: &wild,
            afar: &afar,
            haunts: &self.haunts.0,
            chiefs: &chiefs,
            area: self.area.as_ref().filter(|(name, at)| !self.deeds.records.areas.contains(name) && safe(*at) && !strong.iter().any(|near| near.flat(*at) < walk::SHUN)),
            prizes: &prizes,
            fresh: &|kind| !self.given_up(kind) && self.deeds.records.caught.get(kind).is_none_or(|n| *n == 0),
            missions: &missions,
            raiders: &self.raiders.0,
            grave: self.memory.grave.filter(|grave| safe(*grave) && !strong.iter().any(|at| at.flat(*grave) < walk::SHUN)),
            lacks: &self.lacks,
            now: self.journey.as_ref(),
            aside: &|what| self.aside.contains_key(what),
        });
        // (What is known here and what is known there must not have it run to and fro between two places.)
        let mut course = std::mem::take(&mut self.course);
        let good = |goal: &Goal| {
            let there = match goal {
                Goal::Go(id, _) => missions.iter().any(|m| m.id == *id),
                Goal::Boss(name, _) => chiefs.iter().any(|one| one.name == *name),
                Goal::Visit(name, _) => !self.deeds.records.areas.contains(name),
                Goal::Collect(name, _) => prizes.iter().any(|one| one.name == *name),
                Goal::Seek(kind, place) => !self.given_up(kind) && safe(*place),
                Goal::Catch(pal) => wild.iter().any(|one| one.id == pal.id),
                _ => true,
            };
            // (What is done at a building is over once that is left aside: with every chest full it would hold on to the walk to one of them,
            // and stand there for ever.)
            let stands = goal.at().is_none_or(|at| !self.aside.contains_key(&at.id));
            there && stands && goals::course::key(goal).is_none_or(|key| !self.aside.contains_key(&key))
        };
        let presses = match &goal {
            Goal::Store(..) => me.load > CRAWLS,
            Goal::Station(..) => self.camp.0.going.is_empty(),
            _ => false,
        };
        let chosen = goal.to_string();
        let goal = course.keep(goal, me.at, self.memory.camp, good, presses);
        if goal.to_string() != chosen && self.goal.as_ref().map(Goal::to_string) != Some(goal.to_string()) {
            log_debug!(LOG, "{goal} still, and not {chosen}: it has turned round for that before");
        }
        self.course = course;
        // (The Pal it keeps to has walked on meanwhile.)
        let goal = match goal {
            Goal::Catch(pal) => Goal::Catch(wild.iter().find(|one| one.id == pal.id).cloned().unwrap_or(pal)),
            goal => goal,
        };
        let goal = self.spare(me, goal, &bag);
        // (While a sphere shakes about one that is wanted it stays there: should it break out it is thrown the next one at once.)
        let goal = match &self.thrown {
            Some(thrown) if (self.prized(&thrown.pal) || realm.is_some()) && !matches!(goal, Goal::Catch(_) | Goal::Eat(_) | Goal::Feed(..)) => Goal::Catch(thrown.pal.clone()),
            _ => goal,
        };
        if due {
            let base = self.memory.camp;
            let lacks = |(what, ..): &&(&'static str, i64, &'static str)| !buildings.iter().any(|b| b.what == *what && base.is_none_or(|base| base.flat(b.at) < goals::raise::BASE));
            let missing = self.camp.0.aim.iter().flat_map(|aim| &aim.builds).filter(lacks);
            let why = |(what, _, technology): &(&'static str, i64, &'static str)| {
                let needs = self.lore.costs.get(what).map(|cost| cost.needs.iter().map(|(item, n)| format!("{item} {} of {n}", bag.stock(item))).collect::<Vec<_>>());
                format!("{what}: {needs:?}, known {}, aside {}", technology.is_empty() || self.lore.known.contains(*technology), self.aside.contains_key(*what))
            };
            log_debug!(LOG, "the base lacks {:?}", missing.map(why).collect::<Vec<_>>());
        }
        // (A Pal that walks, or a bench at another stage, is the same goal.)
        if self.goal.as_ref().map(Goal::to_string) != Some(goal.to_string()) {
            log_info!(LOG, "{goal}; carrying {:?}", bag.all());
            if let (Some(Goal::Catch(pal)), false) = (&self.goal, matches!(&goal, Goal::Catch(_))) {
                let now = self.near.0.iter().chain(&self.afar).find(|p| p.id == pal.id);
                let off = now.map(|p| format!("{:.0} m off, {:.0} m up, {:.0} left", me.at.flat(p.at) / 100.0, (p.at.z - me.at.z) / 100.0, p.health));
                log_debug!(LOG, "lets go of the {}: {}; {}", pal.kind, lets_go.unwrap_or("something else matters more"), off.unwrap_or("not to be seen".to_string()));
            }
            // (A hunt counts once it is over, and came to nothing: one that flies out of reach again and again is not run after for
            // ever. Those a mission asks for are.)
            let over = match &self.goal {
                Some(Goal::Catch(pal)) if !matches!(&goal, Goal::Catch(next) if next.id == pal.id) && self.thrown.is_none() => Some(pal.kind.clone()),
                _ => None,
            };
            if let Some(kind) = over.filter(|kind| !self.hunted(kind)) {
                self.tried(&pals::hunt(&kind), HUNTS, "it does not get hold of one");
            }
            if let Some(Goal::Work(_)) = &self.goal {
                // (It held the key as long as it worked there.)
                self.bridge.input(&[Input::Release("F")])?;
            }
        }
        // (What is new flashes until it is looked at: as soon as there is nothing more to learn.)
        if self.unseen && !matches!(goal, Goal::Learn(_)) {
            self.look_at_new()?;
        }
        // (Kept in any case: what goes by the same name may be elsewhere by now, and the steps between follow what is kept.)
        self.goal = Some(goal.clone());
        laps.lap("goal");
        if laps.took() > STRIDES.0 / 5 {
            log_debug!(LOG, "weighing everything took {laps}");
        }
        self.weighed = Some(Instant::now());
        Ok((goal, bag, buildings))
    }
}
