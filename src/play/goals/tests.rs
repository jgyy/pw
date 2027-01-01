//! Tests of what is done next.

use super::super::camp::level::{self, FLOOR};
use super::super::lore::Cost;
use super::super::senses::Slot;
use super::*;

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
        pals: &[],
        new: None,
        wild: &[],
        afar: &[],
        haunts: &[],
        area: None,
        fresh: &|_| false,
        missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
    let (know, camp) = (lore(), Camp::default());
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let pack = Bag { slots: vec![slot("Wood", 56), slot("Stone", 20), slot("Fiber", 98), slot("PalEgg_Water_03", 1)], ..Bag::default() };
    let with = |load: f64, buildings: &[Building]| {
        let me = Me { load, ..well() };
        next(&Sight {
            fights: None,
            me: &me,
            bag: &pack,
            lore: &know,
            buildings,
            camp: &camp,
            home: None,
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    let (wood, fiber, egg) = (("slot of Wood".to_string(), 26), ("slot of Fiber".to_string(), 58), ("slot of PalEgg_Water_03".to_string(), 1));
    assert_eq!(with(1.03, &[]), Goal::Shed(vec![wood.clone(), fiber.clone()]), "but not the egg");
    assert_eq!(with(0.6, &[building(CHEST)]), Goal::Store(building(CHEST), vec![wood, fiber, egg]));
    assert!(matches!(with(0.6, &[]), Goal::Build(_) | Goal::Gather(_)), "it is light enough to go on");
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
    let camp = Camp::default();
    let sight = |bag| Sight {
        fights: None,
        me: &me,
        bag,
        lore: &know,
        buildings: &[],
        camp: &camp,
        home: None,
        pals: std::slice::from_ref(&sheep),
        new: None,
        wild: &[],
        afar: &[],
        haunts: &[],
        area: None,
        fresh: &|_| false,
        missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
        pals: &[],
        new: None,
        wild: &[],
        afar: &[],
        haunts: &[],
        area: None,
        fresh: &|_| false,
        missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &missions,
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &missions,
            grave: None,
            lacks: &[],
            now: None,
            aside: &|_| false,
        })
    };
    assert_eq!(at_work(&[other.clone(), site.clone()]), Goal::Work(site), "what it has begun for the mission is finished");
    assert_eq!(at_work(&[other]), Goal::Build("CampFire"), "all else can wait");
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
            pals: &[],
            new: Some(&cat),
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &go,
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
}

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
            pals: &[],
            new: None,
            wild,
            afar: &[],
            haunts: &haunts,
            area: None,
            fresh: &|_| false,
            missions: &missions,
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
            pals: &[],
            new: None,
            wild: &[],
            afar,
            haunts: &haunts,
            area: None,
            fresh: &|_| false,
            missions: &missions,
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
    let (far, grave) = (Place { x: 90_000.0, y: 0.0, z: 0.0 }, Place { x: 25_000.0, y: 0.0, z: 0.0 });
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[Mission { id: "Main_X", what: String::new(), task: Task::Go(Place { x: 50_000.0, ..Place::default() }) }],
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
            pals: &[],
            new: None,
            wild: &[],
            afar,
            haunts: &[],
            area: None,
            fresh: &|_| true,
            missions: &missions,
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &missions,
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
                pals: &[],
                new: None,
                wild: &[],
                afar: &[],
                haunts: &haunts,
                area: None,
                fresh: &|_| false,
                missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: Some(&area),
            fresh: &|_| false,
            missions: &missions,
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
    let goes = |x: f64| {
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &haunts,
            area: None,
            fresh: &|_| false,
            missions: &missions,
            grave: None,
            lacks: &[],
            now: Some(&Goal::Go("Sub_Nomad03", Place { x: 80_000.0, y: 0.0, z: 0.0 })),
            aside: &|_| false,
        })
    };
    assert!(matches!(goes(30_000.0), Goal::Seek(kind, _) if kind == "Kitsunebi"));
    assert!(matches!(goes(60_000.0), Goal::Go("Sub_Nomad03", _)));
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
            pals: &[],
            new: None,
            wild: &[],
            afar: &[],
            haunts: &[],
            area: None,
            fresh: &|_| false,
            missions: &[],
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
