//! Tests of what it makes to fight with and to wear.

use std::slice::from_ref;

use super::super::gear::{kit, outdone, poorly_armed, warm, wear};
use super::super::pack::{lighten, stray, unload};
use super::super::raise::defend;
use super::*;

/// What this comes to for somebody who knows these technologies, at a base with these buildings so far off.
fn seen(known: &[&str], pack: &Bag, buildings: &[Building], far: f64, of: &dyn Fn(&Sight) -> Option<Goal>) -> Option<Goal> {
    let mut know = lore();
    let cost = |needs: &[(&str, i64)], batch: i64| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), batch, ..Cost::default() };
    know.known.extend(known.iter().map(|name| name.to_string()));
    know.costs.extend([
        ("BronzeSword", cost(&[("CopperIngot", 15), ("Processed_Wood", 2), ("Stone", 15)], 1)),
        ("FurArmor", cost(&[("Leather", 10), ("CopperIngot", 10), ("Fiber", 20)], 1)),
        ("Shield_02", cost(&[("CopperIngot", 10), ("Pal_crystal_S", 30), ("PalCrystal_Ex", 5)], 1)),
        ("Processed_Wood", cost(&[("Wood", 10), ("Fiber", 5), ("MachineParts", 1)], 1)),
        ("MachineParts", cost(&[("CopperIngot", 1)], 5)),
        ("CopperIngot", cost(&[("CopperOre", 2)], 1)),
    ]);
    let me = Me { at: Place { x: far, y: 0.0, z: 0.0 }, cold: true, ..well() };
    of(&Sight {
        fights: None,
        me: &me,
        bag: pack,
        lore: &know,
        buildings,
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
}

#[test]
fn better_things_are_made_where_the_game_makes_them() {
    let (factory, furnace) = (building("Factory_Hard_01"), building(FURNACE));
    let all = [building(BENCH), factory.clone(), furnace.clone()];
    let rich = bag(&[("Bat2", 1), ("CopperIngot", 15), ("Processed_Wood", 2), ("Stone", 15)]);
    assert_eq!(seen(&["BronzeSword"], &rich, &all, 100.0, &kit), Some(Goal::Make("BronzeSword", 1, factory.clone())), "a plain bench makes none");
    assert_eq!(seen(&["BronzeSword"], &rich, &all[..1], 100.0, &kit), None, "without the better bench there is no use in it");
    assert_eq!(seen(&[], &rich, &all, 100.0, &kit), None, "nor without knowing how");
    let armed = bag(&[("BronzeSword", 1), ("CopperIngot", 15), ("Processed_Wood", 2), ("Stone", 15)]);
    assert_eq!(seen(&["BronzeSword", "Spear_2"], &armed, &all, 100.0, &kit), None, "it has the best there is");
    assert!(matches!(seen(&["BronzeSword"], &bag(&[("CopperOre", 60)]), &all, 100.0, &kit), Some(Goal::Make("CopperIngot", 16, at)) if at == furnace), "the parts for the planks are counted in");
    assert_eq!(seen(&["BronzeSword"], &bag(&[("Stone", 15)]), &all, 100.0, &kit), Some(Goal::Gather(vec!["CopperOre"])));
    assert_eq!(seen(&["BronzeSword"], &bag(&[]), &all, 60_000.0, &kit), Some(Goal::Home(Place::default())), "what is made at the camp is got near it");
    assert_eq!(seen(&["BronzeSword"], &bag(&[]), &all, 200_000.0, &kit), None, "from the other end of the world it does not turn back");
    assert_eq!(seen(&["Shield_02"], &bag(&[("CopperIngot", 10), ("Pal_crystal_S", 30)]), &all, 100.0, &kit), None, "what nobody can gather is missing");
}

#[test]
fn what_shoots_gets_the_place_of_the_worst_it_strikes_with() {
    let slot = |item: &str, part: &'static str| Slot { id: format!("{part} {item}"), item: item.into(), count: 1, part, worn: 0.0 };
    let pack = |all: &[(&str, &'static str)]| Bag { slots: all.iter().map(|(item, part)| slot(item, part)).collect(), ..Bag::default() };
    let does = |pack: &Bag| seen(&[], pack, &[], 100.0, &wear);
    let new = pack(&[("Spear_2", "WeaponLoadout"), ("Bat2", "WeaponLoadout"), ("Axe_Tier_01", "WeaponLoadout"), ("BowGun", "Common")]);
    assert_eq!(does(&new), Some(Goal::Wear("Common BowGun".into(), "WeaponLoadout Bat2".into(), "BowGun".into())));
    assert_eq!(does(&pack(&[("Spear_2", "WeaponLoadout"), ("BowGun", "WeaponLoadout"), ("BowGun", "Common")])), None, "one of them is enough");
    assert_eq!(does(&pack(&[("Spear_2", "WeaponLoadout"), ("BowGun", "Common")])), None, "it does not give away the last it strikes with");
}

#[test]
fn no_boss_is_gone_after_with_a_poor_weapon() {
    let all = [building(BENCH), building("Factory_Hard_01"), building(FURNACE)];
    let poorly = |known: &[&str], pack: &[(&str, i64)], far: f64| {
        let told = seen(known, &bag(pack), &all, far, &|sight| poorly_armed(sight).then_some(Goal::Grow));
        told.is_some()
    };
    assert!(poorly(&["BronzeSword"], &[("Spear_2", 1)], 100.0), "it can make a better one");
    assert!(!poorly(&["BronzeSword"], &[("BronzeSword", 1)], 100.0) && !poorly(&[], &[("Bat2", 1)], 100.0), "it has the best it knows");
    assert!(!poorly(&["BronzeSword"], &[("Spear_2", 1)], 200_000.0), "from the other end of the world it does not turn back for that");
}

#[test]
fn it_sets_out_light() {
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let pack = Bag { slots: vec![slot("CopperOre", 40), slot("Player_Outfit_GrassBoss001", 1), slot("PalSphere", 9), slot("Leather", 20)], ..Bag::default() };
    let know = ["BronzeSword"];
    let with = |far: f64, leaving: bool| match seen(&know, &pack, &[building(CHEST)], far, &|sight| lighten(&Sight { me: &Me { load: 0.7, ..sight.me.clone() }, ..*sight }, leaving)) {
        Some(Goal::Store(_, all)) => all.into_iter().map(|(slot, n)| (slot.replace("slot of ", ""), n)).collect(),
        _ => Vec::new(),
    };
    let all = |ore: i64| vec![("Leather".to_string(), 10), ("CopperOre".to_string(), ore), ("Player_Outfit_GrassBoss001".to_string(), 1)];
    let sorted = |mut all: Vec<(String, i64)>| {
        all.sort();
        all
    };
    assert_eq!(sorted(with(100.0, true)), sorted(all(30)), "the ore stays at the base, where it is wanted");
    assert!(sorted(with(100.0, false)).iter().all(|(item, n)| item != "CopperOre" || *n < 30), "what is to be smelted right away stays with it");
    assert!(!with(20_000.0, true).is_empty() && with(40_000.0, true).is_empty(), "it turns back for that, but not from the other end of the land");
    assert!(with(20_000.0, false).is_empty(), "nor while it is still light enough for what it does out there");
    let far = [Building { at: Place { x: 3860.0, ..Place::default() }, ..building("ItemChest_02") }];
    let light = |load: f64, of: &dyn Fn(&Sight) -> Option<Goal>| seen(&know, &pack, &far, 100.0, &|sight| of(&Sight { me: &Me { load, ..sight.me.clone() }, ..*sight }));
    assert_eq!(light(0.7, &|sight| lighten(sight, true)), None, "nothing goes into a chest that the base does not reach");
    assert_eq!((light(0.4, &stray), light(0.7, &stray)), (Some(Goal::Regain(far[0].clone())), None), "but what lies there is got back, when it can carry it");
}

#[test]
fn a_raid_on_the_base_comes_before_all_else() {
    let foe = |id: &str, x: f64, level: i64| Other { id: id.into(), kind: "LizardMan".into(), level, at: Place { x, ..Place::default() }, ..Other::default() };
    let raid = [foe("a", 3000.0, 10), foe("b", 6000.0, 10)];
    let does = |far: f64, raiders: &[Other], health: f64, now: Option<&Goal>, left: &str| {
        let told = seen(&[], &bag(&[]), &[], far, &|sight| defend(&Sight { me: &Me { health, level: 18, ..sight.me.clone() }, raiders, now, aside: &|what| what == left, ..*sight }));
        told.map(|goal| if let Goal::Defend(foe) = goal { foe.id } else { String::new() })
    };
    assert_eq!(does(0.0, &raid, 1.0, None, ""), Some("a".into()), "the nearest first");
    assert_eq!(does(0.0, &raid, 1.0, Some(&Goal::Defend(raid[1].clone())), ""), Some("b".into()), "but it goes through with the one it is at");
    assert_eq!(does(0.0, &raid, 1.0, None, "a"), Some("b".into()), "and leaves one that it cannot get at");
    assert_eq!((does(0.0, &raid, 0.3, None, ""), does(90_000.0, &raid, 1.0, None, "")), (None, None), "not when it is hurt, nor from the other end of the land");
    assert_eq!(does(0.0, &[foe("c", 3000.0, 40)], 1.0, None, ""), None, "nor against those it is no match for");
}

#[test]
fn nobody_walks_to_a_chest_for_a_trifle() {
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let goes = |ore: i64, load: f64, leaving: bool| {
        let pack = Bag { slots: vec![slot("CopperOre", 10 + ore)], ..Bag::default() };
        let told = seen(&[], &pack, &[building(CHEST)], 2000.0, &|sight| {
            let lore = Lore { weighs: [("CopperOre".to_string(), 8.0)].into(), ..sight.lore.clone() };
            lighten(&Sight { me: &Me { load, bears: 600.0, ..sight.me.clone() }, lore: &lore, ..*sight }, leaving)
        });
        told.is_some()
    };
    assert!(!goes(2, 0.65, false) && goes(12, 0.65, false), "three in a hundred are not worth it");
    assert!(goes(5, 0.65, true) && goes(5, 0.95, false), "but when it sets out, or crawls, less will do");
}

#[test]
fn what_it_can_still_carry_goes_into_the_chest() {
    let slot = |item: &str, count| Slot { id: format!("slot of {item}"), item: item.into(), count, part: "Common", worn: 0.0 };
    let pack = Bag { slots: vec![slot("CopperOre", 60)], ..bag(&[("Wood", 90), ("Stone", 90)]) };
    let store = Goal::Store(building(CHEST), Vec::new());
    let does = |load: f64, far: f64, now: Option<&Goal>, of: &dyn Fn(&Sight) -> Option<Goal>| {
        seen(&[], &pack, &[building(CHEST)], far, &|sight| of(&Sight { me: &Me { load, ..sight.me.clone() }, now, ..*sight })).map(|goal| matches!(goal, Goal::Store(..)))
    };
    let (rid, lays_off) = (&|sight: &Sight| unload(sight), &|sight: &Sight| lighten(sight, false));
    assert_eq!((does(0.85, 20_000.0, None, rid), does(0.85, 20_000.0, None, lays_off)), (None, Some(true)), "it is carried home");
    assert_eq!(does(1.1, 20_000.0, None, rid), Some(false), "what it cannot run with is thrown away");
    assert_eq!(does(0.85, 60_000.0, None, rid), Some(false), "and what it is too far to carry");
    assert_eq!((does(0.7, 10_000.0, None, lays_off), does(0.7, 10_000.0, Some(&store), lays_off)), (None, Some(true)), "on its way to the chest it does not turn round");
    assert_eq!(does(0.7, 10_000.0, None, rid), None, "and no other chest is put up while that one takes something");
}

#[test]
fn a_few_spheres_are_made_before_it_sets_out() {
    let all = [building(BENCH)];
    let know = ["Special_PalSphere_Grade_01"];
    assert_eq!(seen(&know, &bag(&[("PalSphere", 2), ("Pal_crystal_S", 10)]), &all, 100.0, &kit), Some(Goal::Make("PalSphere", 10, all[0].clone())));
    assert_eq!(seen(&know, &bag(&[("PalSphere", 2)]), &all, 100.0, &kit), Some(Goal::Gather(vec!["Pal_crystal_S"])));
    assert_eq!(seen(&know, &bag(&[("PalSphere_Mega", 5)]), &all, 100.0, &kit), None);
}

#[test]
fn what_is_better_is_put_to_use_and_the_old_laid_in_the_chest() {
    let slot = |item: &str, part: &'static str, worn: f64| Slot { id: format!("{part} {item}"), item: item.into(), count: 1, part, worn };
    let pack = |all: &[(&str, &'static str, f64)]| Bag { slots: all.iter().map(|(item, part, worn)| slot(item, part, *worn)).collect(), ..Bag::default() };
    let chest = [building(CHEST)];
    let does = |pack: &Bag, far: f64| seen(&[], pack, &chest, far, &wear);
    let new = pack(&[("Bat", "WeaponLoadout", 0.0), ("Bat2", "WeaponLoadout", 0.0), ("BronzeSword", "Common", 0.0)]);
    assert_eq!(does(&new, 100.0), Some(Goal::Wear("Common BronzeSword".into(), "WeaponLoadout Bat".into(), "BronzeSword".into())), "the worst makes room");
    let worn = pack(&[("BronzeSword", "WeaponLoadout", 0.0), ("Bat2", "WeaponLoadout", 0.0), ("Bat", "Common", 0.0)]);
    assert_eq!(does(&worn, 100.0), Some(Goal::Store(chest[0].clone(), vec![("Common Bat".into(), 1)])));
    assert_eq!(does(&worn, 50_000.0), None, "no chest is walked to for that");
    assert_eq!(does(&pack(&[("ClothArmor", "PlayerEquipArmor", 0.0), ("FurArmor", "Common", 1.0)]), 100.0), None, "a broken one is no better");
    assert_eq!(does(&pack(&[("FurArmor", "PlayerEquipArmor", 0.0), ("FurArmor_2", "Common", 0.0)]), 100.0), None, "of the same kind either will do");
    assert!(outdone(&new, "Bat2") && outdone(&new, "Spear_2") && !outdone(&new, "Sword") && !outdone(&new, "ClothArmor") && !outdone(&new, "Wood"));
}

#[test]
fn a_mission_that_wants_a_worker_gets_one_from_the_party() {
    let (me, know, pack, palbox) = (well(), lore(), bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9)]), [building(PALBOX)]);
    let missions = [Mission { id: "Main_WorkPal", what: String::new(), task: Task::Man }];
    let with = |going: &[&str], posts: i64| {
        let camp = Camp { going: going.iter().map(|kind| kind.to_string()).collect(), posts, room: 5 - going.len() as i64, ..Camp::default() };
        seeing(&missions, &camp, &me, &pack, &know, &palbox)
    };
    let goes = Goal::Station(palbox[0].clone(), None);
    assert_eq!(with(&["SheepBall", "PinkCat"], 1), goes);
    assert_ne!(with(&["SheepBall"], 1), goes, "its only Pal stays with it");
    assert_ne!(with(&["SheepBall", "PinkCat"], 0), goes, "there is no post to fill");
}

#[test]
fn who_is_to_be_shown_to_somebody_close_by_is_shown_first() {
    let (me, know, pack, palbox) = (well(), lore(), bag(&[("Axe_Tier_00", 1), ("Bat", 1), ("Berries", 9)]), [building(PALBOX)]);
    let at = |x: f64| Place { x, ..Place::default() };
    let missions = |x: f64| {
        let task = [Task::Meet(at(-20_000.0)), Task::Show(vec!["Garm"], at(x)), Task::Bring(vec!["Legend"], at(x + 500.0))];
        task.into_iter().zip(["Sub_A", "Sub_B", "Sub_C"]).map(|(task, id)| Mission { id, what: String::new(), task }).collect::<Vec<_>>()
    };
    let with = |x: f64, going: &[&str], skill: &str| {
        let camp = Camp { going: going.iter().map(|kind| kind.to_string()).collect(), skills: [vec![], vec![skill.to_string()]], fainted: 1, ..Camp::default() };
        seeing(&missions(x), &camp, &me, &pack, &know, &palbox)
    };
    assert_eq!(with(4000.0, &["Garm"], ""), Goal::Go("Sub_B", at(4000.0)), "before all there is to do at the base");
    assert_eq!(with(4000.0, &[], "Legend"), Goal::Go("Sub_C", at(4500.0)), "one with such a skill as well");
    assert!(!matches!(with(4000.0, &[], ""), Goal::Go("Sub_B" | "Sub_C", _)), "not without one");
    assert!(!matches!(with(40_000.0, &["Garm"], ""), Goal::Go("Sub_B", _)), "nor from far off");
}

/// What it does next with these missions, at the middle of its camp.
fn seeing(missions: &[Mission], camp: &Camp, me: &Me, pack: &Bag, know: &Lore, palbox: &[Building]) -> Goal {
    next(&Sight {
        fights: None,
        me,
        bag: pack,
        lore: know,
        buildings: palbox,
        camp,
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
        missions,
        raiders: &[],
        grave: None,
        lacks: &[],
        now: None,
        aside: &|_| false,
    })
}

#[test]
fn it_does_not_go_cold() {
    let (bench, wool) = (building(BENCH), [("Wool", 4), ("Fiber", 7)]);
    let knows = ["Battle_Armor_Grade_01_Cloth"];
    let cloth = Some(Goal::Make("Cloth", 2, bench.clone()));
    let named = |goal: Option<Goal>| goal.map(|goal| goal.to_string().to_lowercase());
    assert_eq!(named(seen(&knows, &bag(&wool), from_ref(&bench), 100.0, &kit)), named(cloth.clone()), "it is made before it sets out");
    assert_eq!(named(seen(&knows, &bag(&wool), from_ref(&bench), 100.0, &warm)), named(cloth));
    assert_eq!(seen(&knows, &bag(&[("FurArmor", 1)]), from_ref(&bench), 100.0, &warm), None, "fur is as warm");
    assert_eq!(seen(&[], &bag(&wool), from_ref(&bench), 100.0, &warm), None, "it does not know how");
    let half = Building { done: false, ..building(BED) };
    assert_eq!(seen(&[], &bag(&[]), &[building(PALBOX), half.clone()], 100.0, &|sight| Some(next(sight))), Some(Goal::Work(half)), "a bed it has begun is finished");
}
