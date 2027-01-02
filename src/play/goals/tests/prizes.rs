//! Tests of when it goes out of its way for an effigy or a note, of which mission comes first, and of what it does in a sealed realm.

use super::*;

/// What it does with these effigies about it and this mission, on its way to what it set out for.
fn with(prizes: &[Prize], missions: &[Mission], now: Option<&Goal>, left: &str) -> Goal {
    inside(None, prizes, missions, now, left, false)
}

/// The same in this sealed realm, or out in the land; `fresh` tells whether it never caught one of any kind.
fn inside(realm: Option<&Realm>, prizes: &[Prize], missions: &[Mission], now: Option<&Goal>, left: &str, fresh: bool) -> Goal {
    let (me, know, pack) = (well(), lore(), bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("PalSphere", 9), ("Berries", 9), ("Wood", 90), ("Stone", 90), ("Pal_crystal_S", 9)]));
    next(&Sight {
        fights: None,
        me: &me,
        bag: &pack,
        lore: &know,
        buildings: &[],
        camp: &Camp::default(),
        home: None,
        roads: &Roads::default(),
        pals: &[],
        new: None,
        wild: &[],
        afar: &[],
        haunts: &[],
        chiefs: &[],
        area: None,
        prizes,
        realm,
        fresh: &|_| fresh,
        missions,
        raiders: &[],
        grave: None,
        lacks: &[],
        now,
        aside: &|what| what == left,
    })
}

#[test]
fn an_effigy_all_but_in_its_way_is_taken_on_the_way_to_a_mission() {
    let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
    let far = [Mission { id: "Main_X", what: String::new(), task: Task::Go(at(90_000.0, 0.0)) }];
    let (beside, behind, high) = (Prize::new("Relic", at(20_000.0, 5000.0)), Prize::new("Relic", at(-9000.0, 0.0)), Prize::new("Relic", Place { z: 9000.0, ..at(5000.0, 0.0) }));
    let takes = |prize: &Prize| Goal::Collect(prize.name.clone(), prize.at);
    let on = Goal::Go("Main_X", at(90_000.0, 0.0));
    for now in [None, Some(&on)] {
        assert_eq!(with(&[behind.clone(), high.clone(), beside.clone()], &far, now, ""), takes(&beside), "but not what lies behind it, or on a cliff");
        assert_eq!(with(&[behind.clone(), high.clone()], &far, now, ""), on);
    }
    assert_eq!(with(std::slice::from_ref(&beside), &far, None, &beside.name), on, "nor one it could not get to");
}

#[test]
fn with_no_mission_to_do_it_goes_a_long_way_for_one() {
    let (near, far) = (Prize::new("Note", Place { x: 80_000.0, y: 0.0, z: 0.0 }), Prize::new("Relic", Place { x: 110_000.0, y: 0.0, z: 0.0 }));
    assert_eq!(with(&[far.clone(), near.clone()], &[], None, ""), Goal::Collect(near.name.clone(), near.at));
    assert_eq!(with(&[far.clone(), near.clone()], &[], None, &near.name), Goal::Collect(far.name.clone(), far.at), "and for the next one where that was left");
}

#[test]
fn the_story_goes_on_before_the_next_boss() {
    let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
    let go = |id: &'static str, x: f64| Mission { id, what: String::new(), task: Task::Go(at(x)) };
    assert_eq!(with(&[], &[go("Sub_X", 50_000.0), go("Main_X", 90_000.0)], None, ""), Goal::Go("Main_X", at(90_000.0)), "though another is somewhat nearer");
    assert_eq!(with(&[], &[go("Sub_X", 20_000.0), go("Main_X", 90_000.0)], None, ""), Goal::Go("Sub_X", at(20_000.0)), "but not past one close by");
}

#[test]
fn in_a_sealed_realm_it_sees_to_the_boss_and_goes_out_again() {
    let at = |x: f64| Place { x, y: 0.0, z: -27_000.0 };
    let boss = Other { kind: "BOSS_CaptainPenguin".into(), id: "1".into(), at: at(3000.0), health: 900.0, ..Other::default() };
    let (with_boss, empty) = (Realm { out: at(-500.0), boss: Some(boss.clone()) }, Realm { out: at(-500.0), boss: None });
    let far = [Mission { id: "Main_X", what: String::new(), task: Task::Go(at(90_000.0)) }];
    assert_eq!(inside(Some(&with_boss), &[], &far, None, "", true), Goal::Catch(boss.clone()), "one of a kind it never caught");
    assert_eq!(inside(Some(&with_boss), &[], &far, None, "", false), Goal::Boss(boss.kind.clone(), boss.at));
    assert_eq!(inside(Some(&with_boss), &[], &far, None, "1", true), Goal::Boss(boss.kind.clone(), boss.at), "nor is one run after that it cannot catch");
    assert_eq!(inside(Some(&empty), &[], &far, None, "", true), Goal::Leave(at(-500.0)), "no mission leads anywhere from in there");
}

#[test]
fn a_boss_waits_until_a_pal_that_is_a_match_for_it_goes_along() {
    let chief = |name: &str, x: f64, level: i64| Chief { name: name.into(), place: name.into(), at: Place { x, y: 0.0, z: 0.0 }, level };
    let all = [chief("BOSS_KingAlpaca", 9000.0, 23), chief("BOSS_Kitsunebi_Ice", 90_000.0, 15)];
    let (me, know, pack) = (Me { level: 23, ..well() }, lore(), bag(&[]));
    let with = |best: i64| {
        let sight = Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[],
            camp: &Camp { best, ..Camp::default() },
            home: None,
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &all,
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &[],
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        };
        super::super::prey(&sight).map(|one| one.name.clone())
    };
    assert_eq!(with(40).as_deref(), Some("BOSS_KingAlpaca"), "the nearest, with its strongest along");
    assert_eq!(with(21).as_deref(), Some("BOSS_Kitsunebi_Ice"), "an easier one while that comes round");
    assert_eq!(with(0), None, "and none with nobody to fight for it");
}
