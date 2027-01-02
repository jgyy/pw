//! Getting out of the way of attacks. A step aside takes a moment in which nothing is struck, and longer to come back from when
//! it leads away: so it rolls only from what is meant for it and would hurt, and past who attacks rather than off to the side.

use std::time::Duration;

use crate::base::FASTER;
use crate::bridge::model::Place;
use crate::play::senses::{Me, Other};
use crate::play::walk::turn;

/// What a Pal does besides attacking, by parts of its action's class. (Each attack has an action named after itself, such as
/// `BP_ActionAirCanon_C`: there are hundreds of them. One that taunts stands still for three seconds: that is the time to strike it.)
const PEACE: [&str; 28] = [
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
    "Provocation",
];
/// How long the keys that lead the way are down before the one for the step, in milliseconds.
pub(in crate::play) const LEADS: u64 = 60;
/// The breath a step aside takes (30 of a hundred, as measured): with less the character stays where it is, out of breath.
const BREATH: f64 = 0.32;
/// How near an attack is rolled away from, and how often at the most.
const ROLL: (f64, Duration) = (900.0, Duration::from_millis(1800 / FASTER));
/// How far from straight at the character one may look, in degrees, whose attack is meant for it: else it is for its Pal.
const MEANT: f64 = 75.0;
/// Up to what share of the character's own level the attacks of a foe are borne: a roll costs more than they do.
const BORNE: f64 = 0.6;
/// How near somebody is who is rolled past closely, and how far aside from straight at it the roll goes then, and from further off,
/// in degrees: so it ends about as near as it began.
const PAST: (f64, f64, f64) = (350.0, 55.0, 35.0);

/// The attacks that hit all around who makes them, up to five metres off (by the game's own list of moves), by parts of their actions'
/// classes: from those it rolls away, as past them is right into them; how far aside from straight
/// away, and from how near.
const AROUND: ([&str; 6], f64, f64) = (["ElecWave", "DarkWave", "DragonWave", "PoisonFog", "LightningStrike", SLAM.0], 30.0, 550.0);
/// Who throws itself at the character, and hits all around where it comes down: from that it runs on after the roll, for so many
/// milliseconds, until it has come down.
const SLAM: (&str, u64) = ("BodyPress", 1000);

/// From how near it gets out of the way of a boss, and how far aside from straight at it the roll goes from further off than others are
/// rolled from: what comes flying from there goes past it then.
const BOSS: (f64, f64) = (2600.0, 80.0);
/// From how near it gets away from who throws itself at it.
const LEAPS: f64 = 1500.0;

/// Whether an action of this class is an attack.
pub(in crate::play) fn attacks(action: &str) -> bool {
    action.starts_with("BP_Action") && !PEACE.iter().any(|part| action.contains(part))
}

/// Whether the attack `action` that `foe` begins at `its`, looking along `faces`, is to be rolled away from by the character at `at`, which last
/// did so that long ago.
pub(in crate::play) fn worth_it(me: &Me, foe: &Other, action: &str, at: Place, its: Place, faces: f64, last: Option<Duration>) -> bool {
    let hurts = foe.level as f64 > me.level as f64 * BORNE;
    let meant = match AROUND.0.iter().any(|part| action.contains(part)) {
        true => at.flat(its) < if runs_on(action).is_some() { LEAPS } else { AROUND.2 },
        false => at.flat(its) < if foe.boss() { BOSS.0 } else { ROLL.0 } && turn(faces, its.yaw(at)).abs() < MEANT,
    };
    hurts && meant && me.stamina > BREATH && last.is_none_or(|ago| ago > ROLL.1)
}

/// Which way to roll from the attack `action` of somebody so far off and straight ahead along `yaw`, on the one side or the other: past
/// it, or away from what hits all around.
pub(in crate::play) fn way(action: &str, yaw: f64, far: f64, right: bool) -> f64 {
    let aside = match far {
        _ if AROUND.0.iter().any(|part| action.contains(part)) => 180.0 - AROUND.1,
        _ if far > ROLL.0 => BOSS.1,
        _ if far < PAST.0 => PAST.1,
        _ => PAST.2,
    };
    yaw + if right { aside } else { -aside }
}

/// How long it runs on the same way after it has rolled from this attack, in milliseconds.
pub(in crate::play) fn runs_on(action: &str) -> Option<u64> {
    action.contains(SLAM.0).then_some(SLAM.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attacks_are_told_from_what_else_a_pal_does() {
        for attack in ["BP_ActionAirCanon_C", "BP_ActionElecWave_C", "BP_Action_ElecPanda_ElecScratch_C", "BP_Action_LockonLaser_C"] {
            assert!(attacks(attack), "{attack}");
        }
        for calm in ["", "BP_ActionTurnToDirection_NotEnd_C", "BP_ActionReaction_ElectricShock_C", "BP_ActionEncount_C", "BP_ActionDamage_C", "BP_ActionEscapeStart_C"] {
            assert!(!attacks(calm), "{calm}");
        }
        assert!(!attacks("BP_ActionProvocation_C"), "one that taunts is struck");
    }

    #[test]
    fn only_what_is_meant_for_it_and_hurts_is_rolled_away_from() {
        let (me, at, its) = (Me { level: 15, stamina: 1.0, ..Me::default() }, Place::default(), Place { x: 200.0, y: 0.0, z: 0.0 });
        const LASER: &str = "BP_Action_LockonLaser_C";
        let foe = |level| Other { level, ..Other::default() };
        assert!(worth_it(&me, &foe(10), "BP_ActionElecWave_C", at, its, 0.0, None), "that hits behind its back too");
        assert!(worth_it(&me, &foe(10), LASER, at, its, 180.0, None), "it looks at it");
        assert!(!worth_it(&me, &foe(10), LASER, at, its, 0.0, None), "it turns its back on it");
        assert!(!worth_it(&me, &foe(3), LASER, at, its, 180.0, None), "that hardly hurts");
        assert!(!worth_it(&me, &foe(10), LASER, at, its, 180.0, Some(Duration::from_millis(500))), "it has just rolled");
        assert!(!worth_it(&Me { stamina: 0.05, ..me.clone() }, &foe(10), LASER, at, its, 180.0, None), "it is out of breath");
        assert!(!worth_it(&me, &foe(10), LASER, at, Place { x: 2000.0, ..its }, 180.0, None), "that is far off");
        let boss = Other { kind: "BOSS_KingAlpaca".into(), ..foe(10) };
        assert!(worth_it(&me, &boss, LASER, at, Place { x: 2000.0, ..its }, 180.0, None), "but a boss hits from there");
        let tower = Other { kind: "GYM_LilyQueen".into(), ..foe(10) };
        assert!(worth_it(&me, &tower, LASER, at, Place { x: 2000.0, ..its }, 180.0, None), "and so does one in a tower");
    }

    #[test]
    fn a_roll_ends_about_as_near_as_it_began() {
        // (A step goes about 2.5 m.)
        for (far, right) in [(190.0, true), (190.0, false), (600.0, true)] {
            let (foe, after) = (Place { x: far, y: 0.0, z: 0.0 }, |action| {
                let way = way(action, 0.0, far, right).to_radians();
                Place { x: 250.0 * way.cos(), y: 250.0 * way.sin(), z: 0.0 }
            });
            assert!(after("BP_Action_LockonLaser_C").flat(foe) < far.max(260.0), "{far}");
            assert!(after("BP_ActionElecWave_C").flat(foe) > 400.0, "out of what hits all around");
            assert!(after("BP_Action_Unique_KingAlpaca_BodyPress_C").flat(foe) > 400.0, "nor under who comes down on it");
        }
        assert!(runs_on("BP_Action_Unique_KingAlpaca_BodyPress_C").is_some() && runs_on("BP_ActionElecWave_C").is_none());
    }
}
