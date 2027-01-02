//! Tests of the walking.

use super::land::route::passed;
use super::land::How;
use super::*;

/// A place on level ground.
fn at(x: f64, y: f64) -> Place {
    Place { x, y, z: 0.0 }
}

#[test]
fn it_has_fallen_when_its_way_goes_on_far_above_it() {
    let at = |x: f64, z: f64| Place { x, y: 0.0, z };
    assert!(below(at(0.0, 0.0), at(300.0, 1200.0)));
    assert!(!below(at(0.0, 0.0), at(300.0, 200.0)), "a step");
    assert!(!below(at(0.0, 0.0), at(2000.0, 1200.0)), "a slope");
    assert!(!below(at(0.0, 1200.0), at(300.0, 0.0)), "further down is where it may go");
    assert!(fell(at(0.0, 1600.0), at(400.0, 0.0), None) && fell(at(0.0, 1600.0), at(400.0, 0.0), Some(at(900.0, 1500.0))), "off a cliff");
    assert!(!fell(at(0.0, 1600.0), at(400.0, 0.0), Some(at(500.0, 100.0))), "down a ledge as it meant to");
    assert!(!fell(at(0.0, 300.0), at(400.0, 0.0), None) && !fell(at(0.0, 0.0), at(400.0, 1600.0), None), "a step down, and up");
}

#[test]
fn the_more_often_it_got_stuck_at_a_place_the_further_it_keeps_off() {
    let now = Instant::now();
    let stuck = |places: &[f64]| keeps_off(&places.iter().map(|x| (at(*x, 0.0), now)).collect::<Vec<_>>()).iter().map(|(_, about)| *about).collect::<Vec<_>>();
    let once = land::SPOILT.0;
    assert_eq!(stuck(&[0.0, 9000.0]), [once, once], "two places");
    assert_eq!(stuck(&[0.0, 300.0, 600.0]), [once * 3.0; 3], "one and the same");
    assert_eq!(stuck(&[0.0; 30]), [AGAIN.1; 30]);
    let mut walker = Walker { spoilt: vec![(at(0.0, 0.0), now)], lost: 2, ..Walker::default() };
    walker.anew();
    assert_eq!((walker.spoilt.len(), walker.lost), (1, 0), "it is remembered from one walk to the next");
}

#[test]
fn what_is_left_to_walk_follows_the_corners() {
    assert_eq!(length(at(0.0, 0.0), &[], at(3.0, 4.0)), 5.0);
    assert_eq!(length(at(0.0, 0.0), &[at(0.0, 10.0), at(10.0, 10.0)], at(10.0, 0.0)), 30.0);
}

#[test]
fn what_is_far_off_is_gone_to_in_stages() {
    let stage = |x: f64, y: f64, length: f64| Way { corners: vec![at(x, y)], length, ..Way::default() };
    let all = [stage(15000.0, 0.0, 16000.0), stage(0.0, 15000.0, 15000.0), stage(11000.0, 2000.0, 11500.0), stage(-4500.0, 0.0, 4500.0)];
    assert_eq!(toward(&all, at(60000.0, 0.0)), Some(&all[0]), "the one that brings it on the most");
    let round = [stage(15000.0, 0.0, 60000.0), all[2].clone()];
    assert_eq!(toward(&round, at(60000.0, 0.0)), Some(&round[1]), "but for a long way about");
    assert!(leads(&Me::default(), at(60000.0, 0.0), &all[0]) && !leads(&Me::default(), at(60000.0, 0.0), &all[3]));
    assert_eq!((toward(&[], at(1.0, 1.0)), about(at(0.0, 0.0), &[10.0, 20.0], 4).len()), (None, 8));
}

#[test]
fn a_wall_is_climbed_as_far_as_the_breath_lasts() {
    assert!(worth(Some(300.0), 0.5, false, 0.0) && worth(Some(800.0), 1.0, false, 2000.0), "a low one, or one towards the goal");
    assert!(!worth(Some(800.0), 1.0, false, 0.0) && !worth(Some(800.0), 0.5, true, 2000.0), "not out of the way, nor too high");
    assert!(worth(None, 0.3, true, 0.0) && !worth(None, 1.0, false, 2000.0), "without known ground above only out of the water");
}

#[test]
fn what_is_known_far_off_may_be_got_to_in_stages_too() {
    let (me, known) = (Me::default(), Way { known: true, ..Way::default() });
    assert!(!afar(&me, &known, at(12000.0, 0.0)) && afar(&me, &known, at(45000.0, 0.0)), "the camp, from far off");
    assert!(afar(&me, &Way::default(), at(12000.0, 0.0)) && !afar(&me, &Way { whole: true, ..known }, at(45000.0, 0.0)));
}

#[test]
fn a_way_about_something_keeps_clear_of_it() {
    let (bear, goal) = (at(1000.0, 0.0), at(2000.0, 0.0));
    assert!(passes(at(0.0, 0.0), &[], goal, bear) < 1.0, "straight through it");
    assert!(passes(at(0.0, 0.0), &[at(0.0, 3000.0), at(2000.0, 3000.0)], goal, bear) > 999.0, "about it");
}

#[test]
fn a_corner_run_past_is_not_turned_back_for() {
    let (corner, next) = (at(1000.0, 0.0), at(2000.0, 0.0));
    assert!(!behind(at(800.0, 0.0), corner, next), "still ahead");
    assert!(behind(at(950.0, 0.0), corner, next), "reached");
    assert!(behind(at(1100.0, 180.0), corner, next), "missed by a little");
    assert!(!behind(at(1100.0, 900.0), corner, next), "far off the way: it is gone back to");
}

#[test]
fn a_way_that_ends_short_is_followed_only_where_the_end_is_not_known() {
    let me = Me::default();
    let stub = Way { corners: vec![at(700.0, 0.0)], ..Way::default() };
    assert!(!leads(&me, at(30000.0, 0.0), &stub), "it ends on the same ledge");
    let short = Way { corners: vec![at(7000.0, 0.0)], ..Way::default() };
    assert!(!leads(&me, at(7900.0, 0.0), &short), "it ends at a cliff");
    assert!(leads(&me, at(30000.0, 0.0), &short), "its end is not loaded yet");
    assert!(!leads(&me, at(30000.0, 0.0), &Way { known: true, ..short.clone() }), "it is, and no way leads there");
    assert!(leads(&me, at(3000.0, 0.0), &Way { whole: true, ..short }));
    assert!(!leads(&me, at(30000.0, 0.0), &Way::default()));
}

#[test]
fn a_hop_goes_down_rather_than_up_and_never_too_deep() {
    let to = |x: f64, z: f64| dear(Place::default(), Place { x, y: 0.0, z });
    assert!(to(1000.0, -700.0) < to(400.0, 500.0));
    assert_eq!((to(300.0, -2000.0), to(300.0, 50.0)), (None, Some(300.0)));
}

#[test]
fn it_is_told_where_to_run_and_lets_go_of_the_keys() {
    assert_eq!(steer(45.0, HOLD), [Input::Head(45.0, HOLD)]);
    assert_eq!(steer(45.0, 0), KEYS.map(Input::Release));
}

#[test]
fn the_last_steps_are_short_and_the_breath_is_kept() {
    let (mut walker, now) = (Walker::default(), Instant::now());
    let me = Me { stamina: 1.0, ..Me::default() };
    let far = walker.stride(&me, at(3000.0, 0.0), now);
    assert!(far.contains(&Input::Hold("LeftShift", HOLD)) && far.contains(&Input::Head(0.0, HOLD)));
    let near = walker.stride(&me, at(70.0, 0.0), now);
    assert!(near.contains(&Input::Head(0.0, 200)) && !near.contains(&Input::Hold("LeftShift", HOLD)), "{near:?}");
    let mut runs = |stamina: f64| walker.stride(&Me { stamina, ..Me::default() }, at(3000.0, 0.0), now).contains(&Input::Hold("LeftShift", HOLD));
    assert_eq!([runs(0.2), runs(0.6), runs(0.8), runs(0.4), runs(0.25)], [false, false, true, true, false]);
}

#[test]
fn a_climb_has_failed_that_ends_near_its_foot() {
    let at = |z: f64| Place { x: 0.0, y: 0.0, z };
    assert!(fails(at(0.0), at(20.0), at(800.0)) && fails(at(0.0), at(200.0), at(800.0)));
    assert!(!fails(at(0.0), at(700.0), at(800.0)), "up");
    assert!(!fails(at(0.0), at(500.0), at(800.0)), "on a ledge half-way up, from where it goes on");
}

#[test]
fn at_the_foot_of_a_wall_it_goes_straight_at_it_and_jumps() {
    let (now, top) = (Instant::now(), Place { x: 200.0, y: 0.0, z: 800.0 });
    let mut walker = Walker { hop: Some((top, now + HOP.1)), rises: true, ..Walker::default() };
    let me = |x: f64, y: f64| Me { at: Place { x, y, z: 0.0 }, stamina: 1.0, ..Me::default() };
    let looks = |inputs: &[Input]| inputs.iter().find_map(|i| if let Input::Look([yaw, _]) = i { Some(*yaw) } else { None });
    let jumps = |inputs: &[Input]| inputs.iter().any(|i| matches!(i, Input::Tap("SpaceBar")));
    let first = walker.stride(&me(0.0, 0.0), top, now);
    assert!(looks(&first) == Some(0.0) && !jumps(&first));
    // (Slid along the wall and past the place up there, it does not turn about it.)
    let past = walker.stride(&me(190.0, 150.0), top, now + FOOT.2 + Duration::from_millis(50));
    assert!(looks(&past) == Some(0.0) && jumps(&past), "{past:?}");
    assert!(!past.iter().any(|i| matches!(i, Input::Hold("LeftShift", _))), "at a walk");
    let off = walker.stride(&me(-900.0, 0.0), top, now + FOOT.2 * 2);
    assert!(off.iter().any(|i| matches!(i, Input::Hold("LeftShift", _))), "further off it runs");
}

#[test]
fn it_feels_for_a_way_to_a_place_along_its_own() {
    let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
    let way = [at(1000.0, 0.0), at(1000.0, 2000.0)];
    assert_eq!(along(at(0.0, 0.0), &way, at(-5000.0, 2000.0), 1400.0), at(1000.0, 400.0), "round the corner");
    assert_eq!(along(at(0.0, 0.0), &[], at(300.0, 0.0), 1400.0), at(300.0, 0.0), "no further than the goal");
}

#[test]
fn what_it_has_passed_of_its_way_is_behind_it() {
    let leg = |x: f64, how: How| Leg { at: Place { x, y: 0.0, z: 0.0 }, how };
    let legs: Vec<Leg> = (0..6).map(|i| leg(f64::from(i) * 400.0, How::Walk)).chain([leg(2400.0, How::Climb)]).collect();
    let at = |x: f64, y: f64| Place { x, y, z: 0.0 };
    assert_eq!(passed(at(810.0, 100.0), &legs), Some(3), "right at the third");
    assert_eq!(passed(at(900.0, 600.0), &legs), Some(2), "six metres beside the third: those before it are behind it");
    assert_eq!(passed(at(1000.0, 690.0), &legs), Some(2), "the third or the one after it");
    assert_eq!(passed(at(2200.0, 500.0), &legs), Some(5), "the foot of the wall comes yet");
    assert_eq!((passed(at(800.0, 1500.0), &legs), passed(at(800.0, 9000.0), &legs)), (Some(2), None), "well off it, and off it altogether");
}

#[test]
fn it_stays_on_its_way_about_something_when_the_other_side_is_as_far() {
    let goal = at(2000.0, 0.0);
    let (left, right) = ([at(1000.0, 600.0), goal], [at(1000.0, -500.0), goal]);
    assert!(stays(at(300.0, 200.0), &left, &right, goal), "a little shorter is no reason to turn round");
    assert!(!stays(at(0.0, 0.0), &[at(1000.0, 3000.0), goal], &right, goal), "much shorter is");
    assert!(!stays(at(0.0, 0.0), &left, &[at(1000.0, 0.0), at(3000.0, 0.0)], at(3000.0, 0.0)), "it leads elsewhere");
    assert!(!stays(at(0.0, 0.0), &[], &right, goal), "it is on none");
}

#[test]
fn it_looks_where_it_goes_while_the_way_winds() {
    let way = |corners: &[(f64, f64)]| corners.iter().map(|(x, y)| at(*x, *y)).collect::<Vec<_>>();
    let winds = |corners: &[(f64, f64)]| Walker { way: way(corners), ..Walker::default() }.winds(at(0.0, 0.0));
    assert!(winds(&[(200.0, 0.0), (200.0, 900.0)]), "a corner two metres on");
    assert!(!winds(&[(2000.0, 0.0), (2000.0, 900.0)]), "one that is a good way off");
    assert!(!winds(&[(300.0, 0.0), (2000.0, 100.0)]) && !winds(&[]), "about straight on");
}
