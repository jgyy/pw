//! Tests of what is done next, about the base and the missions.

use super::super::raise::mines_on;
use super::*;

#[test]
fn what_pals_wear_is_hunted_for_where_they_live() {
    let (me, camp) = (well(), Camp::default());
    let mut know = lore();
    let cost = |needs: &[(&str, i64)]| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), tab: String::new(), floor: false, batch: 1 };
    know.costs.extend([("SkillUnlock_Kitsunebi", cost(&[("FireOrgan", 5)])), (GEAR.1, cost(&[("Wood", 30)]))]);
    let haunts = [Haunt { at: Place { x: 9000.0, y: 0.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "Kitsunebi".into(), level: 2.0, share: 1.0 }] }];
    let missions = [Mission { id: "Main_X", what: String::new(), task: Task::Have(vec![("SkillUnlock_Kitsunebi", 1)]) }];
    let with = |items: &[(&str, i64)], wild: &[Other], buildings: &[Building]| {
        let pack = bag(items);
        let home = Some(Place::default());
        let sight = Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings,
            camp: &camp,
            home,
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild,
            afar: &[],
            haunts: &haunts,
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        };
        next(&sight)
    };
    let fox = Other { kind: "Kitsunebi".into(), ..Other::default() };
    assert_eq!(with(&[("PalSphere", 2), ("Wood", 30)], &[], &[]), Goal::Seek("Kitsunebi".into(), haunts[0].at));
    assert_eq!(with(&[("PalSphere", 2)], std::slice::from_ref(&fox), &[]), Goal::Catch(fox), "one that is near is gone after");
    assert_eq!(with(&[("FireOrgan", 5), ("Wood", 30)], &[], &[]), Goal::Build(GEAR.1));
    assert_eq!(with(&[("FireOrgan", 5)], &[], &[building(GEAR.1)]), Goal::Make("SkillUnlock_Kitsunebi", 1, building(GEAR.1)));
    let begun = Building { done: false, ..building(GEAR.1) };
    assert_eq!(with(&[("FireOrgan", 5)], &[], std::slice::from_ref(&begun)), Goal::Work(begun), "not materials for another");
    let busy = Building { making: Making::Something, ..building(GEAR.1) };
    assert_eq!(with(&[("PalSphere", 2)], &[], std::slice::from_ref(&busy)), Goal::Work(busy), "nor for what it is making already");
}

#[test]
fn it_goes_through_with_the_way_it_set_out_on() {
    let (me, know, pack, camp) = (well(), lore(), bag(&[("PalSphere", 2)]), Camp::default());
    let haunt = |x: f64| Haunt { at: Place { x, y: 0.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "Kitsunebi".into(), level: 2.0, share: 1.0 }] };
    let haunts = [haunt(12_000.0), haunt(13_000.0)];
    let missions = [Mission { id: "Main_X", what: String::new(), task: Task::Catch(Some("Kitsunebi")) }];
    let to = |x: f64| Goal::Seek("Kitsunebi".into(), Place { x, y: 0.0, z: 0.0 });
    let back = |grave: Option<Place>, now: Option<&Goal>, afar: &[Other], aside: &dyn Fn(&str) -> bool| {
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[],
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar,
            haunts: &haunts,
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &missions,
            raiders: &[],
            grave,
            lacks: &[],
            now,
            aside,
        })
    };
    let with = |now: Option<&Goal>, afar: &[Other], aside: &dyn Fn(&str) -> bool| back(None, now, afar, aside);
    assert_eq!(with(None, &[], &|_| false), to(12_000.0), "the nearest at first");
    assert_eq!(with(Some(&to(13_000.0)), &[], &|_| false), to(13_000.0), "then it keeps to the one it is on its way to");
    let empty = wilds::name(haunts[1].at);
    assert_eq!(with(Some(&to(13_000.0)), &[], &|name| name == empty), to(12_000.0), "until nobody is there");
    let fox = Other { kind: "Kitsunebi".into(), at: Place { x: -7000.0, y: 0.0, z: 0.0 }, ..Other::default() };
    assert_eq!(with(Some(&to(13_000.0)), std::slice::from_ref(&fox), &|_| false), to(-7000.0), "or one is to be seen");
    let pair = [Other { at: Place { x: -6000.0, y: 0.0, z: 0.0 }, ..fox.clone() }, fox.clone()];
    assert_eq!(with(Some(&to(-7100.0)), &pair, &|_| false), to(-7000.0), "of two it keeps to the one it goes to already");
    let (far, grave) = (Place { x: 150_000.0, y: 0.0, z: 0.0 }, Place { x: 25_000.0, y: 0.0, z: 0.0 });
    assert_eq!(back(Some(far), None, &[], &|_| false), to(12_000.0), "what was dropped far off waits");
    assert_eq!(back(Some(grave), None, &[], &|_| false), Goal::Fetch(grave), "near by it comes before looking for one");
    assert_eq!(back(Some(grave), None, &[fox], &|_| false), to(-7000.0), "but not before one that is to be seen on the way");
}

#[test]
fn each_who_works_at_the_camp_gets_a_bed() {
    let (me, mut know) = (well(), lore());
    know.known.insert("Infra_PalBed_Grade_01".into());
    know.costs.insert(BED, Cost { needs: vec![("Wood".into(), 10)], tab: String::new(), floor: false, batch: 1 });
    let with = |workers: i64, beds: usize, home: Place| {
        let (pack, camp) = (bag(&[("Wood", 10)]), Camp { workers, ..Camp::default() });
        let buildings = vec![Building { at: home, ..building(BED) }; beds];
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &buildings,
            camp: &camp,
            home: Some(home),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &[Mission { id: "Main_X", what: String::new(), task: Task::Go(Place { x: 50_000.0, ..Place::default() }) }],
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    assert_eq!(with(2, 1, Place::default()), Goal::Build(BED));
    assert_ne!(with(2, 2, Place::default()), Goal::Build(BED));
    assert_ne!(with(1, 0, Place { x: 90_000.0, ..Place::default() }), Goal::Build(BED), "one bed is not worth a walk of a kilometre");
}

#[test]
fn it_goes_aside_on_the_way_but_not_back() {
    let (me, know, pack, camp) = (well(), lore(), bag(&[("PalSphere", 9)]), Camp::default());
    let chief = Place { x: 30_000.0, y: 0.0, z: 0.0 };
    let missions = [Mission { id: "Main_X", what: String::new(), task: Task::Go(chief) }];
    let manta = |x: f64, y: f64| Other { id: format!("{x} {y}"), kind: "FlyingManta".into(), at: Place { x, y, z: 0.0 }, ..Other::default() };
    let with = |afar: &[Other]| {
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[],
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar,
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| true,
            missions: &missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    let ahead = manta(6000.0, 1500.0);
    assert_eq!(with(std::slice::from_ref(&ahead)), Goal::Seek(ahead.kind.clone(), ahead.at), "one beside the way is worth it");
    assert!(!matches!(with(&[manta(-6000.0, 0.0)]), Goal::Seek(..)), "one behind it is not");
}

#[test]
fn it_goes_into_a_tower_only_when_it_is_a_match_for_the_boss() {
    let (know, pack) = (lore(), bag(&[("PalSphere", 1)]));
    let (door, farmer) = (Place { x: 20_000.0, y: 0.0, z: 0.0 }, Place { x: -20_000.0, y: 0.0, z: 0.0 });
    let missions = [Mission { id: "Main_Tower", what: String::new(), task: Task::Tower(door, 10) }, Mission { id: "Sub_Farmer01", what: String::new(), task: Task::Meet(farmer) }];
    let with = |level: i64, room: i64| {
        let (me, camp) = (Me { level, ..well() }, Camp { room, ..Camp::default() });
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[],
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    assert_eq!(with(11, 0), Goal::Go("Sub_Farmer01", farmer), "meanwhile it asks for something else to do");
    assert_eq!(with(15, 0), Goal::Go("Main_Tower", door));
    assert_eq!(with(15, 2), Goal::Go("Sub_Farmer01", farmer), "not without a full party");
}

#[test]
fn what_the_base_s_next_level_asks_for_is_put_up_while_it_is_near() {
    let (pack, mut know) = (bag(&[("Wood", 30)]), lore());
    know.known.insert("Beds".into());
    know.costs.insert("PlayerBed_02", Cost { needs: vec![("Wood".into(), 15)], tab: "Furniture".into(), floor: false, batch: 1 });
    let mut floors = Lore { ..know.clone() };
    floors.known.insert(FLOOR.1.into());
    floors.costs.insert(FLOOR.0, Cost { needs: vec![("Wood".into(), 2)], tab: "Foundation".into(), floor: false, batch: 1 });
    floors.costs.entry("PlayerBed_02").and_modify(|cost| cost.floor = true);
    let camp = Camp { aim: Some(level::Aim { level: 2, builds: vec![("CampFire", 1, ""), ("PlayerBed_02", 1, "Beds")], workers: 0 }), ..Camp::default() };
    let knowing = |lore: &Lore, buildings: &[Building], me: &Me, aside: &dyn Fn(&str) -> bool| {
        next(&Sight {
            fights: None,
            me,
            bag: &pack,
            lore,
            buildings,
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &[],
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside,
        })
    };
    let with = |buildings: &[Building], me: &Me, aside: &dyn Fn(&str) -> bool| knowing(&know, buildings, me, aside);
    let (palbox, fire, bed) = (building("PalBoxV2"), building("CampFire"), building("PlayerBed_02"));
    assert_eq!(knowing(&floors, &[palbox.clone(), fire.clone()], &well(), &|_| false), Goal::Build(FLOOR.0), "the bed stands on nothing but a foundation");
    let floor = Building { at: Place { x: 900.0, y: 0.0, z: 0.0 }, ..building(FLOOR.0) };
    assert_eq!(knowing(&floors, &[palbox.clone(), fire.clone(), floor], &well(), &|_| false), Goal::Build("PlayerBed_02"));
    assert_eq!(with(&[palbox.clone(), fire.clone()], &well(), &|_| false), Goal::Build("PlayerBed_02"));
    let begun = Building { done: false, ..bed.clone() };
    assert_eq!(with(&[palbox.clone(), fire.clone(), begun.clone()], &well(), &|_| false), Goal::Work(begun));
    assert_eq!(with(&[palbox.clone(), fire.clone(), bed], &well(), &|_| false), Goal::Upgrade(palbox.clone()));
    let far = Me { at: Place { x: 120_000.0, y: 0.0, z: 0.0 }, ..well() };
    assert_ne!(with(&[palbox.clone(), fire.clone()], &far, &|_| false), Goal::Build("PlayerBed_02"), "it does not run all the way back for it");
    assert_ne!(with(&[palbox, fire], &well(), &|what| what == "PlayerBed_02"), Goal::Build("PlayerBed_02"));
}

#[test]
fn what_the_base_can_have_now_is_built_before_anything_is_hunted_for_it() {
    let mut know = lore();
    let costs = |needs: &[(&str, i64)]| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), tab: "Furniture".into(), floor: false, batch: 1 };
    know.costs.extend([("BlastFurnace", costs(&[("Wood", 20), ("FireOrgan", 3)])), ("Spa", costs(&[("Wood", 20), ("PalFluid", 3)]))]);
    let camp = Camp { aim: Some(level::Aim { level: 6, builds: vec![("BlastFurnace", 1, ""), ("Spa", 1, "")], workers: 0 }), ..Camp::default() };
    let me = well();
    let haunts = [Haunt { at: Place { x: 20_000.0, y: 0.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "Kitsunebi".into(), level: 2.0, share: 1.0 }] }];
    let with = |has: &[(&str, i64)], buildings: &[Building]| {
        raising(
            &Sight {
                fights: None,
                me: &me,
                bag: &bag(has),
                lore: &know,
                buildings,
                camp: &camp,
                home: Some(Place::default()),
                roads: &Roads::default(),
                pals: &[],
                new: None,
                wild: &[],
                afar: &[],
                haunts: &haunts,
                chiefs: &[],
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
            },
            1000.0,
        )
    };
    let has = [("Wood", 27), ("PalFluid", 3), ("PalSphere", 9)];
    assert_eq!(with(&has, &[]), Some(Goal::Build("Spa")), "the furnace has no first claim on the wood");
    assert!(matches!(with(&has, &[building("Spa")]), Some(Goal::Seek(kind, _)) if kind == "Kitsunebi"));
    assert!(matches!(with(&has[1..], &[]), Some(Goal::Gather(_))), "what lies about here comes before the hunt");
}

#[test]
fn it_does_not_turn_round_on_its_way_to_an_area() {
    let me = Me { at: Place { x: 30_000.0, y: 0.0, z: 0.0 }, ..well() };
    let (area, there) = (("Grass_5".to_string(), Place { x: 50_000.0, y: 0.0, z: 0.0 }), |x: f64| Place { x, y: 0.0, z: 0.0 });
    let goes = |now: Option<Goal>, mission: f64| {
        let missions = [Mission { id: "Sub_Nomad03", what: String::new(), task: Task::Meet(there(mission)) }];
        let (bag, lore, camp) = (bag(&[]), lore(), Camp::default());
        let sight = Sight {
            fights: None,
            me: &me,
            bag: &bag,
            lore: &lore,
            buildings: &[],
            camp: &camp,
            home: None,
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: Some(&area),
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: now.as_ref(),
            aside: &|_| false,
        };
        matches!(next(&sight), Goal::Visit(..))
    };
    let on_its_way = || Some(Goal::Visit(area.0.clone(), area.1));
    assert!(goes(on_its_way(), -20_000.0), "what it has set out for it sees first");
    assert!(!goes(None, -20_000.0), "it does not set out for it before the mission");
    assert!(!goes(on_its_way(), 20_000.0), "a mission that is nearer comes first");
}

#[test]
fn the_base_comes_before_a_mission_unless_that_is_the_nearer() {
    let mut know = lore();
    know.costs.insert("BlastFurnace", Cost { needs: vec![("FireOrgan".into(), 3)], tab: "Furniture".into(), floor: false, batch: 1 });
    let camp = Camp { aim: Some(level::Aim { level: 6, builds: vec![("BlastFurnace", 1, "")], workers: 0 }), ..Camp::default() };
    let missions = [Mission { id: "Sub_Nomad03", what: String::new(), task: Task::Meet(Place { x: 80_000.0, y: 0.0, z: 0.0 }) }];
    let nomad = Goal::Go("Sub_Nomad03", Place { x: 80_000.0, y: 0.0, z: 0.0 });
    let with = |x: f64, now: Option<&Goal>, missions: &[Mission]| {
        let me = Me { at: Place { x, y: 0.0, z: 0.0 }, ..well() };
        let haunts = [Haunt { at: Place { x: x + 20_000.0, y: 9000.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "Kitsunebi".into(), level: 2.0, share: 1.0 }] }];
        next(&Sight {
            fights: None,
            me: &me,
            bag: &bag(&[("PalSphere", 9), ("Berries", 20)]),
            lore: &know,
            buildings: &[],
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &haunts,
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now,
            aside: &|_| false,
        })
    };
    let goes = |x: f64, now: Option<&Goal>| with(x, now, &missions);
    assert!(matches!(goes(20_000.0, None), Goal::Seek(kind, _) if kind == "Kitsunebi"));
    assert!(matches!(goes(60_000.0, None), Goal::Go("Sub_Nomad03", _)), "that is the nearer");
    assert!(matches!(goes(30_000.0, None), Goal::Go("Sub_Nomad03", _)), "nor is home and out again the shorter way");
    assert!(matches!(goes(20_000.0, Some(&nomad)), Goal::Go("Sub_Nomad03", _)), "what it has set out for it goes through with");
    assert!(matches!(goes(1000.0, Some(&nomad)), Goal::Seek(..)), "but for what there is to do where it stands");
    let hunt = Goal::Seek("Kitsunebi".into(), Place::default());
    assert!(matches!(goes(60_000.0, Some(&hunt)), Goal::Seek(kind, _) if kind == "Kitsunebi"), "nor is a hunt for the base broken off half-way");
    let asked = [Mission { id: "Sub_Owl", what: String::new(), task: Task::Give(vec!["CatBat"], Place::default()) }, missions[0].clone()];
    let over = Goal::Seek("CatBat".into(), Place::default());
    assert!(matches!(with(60_000.0, Some(&over), &asked), Goal::Go("Sub_Nomad03", _)), "after one for somebody it goes on to the next mission");
}

#[test]
fn with_broken_tools_and_no_wood_it_goes_to_the_camp() {
    let mut know = lore();
    know.known.insert(MENDS.into());
    know.costs.insert(MENDS, Cost { needs: vec![("Wood".into(), 10)], ..Cost::default() });
    let goes = |x: f64, wood: i64| {
        let (me, mut pack) = (Me { at: Place { x, y: 0.0, z: 0.0 }, ..well() }, bag(&[("Wood", wood), ("Berries", 20), ("Axe_Tier_00", 1)]));
        pack.slots[2].worn = 1.0;
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[],
            camp: &Camp::default(),
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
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
        })
    };
    assert_eq!(goes(30_000.0, 12), Goal::Build(MENDS), "on the spot, when it has what that takes");
    assert_eq!(goes(30_000.0, 6), Goal::Home(Place::default()));
    assert_ne!(goes(200_000.0, 6), Goal::Home(Place::default()), "that is too far");
}

#[test]
fn a_furnace_smelts_without_the_character() {
    let furnace = |done: bool, making: Making| Building { done, making, ..building(FURNACE) };
    let (me, far) = (well(), Me { at: Place { x: 9000.0, y: 0.0, z: 0.0 }, ..well() });
    assert!(by_itself(&me, &furnace(true, Making::Something)));
    assert!(!by_itself(&far, &furnace(true, Making::Made)), "what it made is fetched");
    assert!(!by_itself(&me, &furnace(false, Making::Nothing)), "it has to be built first");
    assert!(!by_itself(&me, &Building { making: Making::Something, ..building(BENCH) }));
    let partly = Building { pieces: (2, 9), ..furnace(true, Making::Made) };
    assert!(by_itself(&far, &partly) && !by_itself(&me, &partly), "piece by piece only what lies at its feet");
    let beside = Me { at: Place { x: 900.0, ..Place::default() }, ..me.clone() };
    assert!(by_itself(&beside, &partly), "nor from the bench next to it: each piece would call it back from there");
}

#[test]
fn all_that_the_base_takes_is_smelted_in_one_go() {
    let mut know = lore();
    let cost = |needs: &[(&str, i64)], batch: i64| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), batch, ..Cost::default() };
    know.costs.extend([
        ("Factory_Hard_01", cost(&[("CopperIngot", 8), ("MachineParts", 10)], 0)),
        ("MedicineFacility_01", cost(&[("MachineParts", 5)], 0)),
        ("MachineParts", cost(&[("CopperIngot", 1)], 5)),
        ("CopperIngot", cost(&[("CopperOre", 2)], 1)),
    ]);
    let camp = Camp { aim: Some(level::Aim { level: 7, builds: vec![("Factory_Hard_01", 1, ""), ("MedicineFacility_01", 1, "")], workers: 0 }), ..Camp::default() };
    let seen = |has: &[(&str, i64)], making: Making, load: f64, of: &dyn Fn(&Sight) -> Option<Goal>| {
        let (me, furnace) = (Me { load, ..well() }, Building { making, ..building(FURNACE) });
        of(&Sight {
            fights: None,
            me: &me,
            bag: &bag(has),
            lore: &know,
            buildings: &[furnace],
            camp: &camp,
            home: Some(Place::default()),
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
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
        })
    };
    let with = |has: &[(&str, i64)], making: Making| seen(has, making, 0.2, &|sight| raising(sight, 1000.0));
    let out = |ready: i64, has: &[(&str, i64)]| {
        seen(has, Making::Nothing, 0.2, &|sight| {
            Some(if mines_on(sight, &Building { at: Place { x: 9000.0, ..Place::default() }, pieces: (ready, 0), ..building(FURNACE) }) {
                Goal::Gather(vec!["CopperOre"])
            } else {
                Goal::Work(building(FURNACE))
            })
        })
    };
    assert!(matches!(out(5, &[("CopperOre", 11)]), Some(Goal::Gather(_))), "out at the ore it gets the twelve for the other six first");
    assert!(matches!(out(5, &[("CopperOre", 12)]), Some(Goal::Work(_))));
    assert!(matches!(out(11, &[]), Some(Goal::Work(_))), "all of them are ready");
    let laden = |ore: i64| seen(&[("CopperOre", ore)], Making::Nothing, 0.8, &|sight| unload(sight).or_else(|| raising(sight, 1000.0)));
    assert!(matches!(laden(16), Some(Goal::Make("CopperIngot", 8, _))), "what the base needs is not thrown away, but smelted");
    assert!(matches!(laden(8), Some(Goal::Gather(_))), "that little is not worth the walk");
    assert!(matches!(with(&[("CopperOre", 22)], Making::Nothing), Some(Goal::Make("CopperIngot", 11, _))), "eight, and three for fifteen parts");
    assert_eq!(with(&[("CopperOre", 20)], Making::Nothing), Some(Goal::Gather(vec!["CopperOre"])));
    assert_eq!(with(&[], Making::Something), Some(Goal::Gather(vec!["CopperOre"])), "it is at it by itself, and ore is what comes next");
    assert_eq!(with(&[("CopperOre", 60)], Making::Something), None, "there is enough of that");
}

#[test]
fn books_and_remedies_are_used_and_manuals_by_a_pal() {
    let (me, lore) = (well(), lore());
    let with = |item: &str, pupil: Option<&str>, aside: bool| {
        let camp = Camp { pupil: pupil.map(String::from), ..Camp::default() };
        used(&Sight {
            fights: None,
            me: &me,
            bag: &bag(&[("Wood", 3), (item, 1)]),
            lore: &lore,
            buildings: &[],
            camp: &camp,
            home: None,
            roads: &Roads::default(),
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &[],
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| aside,
        })
        .map(|goal| (goal.to_string(), matches!(goal, Goal::Use(_, _, Some(_)))))
    };
    assert_eq!(with("TechnologyBook_G1", None, false), Some(("using a TechnologyBook_G1".into(), false)));
    assert_eq!(with("Elixir_attack_01", None, true), None, "it could not be used");
    assert_eq!(with("ExpBoost_01", Some("7"), false), Some(("using a ExpBoost_01".into(), true)));
    assert_eq!(with("ExpBoost_01", None, false), None, "there is nobody to read it");
    assert_eq!(with("Berries", Some("7"), false), None);
}
