//! Who comes to the base: raiders, who are out to destroy it and are fought off before anything else, and visitors, who are spoken to
//! while they are there. The game keeps a book of each such party; whoever belongs to it is known by the group they are of.

use std::time::{Duration, Instant};

use serde_json::Value;

use super::super::goals::missions::{Mission, Task};
use super::super::senses::{self, Me, Other};
use super::super::talk::seconds;
use super::super::walk::Progress;
use super::super::{Goal, Player, Step};
use crate::base::JsonExt;
use crate::bridge::model::{Place, Thing};
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::log_info;
use crate::logging::Logger;

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.guests");

/// What the game keeps about a party that comes to a base, what it calls one that only visits, and one that is still about.
const PARTY: (&str, &str, &str) = ("PalInvaderIncidentBase", "VisitorNPC", "Executing");
/// How often it is looked whether somebody has come, and how far about the base they are looked for.
const LOOKS: (Duration, f64) = (Duration::from_secs(3), 15_000.0);
/// What a visitor is called among the missions, how far from the base it still turns round for one, and for how many seconds one that
/// was spoken to has nothing new to say.
const VISITOR: (&str, f64, i64) = ("Visitor", 15_000.0, 1800);
/// From how near a raider is fought, and how near it is gone to before that.
const FIGHTS: (f64, f64) = (2500.0, 1000.0);

/// Those of some characters who belong to one of these parties, by the group each is of.
fn belong(all: Vec<Other>, groups: &[Value], parties: &[&Value]) -> Vec<Other> {
    all.into_iter().zip(groups).filter(|(one, group)| !one.owned && parties.contains(group)).map(|(one, _)| one).collect()
}

/// Whether a party is still about. (Of one that is over no group is known any more, which is what is known of all the wild ones.)
fn about(party: &Thing) -> bool {
    party.value(2).s() == PARTY.2 && party.value(1).as_object().is_some_and(|group| group.values().any(|part| part.int() != 0))
}

/// Who has come to the base at `home`: those who attack it, and those who visit.
fn come(bridge: &Bridge, home: Place) -> Result<(Vec<Other>, Vec<Other>), BridgeError> {
    let mut parties = bridge.find(PARTY.0, &["InvaderType", "GroupGuid", "ExecState"], None)?;
    parties.retain(about);
    if parties.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let all = senses::others(bridge, home, LOOKS.1)?;
    let groups: Vec<Value> = bridge.ask(&all.iter().map(|one| Ask::call(&one.parameter, "GetGroupId", Value::Null)).collect::<Vec<_>>())?.into_iter().map(|mut v| v["return"].take()).collect();
    let of = |visits: bool| parties.iter().filter(|party| (party.value(0).s() == PARTY.1) == visits).map(|party| party.value(1)).collect::<Vec<_>>();
    Ok((belong(all.clone(), &groups, &of(false)), belong(all, &groups, &of(true))))
}

impl Player {
    /// Looks every now and then who has come to the base. A visitor is somebody to talk to, like those that the missions lead to.
    pub(in crate::play) fn look_to_guests(&mut self, me: &Me) -> Result<(), BridgeError> {
        let Some(home) = self.memory.camp.filter(|_| self.raiders.1.is_none_or(|at| at.elapsed() > LOOKS.0)) else { return Ok(()) };
        let (raiders, visitors) = come(&self.bridge, home)?;
        if self.raiders.0.is_empty() != raiders.is_empty() {
            let who = raiders.iter().map(|one| format!("{} of level {}", one.kind, one.level)).collect::<Vec<_>>().join(", ");
            log_info!(LOG, "{}", if raiders.is_empty() { "the raid on the base is over".to_string() } else { format!("the base is raided: {who}") });
        }
        self.raiders = (raiders, Some(Instant::now()));
        self.missions.retain(|m| m.id != VISITOR.0);
        let spoken = self.memory.met.get(VISITOR.0).is_some_and(|at| seconds() - at < VISITOR.2);
        if let Some(one) = visitors.first().filter(|_| !spoken && me.at.flat(home) < VISITOR.1) {
            self.missions.push(Mission { id: VISITOR.0, what: one.kind.clone(), task: Task::Meet(one.at) });
        }
        Ok(())
    }

    /// The raider it is fighting, as it is now: as long as all else was weighed a moment ago, that goes on.
    pub(in crate::play) fn wards(&self, me: &Me, lately: Duration) -> Option<Other> {
        let Some(Goal::Defend(foe)) = &self.goal else { return None };
        let on = self.weighed.is_some_and(|at| at.elapsed() < lately) && !self.aside.contains_key(&foe.id);
        self.near.0.iter().find(|o| on && o.id == foe.id && me.at.far(o.at) < FIGHTS.0).cloned()
    }

    /// Goes for one of those who raid the base, and fights it.
    pub(in crate::play) fn ward_off(&mut self, me: &Me, foe: &Other) -> Result<Step, BridgeError> {
        if let Some(foe) = self.near.0.iter().find(|o| o.id == foe.id && me.at.far(o.at) < FIGHTS.0).cloned() {
            return self.defend(me, &foe);
        }
        if self.walker.to(&self.bridge, me, foe.at, FIGHTS.1)? == Progress::Stuck {
            self.put_aside(&foe.id, "no way leads to that raider");
        }
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn who_belongs_to_a_raid_is_told_from_the_wild_ones() {
        let one = |id: &str, owned: bool| Other { id: id.into(), owned, ..Other::default() };
        let (raid, wild) = (json!({"A": 1, "B": 2, "C": 3, "D": 4}), json!({"A": 0, "B": 0, "C": 0, "D": 0}));
        let all = vec![one("raider", false), one("wild", false), one("its own", true)];
        let groups = [raid.clone(), wild, raid.clone()];
        assert_eq!(belong(all.clone(), &groups, &[&raid]).iter().map(|o| o.id.as_str()).collect::<Vec<_>>(), ["raider"]);
        assert!(belong(all, &groups, &[]).is_empty());
    }

    #[test]
    fn a_raid_that_is_over_is_none() {
        let party = |state: &str, a: i64| -> Thing { serde_json::from_value(json!({"ref": "1.1.1", "get": ["InvaderEnemy", {"A": a, "B": 0, "C": 0, "D": 0}, state]})).unwrap() };
        assert!(about(&party("Executing", 7)) && !about(&party("Completed", 0)) && !about(&party("Executing", 0)) && !about(&party("Completed", 7)));
    }
}
