//! Tests of what is done next.

use super::super::camp::level::{self, FLOOR};
use super::super::lore::Cost;
use super::super::senses::Slot;
use super::pack::CHEST;
use super::*;

mod bake;
mod base;
mod gear;
mod prizes;

/// A character that is well.
fn well() -> Me {
    Me { health: 1.0, food: 0.9, level: 1, ..Me::default() }
}

/// A pack with these items.
fn bag(items: &[(&str, i64)]) -> Bag {
    Bag { slots: items.iter().map(|(item, count)| Slot { id: format!("slot of {item}"), item: item.to_string(), count: *count, ..Slot::default() }).collect(), ..Bag::default() }
}

/// What is known at the start of a world, and what the first things cost.
fn lore() -> Lore {
    let cost = |needs: &[(&str, i64)]| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), tab: "Product".into(), floor: false, batch: 1 };
    Lore {
        known: ["Workbench", "Product_Axe_Grade_01", "Battle_MeleeWeapon_Bat"].map(String::from).into(),
        next: None,
        looked: Default::default(),
        fills: [("Berries", 15), ("Egg", 16), ("Meat_SheepBall", 37), ("Wood", 0)].map(|(item, fills)| (item.to_string(), fills)).into(),
        weighs: Default::default(),
        costs: [
            ("Workbench", cost(&[("Wood", 2)])),
            ("Axe_Tier_00", cost(&[("Wood", 5), ("Stone", 5)])),
            ("PalSphere", cost(&[("Pal_crystal_S", 1)])),
            ("PalBoxV2", cost(&[("Pal_crystal_S", 1), ("Wood", 8), ("Stone", 3)])),
            ("ClothArmor", cost(&[("Cloth", 2), ("Fiber", 7)])),
            ("cloth", cost(&[("Wool", 2)])),
        ]
        .into(),
    }
}

/// A finished building.
fn building(what: &str) -> Building {
    Building { id: format!("a {what}"), what: what.into(), done: true, ..Building::default() }
}

/// What is decided on this.
fn decided(me: &Me, bag: &Bag, lore: &Lore, buildings: &[Building], aside: &[&str]) -> Goal {
    next(&Sight {
        fights: None,
        me,
        bag,
        lore,
        buildings,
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
        prizes: &[],
        realm: None,
        fresh: &|_| false,
        missions: &[],
        raiders: &[],
        grave: None,
        lacks: &[],
        now: None,
        aside: &|what| aside.contains(&what),
    })
}

/// What is gathered, without what is always worth a stop.
fn gathered(goal: Goal) -> Vec<&'static str> {
    match goal {
        Goal::Gather(what) => what.into_iter().filter(|w| !EXTRA.contains(w)).collect(),
        other => panic!("not gathering but {other}"),
    }
}

#[test]
fn it_eats_what_fills_without_going_to_waste() {
    let (pack, know) = (bag(&[("Wood", 9), ("Egg", 2), ("Berries", 3), ("Meat_SheepBall", 1)]), lore());
    let eats = |empty: f64| meal(&pack, &know, empty).map(|slot| slot.item.as_str());
    assert_eq!((eats(80.0), eats(30.0), eats(5.0)), (Some("Meat_SheepBall"), Some("Egg"), Some("Berries")));
    assert_eq!(meal(&bag(&[("Wood", 9)]), &know, 80.0), None);
    assert!(besides(&bag(&[("Egg", 2)]), &know).contains(&"Berries") && !besides(&bag(&[("Egg", 20)]), &know).contains(&"Berries"));
}

#[test]
fn a_bench_comes_first_and_its_materials_before_it() {
    assert_eq!(gathered(decided(&well(), &bag(&[]), &lore(), &[], &[])), ["Wood", "Stone", "Pal_crystal_S", "Berries"], "what all of the plan takes is got in one round");
    assert_eq!(decided(&well(), &bag(&[("Wood", 2)]), &lore(), &[], &[]), Goal::Build("Workbench"));
    let bench = [building("Workbench")];
    assert_eq!(gathered(decided(&well(), &bag(&[("Wood", 9)]), &lore(), &bench, &[])), ["Stone", "Pal_crystal_S", "Berries"]);
    assert_eq!(decided(&well(), &bag(&[("Wood", 5), ("Stone", 5)]), &lore(), &bench, &[]), Goal::Make("Axe_Tier_00", 1, bench[0].clone()));
}

#[test]
fn only_what_is_known_is_built() {
    let (bench, rich) = ([building("Workbench")], bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Wood", 90), ("Stone", 90), ("Pal_crystal_S", 9)]));
    assert_eq!(decided(&well(), &rich, &lore(), &bench, &[]), Goal::Make("PalSphere", 5, bench[0].clone()));
    let mut learnt = lore();
    learnt.known.insert("PalBox".into());
    assert_eq!(decided(&well(), &rich, &learnt, &bench, &[]), Goal::Build("PalBoxV2"));
    assert_eq!(decided(&well(), &rich, &learnt, &bench, &["PalBoxV2"]), Goal::Make("PalSphere", 5, bench[0].clone()), "what did not go well waits");
}

#[test]
fn pals_are_sent_to_work_and_the_camp_raised() {
    let (me, pack, know, palbox) = (well(), bag(&[]), lore(), [building("PalBoxV2")]);
    let with = |camp: Camp| {
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &palbox,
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
            aside: &|_| false,
        })
    };
    assert_eq!(with(Camp { fainted: 1, ..Camp::default() }), Goal::Station(palbox[0].clone(), None), "one that fainted comes round in the Palbox");
    assert_eq!(with(Camp { spare: 1, posts: 1, ready: true, ..Camp::default() }), Goal::Station(palbox[0].clone(), None));
    assert_eq!(with(Camp { spare: 1, ready: true, ..Camp::default() }), Goal::Upgrade(palbox[0].clone()));
    assert_eq!(gathered(with(Camp { spare: 1, ..Camp::default() }))[0], "Wood");
}

#[test]
fn the_walk_to_the_camp_is_made_when_there_is_enough_to_do_there() {
    let mut know = lore();
    know.known.insert("PalBox".into());
    let (me, camp, pack) = (well(), Camp::default(), bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("PalSphere", 9), ("Berries", 9), ("Wood", 90), ("Stone", 90), ("Pal_crystal_S", 9)]));
    let site = |x: f64| Building { done: false, at: Place { x, y: 0.0, z: 0.0 }, ..building("CampFire") };
    let bench = |x: f64| Building { at: Place { x, y: 0.0, z: 0.0 }, ..building("Workbench") };
    let with = |x: f64, buildings: &[Building]| {
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings,
            camp: &camp,
            home: Some(Place { x, y: 0.0, z: 0.0 }),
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
    assert_eq!(with(5000.0, &[bench(5000.0), site(5000.0)]), Goal::Work(site(5000.0)), "near by it is done at once");
    assert_eq!(with(20000.0, &[bench(20000.0), site(20000.0)]), Goal::Build("PalBoxV2"), "two errands are worth 200 m");
    assert!(matches!(with(90000.0, &[bench(90000.0), site(90000.0)]), Goal::Gather(_)), "but not 900 m");
}

#[test]
fn the_load_goes_into_the_chest_or_is_thrown_away() {
    let (mut know, camp) = (lore(), Camp::default());
    know.costs.insert("Crusher", Cost { needs: vec![("Wood".into(), 50), ("Stone".into(), 20)], ..Cost::default() });
    let crusher = Camp { aim: Some(level::Aim { level: 5, builds: vec![("Crusher", 1, "")], workers: 0 }), ..Camp::default() };
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let pack = Bag { slots: vec![slot("Wood", 56), slot("Stone", 20), slot("Fiber", 98), slot("PalEgg_Water_03", 1)], ..Bag::default() };
    let all = |load: f64, buildings: &[Building], camp: &Camp, pack: &Bag| {
        let me = Me { load, ..well() };
        next(&Sight {
            fights: None,
            me: &me,
            bag: pack,
            lore: &know,
            buildings,
            camp,
            home: camp.aim.as_ref().map(|_| Place::default()),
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
    let of = |load: f64, buildings: &[Building], camp: &Camp| all(load, buildings, camp, &pack);
    let with = |load: f64, buildings: &[Building]| of(load, buildings, &camp);
    let shed = |load: f64, pack: &Bag| Some(all(load, &[], &camp, pack)).filter(|goal| matches!(goal, Goal::Shed(_)));
    let (wood, fiber, egg) = (("slot of Wood".to_string(), 26), ("slot of Fiber".to_string(), 58), ("slot of PalEgg_Water_03".to_string(), 1));
    assert_eq!(with(1.03, &[]), Goal::Shed(vec![wood.clone(), fiber.clone()]), "but not the egg");
    assert_eq!(with(0.6, &[building(CHEST)]), Goal::Store(building(CHEST), vec![wood, fiber, egg]));
    assert!(matches!(with(0.6, &[]), Goal::Build(_) | Goal::Gather(_)), "it is light enough to go on");
    let keeps = Goal::Shed(vec![("slot of Wood".into(), 6), ("slot of Fiber".into(), 58)]);
    assert_eq!(of(0.8, &[], &crusher), keeps, "what the base puts up next is not thrown away");
    let few = Bag { slots: vec![slot("Wood", 34)], ..Bag::default() };
    assert_eq!((shed(0.8, &few), shed(1.03, &few).is_some()), (None, true), "it does not stop for a log or two, unless it cannot run");
}

#[test]
fn a_pack_without_room_is_emptied_however_light_it_is() {
    let (know, camp) = (lore(), Camp::default());
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let all = ["PalSphere", "Blueprint_Head003_1", "PalEgg_Normal_01", "IceOrgan", "Spear_2"].map(|item| slot(item, 1));
    let pack = |free: usize| Bag { slots: all.to_vec(), free: Some(free), ..Bag::default() };
    let with = |free: usize, far: f64, full: bool| {
        let (me, pack) = (well(), pack(free));
        let chests = [Building { at: Place { x: far, ..Place::default() }, ..building(CHEST) }];
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &chests,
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
            aside: &|what| full && what == chests[0].id,
        })
    };
    let stores = |goal: Goal| match goal {
        Goal::Store(_, all) => all.into_iter().map(|(slot, _)| slot).collect(),
        _ => Vec::new(),
    };
    let idle = ["slot of PalEgg_Normal_01", "slot of Blueprint_Head003_1", "slot of IceOrgan"];
    assert_eq!(stores(with(5, 500.0, false)), idle, "neither spheres nor weapons");
    assert_eq!(stores(with(20, 500.0, false)).len(), 0, "there is room enough");
    assert_eq!(stores(with(5, 50_000.0, false)).len(), 0, "it does not turn back for that yet");
    assert_eq!(stores(with(0, 50_000.0, false)), idle, "nothing more goes in");
    assert_eq!(stores(with(0, 500.0, true)).len(), 0, "the chest takes nothing");
}

#[test]
fn what_the_camp_takes_is_got_at_the_camp() {
    let mut know = lore();
    know.known.insert("PalBox".into());
    let (me, camp, pack) = (well(), Camp::default(), bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("PalSphere", 9), ("Berries", 9)]));
    let bench = |x: f64| Building { at: Place { x, y: 0.0, z: 0.0 }, ..building("Workbench") };
    let with = |home: f64| {
        let home = Some(Place { x: home, y: 0.0, z: 0.0 });
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings: &[bench(0.0)],
            camp: &camp,
            home,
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
    assert!(gathered(with(0.0)).contains(&"Wood"), "here");
    assert!(matches!(with(12000.0), Goal::Home(_)), "one errand is worth 120 m");
    assert!(gathered(with(60000.0)).is_empty(), "nothing is carried over 600 m: only what is always worth a stop");
}

#[test]
fn with_the_bench_far_off_one_is_put_up_on_the_spot() {
    let far = [Building { at: Place { x: 50000.0, y: 0.0, z: 0.0 }, ..building("Workbench") }];
    let pack = [("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9), ("Pal_crystal_S", 19)];
    assert_eq!(gathered(decided(&well(), &bag(&pack), &lore(), &far, &[])), ["Wood"]);
    let with_wood = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9), ("Pal_crystal_S", 19), ("Wood", 2)]);
    assert_eq!(decided(&well(), &with_wood, &lore(), &far, &[]), Goal::Build("Workbench"));
}

#[test]
fn what_cannot_be_had_is_passed_over() {
    let mut learnt = lore();
    learnt.known.insert("Battle_Armor_Grade_01_Cloth".into());
    let (bench, pack) = ([building("Workbench")], [("Axe_Tier_00", 1), ("PalSphere", 0), ("Bat", 1)]);
    assert_eq!(gathered(decided(&well(), &bag(&pack), &learnt, &bench, &["PalSphere"])), ["Berries"]);
    let wool = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Wool", 4)]);
    assert_eq!(decided(&well(), &wool, &learnt, &bench, &["PalSphere"]), Goal::Make("cloth", 2, bench[0].clone()));
    let cloth = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9), ("cloth", 2)]);
    assert_eq!(gathered(decided(&well(), &cloth, &learnt, &bench, &["PalSphere"])), ["Wood"], "fiber comes with wood");
}

#[test]
fn hunger_unfinished_work_and_pals_come_before_the_plan() {
    let hungry = Me { food: 0.4, ..well() };
    assert_eq!(decided(&hungry, &bag(&[("Berries", 3)]), &lore(), &[], &[]), Goal::Eat("slot of Berries".into()));
    assert_eq!(gathered(decided(&Me { food: 0.2, ..well() }, &bag(&[]), &lore(), &[], &[])), ["Berries", "Mushroom"]);
    let site = Building { done: false, ..building("PalBoxV2") };
    assert_eq!(decided(&well(), &bag(&[]), &lore(), std::slice::from_ref(&site), &[]), Goal::Work(site));
    let sheep = Other { kind: "SheepBall".into(), level: 1, ..Other::default() };
    let (me, with, know) = (well(), bag(&[("PalSphere", 1)]), lore());
    let (camp, roads) = (Camp::default(), Roads::default());
    let sight = |bag| Sight {
        fights: None,
        me: &me,
        bag,
        lore: &know,
        buildings: &[],
        camp: &camp,
        home: None,
        roads: &roads,
        pals: std::slice::from_ref(&sheep),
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
    };
    assert_eq!(next(&sight(&with)), Goal::Catch(sheep.clone()));
    let none = bag(&[]);
    let (starved, both) = (Me { food: 0.4, ..well() }, bag(&[("PalSphere", 1), ("Berries", 3)]));
    assert_eq!(gathered(next(&sight(&none)))[0], "Wood", "without a sphere there is nothing to catch with");
    assert_eq!(next(&Sight { me: &starved, ..sight(&both) }), Goal::Eat("slot of Berries".into()));
    assert_eq!(next(&Sight { me: &starved, fights: Some(&sheep), ..sight(&both) }), Goal::Catch(sheep.clone()), "not in the middle of a fight");
}

#[test]
fn hungry_pals_are_fed_and_broken_tools_repaired() {
    let (me, mut know) = (well(), lore());
    know.known.insert(MENDS.into());
    know.costs.insert(MENDS, Cost { needs: vec![("Wood".into(), 10)], tab: "Product".into(), floor: false, batch: 1 });
    let camp = Camp { hungry: Some("a cat".into()), ..Camp::default() };
    let with = |bag: &Bag, camp: &Camp, buildings: &[Building]| {
        next(&Sight {
            fights: None,
            me: &me,
            bag,
            lore: &know,
            buildings,
            camp,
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
            aside: &|_| false,
        })
    };
    assert_eq!(with(&bag(&[("Berries", 9), ("Meat_SheepBall", 1)]), &camp, &[]), Goal::Feed("slot of Meat_SheepBall".into(), "a cat".into()));
    let mut pack = bag(&[("Wood", 12), ("Axe_Tier_00", 1)]);
    assert!(!matches!(with(&pack, &Camp::default(), &[]), Goal::Build(MENDS)));
    pack.slots[1].worn = 1.0;
    assert_eq!(with(&pack, &Camp::default(), &[]), Goal::Build(MENDS));
    assert_eq!(with(&pack, &Camp::default(), &[building(MENDS)]), Goal::Repair(building(MENDS)));
    pack.slots.push(Slot { id: "slot of Wool".into(), item: "Wool".into(), count: 2, ..Slot::default() });
    let (benches, lacks) = ([building(MENDS), building("Workbench")], [("cloth".to_string(), 1)]);
    let short = next(&Sight {
        fights: None,
        me: &me,
        bag: &pack,
        lore: &know,
        buildings: &benches,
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
        prizes: &[],
        realm: None,
        fresh: &|_| false,
        missions: &[],
        raiders: &[],
        grave: None,
        lacks: &lacks,
        now: None,
        aside: &|_| false,
    });
    assert_eq!(short, Goal::Make("cloth", 1, building("Workbench")), "what it is short of comes first");
}

#[test]
fn what_was_dropped_is_fetched_in_good_health() {
    let (pack, know, camp, there) = (bag(&[]), lore(), Camp::default(), Place { x: 1.0, y: 2.0, z: 3.0 });
    let with = |me: &Me, aside: bool| {
        next(&Sight {
            fights: None,
            me,
            bag: &pack,
            lore: &know,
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
            grave: Some(there),
            lacks: &[],
            now: None,
            aside: &|what| aside && what == "Fetch",
        })
    };
    assert_eq!(with(&well(), false), Goal::Fetch(there));
    assert_eq!(gathered(with(&Me { health: 0.5, ..well() }, false))[0], "Wood");
    assert_eq!(gathered(with(&well(), true))[0], "Wood");
}

#[test]
fn a_mission_comes_before_the_plan() {
    let (me, know, camp) = (well(), lore(), Camp::default());
    let pack = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9), ("Wood", 90), ("Stone", 9)]);
    let with = |task: Task, aside: &str| {
        let missions = [Mission { id: "Main_X", what: String::new(), task }];
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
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
            missions: &missions,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|what| what == aside,
        })
    };
    assert_eq!(with(Task::Statue, ""), Goal::Gather(vec!["Statue"]), "and nothing else on the way");
    assert_ne!(with(Task::Statue, "Statue"), Goal::Gather(vec!["Statue"]), "none can be got to for now");
    assert_eq!(with(Task::Build("PalBoxV2", 1), ""), Goal::Gather(vec!["Pal_crystal_S"]), "what it takes comes first");
    assert_eq!(with(Task::Have(vec![("Wood", 5), ("Fiber", 3)]), ""), Goal::Gather(vec!["Wood"]), "fiber comes with wood");
    assert_eq!(with(Task::Pick("Wood", 1), ""), Goal::Gather(vec!["Wood"]), "what is in the pack already does not count");
    let (site, other) = (Building { done: false, ..building("CampFire") }, Building { done: false, ..building("StonePit") });
    let missions = [Mission { id: "Main_X", what: String::new(), task: Task::Build("CampFire", 1) }];
    let mut know = lore();
    know.costs.insert("CampFire", Cost { needs: vec![("Wood".into(), 5)], tab: String::new(), floor: false, batch: 1 });
    let at_work = |buildings: &[Building]| {
        let home = Some(Place::default());
        next(&Sight {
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
    assert_eq!(at_work(&[other.clone(), site.clone()]), Goal::Work(site), "what it has begun for the mission is finished");
    assert_eq!(at_work(std::slice::from_ref(&other)), Goal::Work(other), "and nothing is left half done where it stands");
    let there = Place { x: 9.0, y: 0.0, z: 0.0 };
    assert_eq!(with(Task::Go(there), ""), Goal::Go("Main_X", there));
    assert_eq!(with(Task::Go(there), "Main_X"), with(Task::Other, ""), "left aside, the plan goes on");
    assert_eq!(with(Task::Eat, ""), Goal::Eat("slot of Berries".into()));
    let (cat, far) = (Other { kind: "PinkCat".into(), ..Other::default() }, Place { x: 90000.0, y: 0.0, z: 0.0 });
    let go = [Mission { id: "Main_X", what: String::new(), task: Task::Go(far) }];
    let walk = |pack: &Bag, buildings: &[Building]| {
        next(&Sight {
            fights: None,
            me: &me,
            bag: pack,
            lore: &know,
            buildings,
            camp: &camp,
            home: None,
            roads: &Roads::default(),
            pals: &[],
            new: Some(&cat),
            wild: &[],
            afar: &[],
            haunts: &[],
            chiefs: &[],
            area: None,
            prizes: &[],
            realm: None,
            fresh: &|_| false,
            missions: &go,
            raiders: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    assert_eq!(walk(&bag(&[("PalSphere", 2)]), &[]), Goal::Catch(cat.clone()), "a new kind is worth a stop");
    assert_eq!(walk(&bag(&[("Axe_Tier_00", 1), ("Bat", 1)]), &[]), Goal::Go("Main_X", far));
    let rich = bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Pal_crystal_S", 9)]);
    assert_eq!(walk(&rich, &[building(BENCH)]), Goal::Make("PalSphere", 5, building(BENCH)), "spheres are made before a long walk");
    let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
    let two = [("Main_X", 90_000.0), ("Sub_Y", 40_000.0)].map(|(id, x)| Mission { id, what: String::new(), task: Task::Go(at(x)) });
    let to = |x: f64, now: Option<&Goal>| {
        next(&Sight {
            fights: None,
            me: &Me { at: at(x), ..me.clone() },
            bag: &bag(&[("Axe_Tier_00", 1), ("Bat", 1)]),
            lore: &know,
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
            missions: &two,
            raiders: &[],
            grave: None,
            lacks: &[],
            now,
            aside: &|_| false,
        })
    };
    assert_eq!(to(0.0, None), Goal::Go("Sub_Y", at(40_000.0)), "the nearest of them first, whichever the game names first");
    assert_eq!(to(60_000.0, Some(&Goal::Go("Main_X", at(90_000.0)))), Goal::Go("Main_X", at(90_000.0)), "and through with the one it is on its way to");
}

#[test]
fn a_place_near_a_statue_counts_as_near() {
    use super::super::roads::Stop;
    let at = |x: f64| Place { x, y: 0.0, z: 0.0 };
    let roads = Roads { stops: vec![Stop { id: Some("a".into()), at: at(0.0) }, Stop { id: Some("b".into()), at: at(200_000.0) }] };
    let (me, with, know, camp) = (well(), bag(&[("PalSphere", 1)]), lore(), Camp::default());
    let sight = Sight {
        fights: None,
        me: &me,
        bag: &with,
        lore: &know,
        buildings: &[],
        camp: &camp,
        home: Some(at(201_000.0)),
        roads: &roads,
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
    };
    assert!(sight.off(at(201_000.0)) < NEARBY && away(&sight).is_some_and(|far| far < ERRAND), "the camp is a trip away, and not a walk of two kilometres");
    assert_eq!(sight.off(at(90_000.0)), 90_000.0);
}

#[test]
fn a_remedy_is_fetched_from_the_chest_it_may_lie_in() {
    let (me, lore, chests) = (well(), lore(), [building(CHEST)]);
    let fetched = |pack: &Bag, aside: &[&str]| decided(&me, pack, &lore, &chests, aside) == Goal::Regain(chests[0].clone());
    let with = |has: &[(&str, i64)], lies: i64| Bag { stored: [("potion_low".to_string(), lies)].into(), ..bag(has) };
    assert!(fetched(&with(&[], 4), &[]));
    assert!(!fetched(&with(&[], 0), &[]), "there is none");
    assert!(!fetched(&with(&[("Potion_Low", 2)], 4), &[]), "it has some");
    assert!(!fetched(&with(&[], 4), &[&pack::no_remedy(&chests[0].id)]), "it was looked for there already");
}
