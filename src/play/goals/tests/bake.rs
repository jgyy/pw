//! Tests of what goes on at the base by itself: how a mission gets its cakes, the research at the lab, and how its Pals are looked after.

use super::*;

/// What it does at the base for a mission that wants two cakes, with this in the chests, these buildings, and who works and waits there.
fn with(stored: &[(&str, i64)], buildings: &[Building], works: &[&str], waits: &[&str]) -> Option<Goal> {
    let kinds = |all: &[&str]| all.iter().map(|kind| kind.to_string()).collect::<Vec<_>>();
    at(stored, buildings, &Camp { works: kinds(works), waits: kinds(waits), ..Camp::default() }, "", |sight| super::super::bake::next(sight, false))
}

/// What one of the choices comes to at such a base, with one thing `left` aside.
fn at(stored: &[(&str, i64)], buildings: &[Building], camp: &Camp, left: &str, choose: impl Fn(&Sight) -> Option<Goal>) -> Option<Goal> {
    let mut pack = bag(&[("PalSphere", 9)]);
    pack.stored = stored.iter().map(|(item, n)| (item.to_lowercase(), *n)).collect();
    seen(&well(), &pack, buildings, camp, left, choose)
}

/// The same for somebody who is well or not, with this in the pack.
fn seen(me: &Me, pack: &Bag, buildings: &[Building], camp: &Camp, left: &str, choose: impl Fn(&Sight) -> Option<Goal>) -> Option<Goal> {
    let cost = |needs: &[(&str, i64)]| Cost { needs: needs.iter().map(|(item, n)| (item.to_string(), *n)).collect(), tab: "Product".into(), floor: false, batch: 1 };
    let mut know = lore();
    know.known.insert("MonsterFarm".into());
    know.costs.insert("MonsterFarm", cost(&[("Wood", 50)]));
    know.known.insert("Special_HatchingPalEgg".into());
    know.costs.insert("HatchingPalEgg", cost(&[("Stone", 30), ("PalCrystal_Ex", 2)]));
    know.costs.insert("Flour", cost(&[("Wheat", 3)]));
    know.costs.insert("Mining1", cost(&[("Stone", 50), ("CopperOre", 30)]));
    know.costs.insert("Watering1", cost(&[("PalFluid", 20), ("AncientParts3", 5)]));
    know.costs.insert("Cake", cost(&[("Flour", 5), ("Berries", 8), ("Milk", 7), ("Egg", 8), ("Honey", 2)]));
    let missions = [Mission { id: "Sub_Breeder01", what: String::new(), task: Task::Have(vec![("Cake", 2)]) }];
    choose(&Sight {
        fights: None,
        me,
        bag: pack,
        lore: &know,
        buildings,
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
        missions: &missions,
        raiders: &[],
        grave: None,
        lacks: &[],
        now: None,
        aside: &|what| what == left,
    })
}

#[test]
fn a_cake_is_baked_once_the_base_has_given_all_that_goes_into_it() {
    let (ranch, box_, mill, stove) = (building("MonsterFarm"), building(PALBOX), building("FlourMill"), building("CookingStove"));
    let all = [ranch.clone(), box_.clone(), mill.clone(), stove.clone()];
    let hands = ["CowPal", "ChickenPal", "SoldierBee"];
    assert_eq!(with(&[("Wood", 60)], &all[1..], &[], &[]), Some(Goal::Build("MonsterFarm")), "first a ranch");
    assert_eq!(with(&[], &all, &["ChickenPal"], &["CowPal"]), Some(Goal::Station(box_, None)), "then who gives the milk");
    assert_eq!(with(&[], &all, &hands, &[]), None, "then it waits for them");
    assert_eq!(with(&[("Wheat", 7)], &all, &hands, &[]), Some(Goal::Make("Flour", 2, mill)), "what wheat there is, is milled");
    let one = [("Flour", 10), ("Berries", 99), ("Milk", 8), ("Egg", 9), ("Honey", 3)];
    assert_eq!(with(&one, &all, &hands, &[]), Some(Goal::Make("Cake", 1, stove)), "and one baked as soon as there is enough for one");
}

#[test]
fn the_lab_is_never_left_without_something_to_research() {
    let (lab, mut camp) = (building("Lab"), Camp::default());
    camp.lab = super::super::super::camp::lab::Lab { idle: true, open: vec!["Watering1", "Mining1"], done: 0 };
    let (all, enough) = ([lab.clone()], [("Stone", 60), ("CopperOre", 40)]);
    let does = |stored: &[(&str, i64)], camp: &Camp, left: &str| at(stored, &all, camp, left, super::super::research);
    assert_eq!(does(&enough, &camp, ""), Some(Goal::Research(lab.clone(), "Mining1")), "what there is everything for");
    assert_eq!(does(&[("Stone", 60)], &camp, ""), Some(Goal::Gather(vec!["CopperOre"])), "or else what can be had here is got");
    assert_eq!(does(&enough, &camp, "Mining1"), None, "what did not begin is left for a while");
    camp.lab.idle = false;
    assert_eq!(does(&enough, &camp, ""), None, "the Pals are at it");
}

#[test]
fn a_pal_that_fainted_or_is_hurt_is_looked_after() {
    let camp = Camp { fallen: Some("garm".into()), hurt: Some("fox".into()), ..Camp::default() };
    let given = |pack: &[(&str, i64)], left: &str| match seen(&well(), &bag(pack), &[], &camp, left, super::super::pack::tend) {
        Some(Goal::Use(_, item, Some(pal))) => Some((item, pal)),
        _ => None,
    };
    assert_eq!(given(&[("PalRevive", 1), ("Potion_Low", 2)], ""), Some(("PalRevive".into(), "garm".into())), "on its feet again first");
    assert_eq!(given(&[("Potion_Low", 2)], ""), Some(("Potion_Low".into(), "fox".into())), "then who is hurt");
    assert_eq!(given(&[("Potion_Low", 1)], ""), None, "the last one is for the character");
    assert_eq!(given(&[("Potion_Low", 2)], "Potion_Low for a Pal"), None, "not before the last one has worked");
}

#[test]
fn for_a_pal_that_fainted_beside_it_it_goes_a_long_way_home() {
    let (far, all) = (Me { at: Place { x: 60_000.0, ..Place::default() }, ..well() }, [building(PALBOX)]);
    let does = |me: &Me, camp: Camp| seen(me, &bag(&[]), &all, &camp, "", super::super::caring);
    let sees = || Some(Goal::Station(all[0].clone(), None));
    assert_eq!(does(&far, Camp { down: 1, fainted: 1, ..Camp::default() }), sees());
    assert_eq!(does(&far, Camp { fainted: 1, ..Camp::default() }), None, "one that works there waits until it is near");
    assert_eq!(does(&far, Camp { better: true, ..Camp::default() }), None, "as does a stronger one that is well again");
    assert_eq!(does(&well(), Camp { better: true, ..Camp::default() }), sees());
}

#[test]
fn pals_are_sent_out_from_the_station_as_soon_as_nobody_is() {
    use super::super::super::camp::trips::{Trip, STATION};
    let station = building(STATION);
    let does = |trip: Trip, spare: i64, left: &str| seen(&well(), &bag(&[]), std::slice::from_ref(&station), &Camp { trip, spare, ..Camp::default() }, left, super::super::expeditions);
    assert_eq!(does(Trip::Ready, 40, ""), Some(Goal::Expedite(station.clone())));
    assert_eq!(does(Trip::Back, 3, ""), Some(Goal::Expedite(station.clone())), "what they brought is taken");
    assert_eq!((does(Trip::Ready, 3, ""), does(Trip::Away, 40, "")), (None, None), "too few, and while they are out");
    assert_eq!(does(Trip::Ready, 40, &station.id), None, "not while it does not work");
}

#[test]
fn hungry_it_eats_from_the_chests_rather_than_stand_where_nothing_grows() {
    use super::super::pack::{no_food, FEEDS};
    let chest = building(FEEDS);
    let mut pack = bag(&[]);
    pack.stored.insert("berries".into(), 900);
    let does = |far: f64, food: f64, left: &str| {
        let mut me = well();
        (me.food, me.at.x) = (food, me.at.x + far);
        seen(&me, &pack, std::slice::from_ref(&chest), &Camp::default(), left, super::super::hungry)
    };
    let wild = Some(Goal::Gather(vec!["Berries", "Mushroom"]));
    assert_eq!(does(0.0, 0.2, ""), Some(Goal::Regain(chest.clone())), "at the camp it takes some along");
    assert_eq!(does(200_000.0, 0.2, ""), wild, "what grows close by comes first");
    assert!(matches!(does(200_000.0, 0.2, "Food"), Some(Goal::Home(_))), "where nothing does it goes home");
    assert_eq!(does(0.0, 0.2, &no_food(&chest.id)), wild);
}

#[test]
fn what_the_camp_has_everything_for_is_put_up_while_it_is_there() {
    let does = |far: f64, stone: i64, left: &str| {
        let (mut me, mut pack) = (well(), bag(&[]));
        me.at.x += far;
        pack.stored = [("stone".to_string(), stone), ("palcrystal_ex".to_string(), 9)].into();
        seen(&me, &pack, &[building("MonsterFarm")], &Camp::default(), left, super::super::craft::handy)
    };
    assert_eq!(does(0.0, 40, ""), Some(Goal::Build("HatchingPalEgg")));
    assert_eq!((does(0.0, 3, ""), does(50_000.0, 40, "")), (None, None), "not when something has to be got for it first, nor from afar");
    assert_eq!(does(0.0, 40, "HatchingPalEgg"), None);
}

#[test]
fn an_egg_goes_into_the_incubator_as_soon_as_there_is_none_in_it() {
    use super::super::super::camp::eggs::{Nest, NEST};
    let all = [building(NEST)];
    let does = |nest: Nest, pack: &[(&str, i64)], left: &str| seen(&well(), &bag(pack), &all, &Camp { nest, ..Camp::default() }, left, super::super::hatching);
    let sees_to_it = Some(Goal::Hatch(all[0].clone()));
    assert_eq!(does(Nest::Empty, &[("PalEgg_Dragon_05", 1)], ""), sees_to_it);
    assert_eq!(does(Nest::Hatched, &[], ""), sees_to_it, "who has hatched is taken out");
    assert_eq!((does(Nest::Warm, &[("PalEgg_Dragon_05", 1)], ""), does(Nest::Empty, &[], "")), (None, None));
    assert_eq!(does(Nest::Empty, &[("PalEgg_Dragon_05", 1)], NEST), None);
}

#[test]
fn eggs_wait_in_the_pack_once_somebody_can_hatch_from_them() {
    use super::super::super::camp::eggs::NEST;
    let (heavy, chest) = (Me { load: 0.95, ..well() }, building("ItemChest"));
    let mut eggs = bag(&[("PalEgg_Dragon_05", 1), ("PalEgg_Ice_03", 1)]);
    eggs.slots.iter_mut().for_each(|slot| slot.part = "Common");
    let goes = |all: &[crate::play::camp::Building]| seen(&heavy, &eggs, all, &Camp::default(), "", |sight| super::super::pack::lighten(sight, true));
    assert!(matches!(goes(std::slice::from_ref(&chest)), Some(Goal::Store(_, all)) if all.len() == 2));
    assert_eq!(goes(&[chest, building(NEST)]), None);
}

#[test]
fn a_hunt_that_was_in_vain_is_not_gone_on_with() {
    use super::super::super::pals;
    let haunts = [Haunt { at: Place { x: 9000.0, y: 0.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "Hedgehog".into(), level: 2.0, share: 1.0 }] }];
    let does = |left: &str| seen(&well(), &bag(&[("PalSphere", 9)]), &[], &Camp::default(), left, |sight| super::super::hunt(&Sight { haunts: &haunts, ..*sight }, &["Hedgehog"]));
    assert_eq!(does(""), Some(Goal::Seek("Hedgehog".into(), haunts[0].at)));
    assert_eq!(does(&pals::hunt("Hedgehog")), None);
}

#[test]
fn where_the_story_goes_on_comes_before_a_hunt_and_before_what_the_base_takes() {
    let haunts = [Haunt { at: Place { x: 9000.0, y: 0.0, z: 0.0 }, kinds: vec![wilds::Dweller { kind: "KingAlpaca".into(), level: 2.0, share: 1.0 }] }];
    let client = Place { x: 90_000.0, y: 0.0, z: 0.0 };
    let show = Mission { id: "Sub_PalDisplay_A_01", what: String::new(), task: Task::Show(vec!["KingAlpaca"], Place { x: 400_000.0, ..client }) };
    let after = |id: &'static str| {
        let missions = [show.clone(), Mission { id, what: String::new(), task: Task::Go(client) }];
        seen(&well(), &bag(&[("PalSphere", 9)]), &[], &Camp::default(), "", |sight| {
            let sight = Sight { haunts: &haunts, missions: &missions, ..*sight };
            let first = missions.iter().find_map(|m| super::super::on_mission(&sight, m, None))?;
            Some(super::super::nearest(&sight, first))
        })
    };
    assert_eq!(after("Main_DefeatForestBoss"), Some(Goal::Go("Main_DefeatForestBoss", client)));
    assert!(matches!(after("Sub_Breeder02"), Some(Goal::Seek(kind, _)) if kind == "KingAlpaca"), "one aside from the story waits its turn");
    assert!(super::super::stocks_up(&Goal::Gather(vec!["CopperOre"])) && !super::super::stocks_up(&Goal::Build("ElectricGenerator")));
}
