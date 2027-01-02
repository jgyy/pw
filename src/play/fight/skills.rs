//! What its Pals can do in a fight: the moves they go into it with, which of them does the most to whom it fights, the skill that
//! the one who is out lends a hand with, and whether that one is there at all.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::{json, Value};

use super::mend;
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::logging::Logger;
use crate::play::camp::{self, palbox};
use crate::play::senses::{Me, Other};
use crate::play::{pals, pause, soon, Player};
use crate::{log_debug, log_info};

/// The logger of this module.
static LOG: Logger = Logger::new("palbot.skills");

/// Where the game keeps what it knows of the moves, and of the kinds of Pals.
const MOVES: (&str, &str) = ("first:PalWazaDatabase", "first:PalDatabaseCharacterParameter");
/// What tells how hard one element hits another, and which skill the Pal that is out lends its hand with.
const TELLS: &str = "default:PalUtility";
/// What the game calls no element, and no move.
const NONE: &str = "None";
/// How many moves a Pal goes into a fight with.
const MOST: usize = 3;
/// How long a move takes by itself, besides the time until it can be used again, in seconds.
const TAKES: f64 = 1.5;
/// How much harder a move hits that is of the Pal's own element.
const OWN: f64 = 1.2;
/// How much better a move must be than the one it takes the place of.
const BETTER: f64 = 1.05;
/// How far its Pal may be from whom it is to fight, in centimetres: one that got stuck on the way there does nothing.
const LAGS: f64 = 2500.0;
/// By how many levels another has to be the stronger for it to take the place of the one that is out, and how many times as much it has to
/// be worth where that is known.
const STRONGER: (i64, f64) = (4, 1.3);
/// How near whom it fights the key for the Pal's skill is held, and for how long, in milliseconds: elsewhere the same key is for what
/// stands near.
const LENDS: (f64, u64) = (1500.0, 700);

/// What the skills are called that a Pal uses by itself once it is told to, for a while: it shoots at whom the character fights, or makes
/// both of them stronger, or heals. (The others become a shield or a weapon in the character's hands, or carry it: with a shield in
/// hand no blow is struck.)
const BY_ITSELF: [&str; 12] =
    ["OnHeadShoot", "AssaultRifle", "Shotgun", "SpinningShell", "Berserk", "Heal", "Heal_LilyQueen", "Heal_FlowerDoll", "StatusUp", "StatusUp_GiveElement", "StatusUp_AddEffect", "GiveFireAndBurn"];

/// A move, as far as it matters here.
#[derive(Debug, Clone, Default, PartialEq)]
struct Move {
    /// its element
    element: String,
    /// how hard it hits
    power: f64,
    /// how long until it can be used again, in seconds
    rest: f64,
}

/// Whether another Pal is so much better than the one that is out that it is worth the time to change them, by what each is worth and its
/// level.
fn better(out: (f64, i64), other: (f64, i64)) -> bool {
    if out.0 > 0.0 && other.0 > 0.0 {
        return other.0 > out.0 * STRONGER.1;
    }
    other.1 > out.1 + STRONGER.0
}

/// What a move does in a second, by a Pal of these elements to somebody whom its element hits so hard.
fn worth(one: &Move, own: &[String], hits: f64) -> f64 {
    one.power * hits * if own.contains(&one.element) { OWN } else { 1.0 } / (one.rest + TAKES)
}

/// Which moves take the place of which of those a Pal goes into the fight with (none: of an empty one), by what each is `worth`.
fn swaps(now: &[String], all: &[String], worth: impl Fn(&str) -> f64) -> Vec<(Option<String>, String)> {
    let mut others: Vec<&String> = all.iter().filter(|one| !now.contains(one)).collect();
    others.sort_by(|a, b| worth(b).total_cmp(&worth(a)));
    let mut worst: Vec<&String> = now.iter().collect();
    worst.sort_by(|a, b| worth(a).total_cmp(&worth(b)));
    let free = std::iter::repeat_n(None, MOST.saturating_sub(now.len()));
    let places = free.chain(worst.into_iter().map(Some));
    places.zip(others).filter(|(old, new)| worth(new) > old.map_or(0.0, |old| worth(old) * BETTER)).map(|(old, new)| (old.cloned(), new.clone())).collect()
}

/// The names in a list the game answered with.
fn names(v: &Value) -> Vec<String> {
    v["return"].list().iter().map(|one| one.s().to_string()).filter(|one| one != NONE).collect()
}

/// The elements of these kinds.
fn elements(bridge: &Bridge, kinds: &[&str]) -> Result<Vec<Vec<String>>, BridgeError> {
    let told = bridge.ask(&kinds.iter().map(|kind| Ask::call(MOVES.1, "GetElementType", json!({ "RowName": kind }))).collect::<Vec<_>>())?;
    Ok(told.iter().map(|v| ["Element1", "Element2"].iter().map(|k| v[*k].s().to_string()).filter(|e| !e.is_empty() && e != NONE).collect()).collect())
}

/// How hard each of these elements hits somebody of those: 1 when nothing is known of them.
fn hits(bridge: &Bridge, with: &BTreeSet<String>, whom: &[String]) -> Result<BTreeMap<String, f64>, BridgeError> {
    let of = |i: usize| whom.get(i).map_or(NONE, String::as_str);
    let ask = |element: &String| Ask::call(TELLS, "GetElementMultiplay", json!({ "AttackElementType": element, "defenceTypeA": of(0), "defenceTypeB": of(1) }));
    let told = bridge.ask(&with.iter().map(ask).collect::<Vec<_>>())?;
    Ok(with.iter().cloned().zip(told.iter().map(|v| v["return"].as_f64().filter(|by| *by > 0.0 && !whom.is_empty()).unwrap_or(1.0))).collect())
}

impl Player {
    /// Gets the Pals that go with it ready for somebody of the kind `foe` (empty: for anybody): each takes the moves that do the most,
    /// as they are chosen in a Pal's window. What each is then worth in that fight, by the place it is in.
    pub(in crate::play) fn drill(&mut self, foe: &str) -> Result<HashMap<String, f64>, BridgeError> {
        let bridge = self.bridge.clone();
        let Some(holder) = camp::party(&bridge)? else { return Ok(HashMap::new()) };
        let own = palbox::going(&bridge, &holder)?;
        let kinds: Vec<&str> = std::iter::once(foe).chain(own.iter().map(|pal| pal.kind.as_str())).collect();
        let mut of = elements(&bridge, &kinds)?;
        let whom = of.remove(0);
        let asks = own.iter().flat_map(|pal| ["GetEquipWaza", "GetEquipableWaza", "GetShotAttack"].map(|what| Ask::call(&pal.numbers, what, Value::Null)));
        let told = bridge.ask(&asks.collect::<Vec<_>>())?;
        let ids = bridge.ask(&own.iter().map(|pal| Ask::get(&pal.numbers, &["IndividualId"])).collect::<Vec<_>>())?;
        // (What each move is, asked once for all of them.)
        let known: BTreeSet<String> = told.chunks(3).flat_map(|v| [names(&v[0]), names(&v[1])].concat()).collect();
        let about = bridge.ask(&known.iter().map(|one| Ask::call(MOVES.0, "FindWazaForBP", json!({ "Type": one }))).collect::<Vec<_>>())?;
        let read = |v: &Value| Move { element: v["Element"].s().into(), power: v["Power"].float(), rest: v["CoolTime"].float() };
        let moves: BTreeMap<String, Move> = known.into_iter().zip(about.iter().map(|v| read(&v["OutData"]))).collect();
        let hit = hits(&bridge, &moves.values().map(|one| one.element.clone()).collect(), &whom)?;
        let mut all = HashMap::new();
        for (((pal, of), v), id) in own.iter().zip(&of).zip(told.chunks(3)).zip(&ids) {
            let worth = |name: &str| moves.get(name).map_or(0.0, |one| worth(one, of, hit.get(&one.element).copied().unwrap_or(1.0)));
            let mut now = names(&v[0]);
            for (old, new) in swaps(&now, &names(&v[1]), worth) {
                log_info!(LOG, "the {} of level {} takes {new} instead of {}", pal.kind, pal.level, old.as_deref().unwrap_or("nothing"));
                let (function, args) = match &old {
                    Some(old) => ("ReplaceEquipWaza_ToServer", json!({ "InstanceId": id[0], "OldWaza": old, "NewWaza": new })),
                    None => ("AddEquipWaza_ToServer", json!({ "InstanceId": id[0], "NewWaza": new })),
                };
                bridge.call("first:PalPlayerController", function, args)?;
                now.retain(|one| Some(one) != old.as_ref());
                now.push(new);
            }
            // (How long it lasts counts as much: whom the foe's element hits hard is gone in half the time.)
            let bears = hits(&bridge, &whom.iter().cloned().collect(), of)?.into_values().fold(1.0, f64::max);
            all.insert(pal.slot.clone(), now.iter().map(|one| worth(one)).sum::<f64>() * v[2]["return"].float().max(1.0) / bears);
        }
        Ok(all)
    }

    /// Sends out the one of its Pals that does the most to this foe, of those that can still fight: goes through them to it with the key,
    /// for that sends out nobody while the place that is chosen is empty, or who is in it has fainted. Whether one is out.
    pub(in crate::play) fn call_forth(&mut self, holder: &str, me: &Me, foe: &Other) -> Result<bool, BridgeError> {
        let places: Vec<Ask> = (0..palbox::PARTY).map(|i| Ask::call(holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i }))).collect();
        let slots: Vec<String> = self.bridge.ask(&places)?.iter().map(|v| reference(&v["return"]).unwrap_or_default()).collect();
        let own = palbox::those(&self.bridge, slots.iter().filter(|slot| !slot.is_empty()).cloned().collect())?;
        let worth = |pal: &palbox::Own| self.duel.worth.get(&pal.slot).copied().unwrap_or(0.0);
        // (One that is all but beaten stays out of it as long as there is another: see [`Player::relieve`].)
        let shares = palbox::shares(&self.bridge, &own)?;
        let fresh = |pal: &palbox::Own| own.iter().position(|one| one == pal).and_then(|i| shares.get(i)).is_some_and(|share| *share > mend::TIRED.0);
        let Some(pal) = own.iter().filter(|pal| !pal.out).max_by(|a, b| fresh(a).cmp(&fresh(b)).then(worth(a).total_cmp(&worth(b))).then(a.level.cmp(&b.level))) else { return Ok(false) };
        let Some(place) = slots.iter().position(|slot| *slot == pal.slot).map(|i| i as i64) else { return Ok(false) };
        let chosen = || Ok::<_, BridgeError>(self.bridge.call(holder, "GetSelectedOtomoID", Value::Null)?["return"].int());
        for _ in 0..palbox::PARTY {
            let now = chosen()?;
            if now == place {
                break;
            }
            self.bridge.input(&[Input::Tap("Three")])?;
            soon(300, || Ok(chosen()? != now))?;
        }
        log_info!(LOG, "sending out the {} of level {} at the {}", pal.kind, pal.level, foe.kind);
        self.bridge.input(&[Input::Look([me.at.yaw(foe.at), 0.0]), Input::Hold("E", pals::SEND.0)])?;
        // (The key has to be up again before anything else is done with it.)
        pause(pals::SEND.0);
        let there = soon(300, || Ok(reference(&self.bridge.call(holder, "TryGetSpawnedOtomo", Value::Null)?["return"]).is_some()))?;
        if !there {
            log_debug!(LOG, "the {} did not come out", pal.kind);
        }
        Ok(there)
    }

    /// The Pals that go along, and which of them is out.
    pub(in crate::play) fn squad(&self, holder: &str) -> Result<(Vec<palbox::Own>, Option<usize>), BridgeError> {
        let places = (0..palbox::PARTY).map(|i| Ask::call(holder, "GetOtomoIndividualCharacterSlot", json!({ "SlotIndex": i })));
        let told = self.bridge.ask(&places.chain([Ask::call(holder, "GetSpawnedOtomoID", Value::Null)]).collect::<Vec<_>>())?;
        let out = told.last().and_then(|v| usize::try_from(v["return"].int_or(-1)).ok()).and_then(|i| reference(&told.get(i)?["return"]));
        let own = palbox::those(&self.bridge, told.iter().filter_map(|v| reference(&v["return"])).collect())?;
        let now = own.iter().position(|pal| Some(&pal.slot) == out.as_ref());
        Ok((own, now))
    }

    /// Whether the Pal that is out is a good deal weaker than another that goes along; then it is called back.
    pub(in crate::play) fn outclassed(&mut self, holder: &str) -> Result<bool, BridgeError> {
        let (own, now) = self.squad(holder)?;
        let out = now.map(|i| &own[i]);
        // (By the same measure as the next is chosen, or the one called back would be sent out again.)
        let worth = |pal: &palbox::Own| (self.duel.worth.get(&pal.slot).copied().unwrap_or(0.0), pal.level);
        let best = own.iter().filter(|pal| !pal.out).max_by(|a, b| worth(a).0.total_cmp(&worth(b).0).then(a.level.cmp(&b.level)));
        let Some((out, best)) = out.zip(best).filter(|(out, best)| better(worth(out), worth(best))) else { return Ok(false) };
        log_info!(LOG, "calling back the {} of level {}: the {} is of level {}", out.kind, out.level, best.kind, best.level);
        self.bridge.input(&[Input::Hold("E", pals::SEND.0)])?;
        pause(pals::SEND.0 + 50);
        Ok(true)
    }

    /// Calls its Pal back when it is out but too far from `foe` to do anything; whether it did. (It is sent out again at once.)
    pub(in crate::play) fn call_up(&mut self, pal: &str, me: &Me, foe: &Other) -> Result<bool, BridgeError> {
        let at = Place::read(&self.bridge.get(pal, &["RootComponent.RelativeLocation"])?[0]);
        if at.is_none_or(|at| at.far(foe.at) < LAGS || me.at.far(foe.at) > LAGS) {
            return Ok(false);
        }
        log_info!(LOG, "its Pal is {:.0} m from the {}: calling it back to send it out here", at.map_or(0.0, |at| at.far(foe.at)) / 100.0, foe.kind);
        self.bridge.input(&[Input::Hold("E", pals::SEND.0)])?;
        pause(pals::SEND.0 + 50);
        Ok(true)
    }

    /// Has the Pal that is out use the skill it lends a hand with, when that is one it uses by itself (see [`BY_ITSELF`]), is ready, and
    /// what it takes is there.
    pub(in crate::play) fn lend_a_hand(&mut self, me: &Me, foe: &Other) -> Result<(), BridgeError> {
        if me.at.far(foe.at) > LENDS.0 {
            return Ok(());
        }
        let Some(skill) = reference(&self.bridge.call(TELLS, "GetSpawnedOtomoPalPartnerSkill", Value::Null)?["return"]) else { return Ok(()) };
        let what = ["ActiveSkill.WazaID", "ActiveSkill.SkillName", "ActiveSkill.IsRidingActiveSkillNotWeapon"];
        let yes = |function: &str| Ask::call(&skill, function, Value::Null);
        let asks =
            [Ask::get(&skill, &what), yes("IsExistActiveSkill"), yes("CanExecCoopSkill"), yes("IsRunning"), yes("IsCoolDown"), Ask::call(&skill, "IsRestrictedByItems", json!({ "Trainer": me.body }))];
        let told = self.bridge.ask(&asks)?;
        let answers = |i: usize| told[i]["return"].flag();
        let attack = (!matches!(told[0][0].s(), "" | NONE) || BY_ITSELF.contains(&told[0][1].s())) && !told[0][2].flag();
        if attack && answers(1) && answers(2) && !answers(3) && !answers(4) && !answers(5) {
            log_info!(LOG, "its Pal lends a hand: {}", told[0][1].s());
            self.bridge.input(&[Input::Look([me.at.yaw(foe.at), 0.0]), Input::Hold("F", LENDS.1)])?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A move of this element, power and rest.
    fn of(element: &str, power: f64, rest: f64) -> Move {
        Move { element: element.into(), power, rest }
    }

    /// These names.
    fn all(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_move_is_worth_what_it_does_in_a_second() {
        let (shot, mud) = (of("Normal", 80.0, 4.0), of("Earth", 40.0, 2.0));
        assert!(worth(&shot, &all(&["Normal"]), 1.0) > worth(&shot, &all(&["Leaf"]), 1.0), "its own element hits harder");
        assert!(worth(&mud, &[], 1.3) > worth(&mud, &[], 1.0));
        assert!(worth(&of("Fire", 100.0, 30.0), &[], 1.0) < worth(&mud, &[], 1.0), "one that is hardly ever ready does little");
    }

    #[test]
    fn the_one_that_is_out_stays_unless_another_is_a_good_deal_better() {
        assert!(better((0.0, 15), (0.0, 39)), "by their levels, as long as nothing else is known");
        assert!(!better((0.0, 21), (0.0, 23)));
        assert!(!better((500.0, 21), (400.0, 39)), "what it does to this foe counts for more");
        assert!(better((100.0, 21), (400.0, 21)) && !better((350.0, 21), (400.0, 21)));
    }

    #[test]
    fn a_better_move_takes_the_place_of_the_worst() {
        let worth = |name: &str| match name {
            "Mud" => 15.0,
            "Bite" => 14.0,
            "Air" => 11.0,
            _ => 5.0,
        };
        assert_eq!(swaps(&all(&["Bite", "Air", "Scratch"]), &all(&["Bite", "Air", "Scratch", "Mud"]), worth), [(Some("Scratch".into()), "Mud".into())]);
        assert_eq!(swaps(&all(&["Bite"]), &all(&["Bite", "Air"]), worth), [(None, "Air".into())], "an empty place is filled");
        assert!(swaps(&all(&["Bite", "Air", "Mud"]), &all(&["Bite", "Air", "Scratch", "Mud"]), worth).is_empty());
        assert!(swaps(&all(&["Bite", "Mud", "Bite"]), &all(&["Bite", "Mud"]), worth).is_empty());
    }
}
