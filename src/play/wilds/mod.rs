//! Where the wild Pals live: what the game's spawners bring out about the character, as the map in the Paldeck shows it, so
//! that a kind that is wanted is looked for where it is to be found. And the areas of the world, which count as found once
//! the character has been there.

pub mod chiefs;
pub mod lairs;
pub mod prizes;

use serde_json::{json, Value};

use super::senses::{Me, Other, PREDATOR};
use super::walk::land;
use crate::base::JsonExt;
use crate::bridge::model::{reference, Place};
use crate::bridge::{Ask, Bridge, BridgeError};

/// The class of the spawners.
const SPAWNER: &str = "BP_PalSpawner_Standard_C";
/// What the game calls a spawner of ordinary Pals, and the time of day when only some of them are out.
const COMMON: (&str, &str) = ("Common", "Night");
/// From which hour on a long walk ends in the night (an hour is a good minute, and it is night from ten).
const EVENING: i64 = 19;
/// How much further a spawner may be for each time it brings out something else instead.
const ODDS: f64 = 2500.0;
/// How many metres on the ground one metre up or down counts for.
const STEEP: f64 = 3.0;
/// How rare a kind may be at a spawner to be looked for there, and how far off.
const RARE: (f64, f64) = (0.03, 90_000.0);

/// What turning right round to a place counts for, in centimetres of way.
const BEHIND: f64 = 8000.0;
/// How near a spawner its Pals are there, if it has brought any out; and how far off the game tells of Pals at all.
pub const SEEN: (f64, f64) = (9000.0, 16_000.0);
/// The class of what notices that the character has come to an area.
const AREA: &str = "BP_PalRegionTriggerBox_C";
/// The areas that can be walked to, by what their names begin with, and the level it takes to live through a visit; and
/// what the names have in them of those that are under the ground.
const LANDS: [(&str, i64); 9] =
    [("Grass_", 1), ("Tower_Grass", 1), ("PvPIsland_", 8), ("SmallIsland", 10), ("New_SmallIsland", 10), ("Forest_", 12), ("Desert_", 25), ("Volcano_", 32), ("Frost_", 32)];
/// See [`LANDS`].
const UNDER: [&str; 2] = ["Cave", "Dungeon"];
/// How many of the areas it looks for ground in, the nearest, and how many places each way.
const TRIED: (usize, i32) = (4, 6);

/// How far towards its edge a place in an area may be to be well inside.
const INSIDE: f64 = 0.85;

/// An area of the world: a box that stands turned about.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Area {
    /// its name
    pub name: String,
    /// its middle
    pub at: Place,
    /// how far it reaches from there, along itself and across
    pub half: (f64, f64),
    /// how far it is turned, in degrees
    pub yaw: f64,
}

impl Area {
    /// The place in it so far along and across from its middle, at the height of `z`.
    fn place(&self, along: f64, across: f64, z: f64) -> Place {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        Place { x: self.at.x + along * cos - across * sin, y: self.at.y + along * sin + across * cos, z }
    }

    /// The place well inside it nearest to `to`.
    fn nearest(&self, to: Place) -> Place {
        let (sin, cos) = self.yaw.to_radians().sin_cos();
        let (x, y) = (to.x - self.at.x, to.y - self.at.y);
        let within = |far: f64, half: f64| far.clamp(-half * INSIDE, half * INSIDE);
        self.place(within(x * cos + y * sin, self.half.0), within(y * cos - x * sin, self.half.1), to.z)
    }
}

/// Whether a character of this level can go to an area.
fn open(name: &str, level: i64) -> bool {
    !UNDER.iter().any(|part| name.contains(part)) && LANDS.iter().any(|(begin, least)| name.starts_with(begin) && level >= *least)
}

/// The nearest area that is not among those `found` nor `aside`, and dry ground in it, as near as there is any.
pub fn area(bridge: &Bridge, me: &Me, found: impl Fn(&str) -> bool) -> Result<Option<(String, Place)>, BridgeError> {
    let all = bridge.find(AREA, &["AreaName.Key", "Box", "Box.BoxExtent"], None)?;
    let all = all.iter().filter(|t| open(t.value(0).s(), me.level) && !found(t.value(0).s()));
    let all: Vec<_> = all.filter_map(|t| Some((reference(t.value(1))?, t.value(0).s(), t.value(2)))).collect();
    let told = bridge.ask(&all.iter().flat_map(|(id, ..)| ["K2_GetComponentLocation", "K2_GetComponentRotation"].map(|what| Ask::call(id, what, Value::Null))).collect::<Vec<_>>())?;
    let read = |(_, name, half): &(String, &str, &Value), v: &[Value]| {
        Some(Area { name: name.to_string(), at: Place::read(&v[0]["return"])?, half: (half["X"].float(), half["Y"].float()), yaw: v[1]["return"]["Yaw"].float() })
    };
    let mut areas: Vec<Area> = all.iter().zip(told.chunks(2)).filter_map(|(one, v)| read(one, v)).collect();
    let far = |place: Place| me.at.flat(place);
    areas.sort_by(|a, b| far(a.nearest(me.at)).total_cmp(&far(b.nearest(me.at))));
    let mut best: Option<(String, Place)> = None;
    for area in areas.into_iter().take(TRIED.0) {
        let share = |i: i32| f64::from(i) / f64::from(TRIED.1) * INSIDE;
        let about = (-TRIED.1..=TRIED.1).flat_map(|x| (-TRIED.1..=TRIED.1).map(move |y| (x, y)));
        let places: Vec<Place> = about.map(|(x, y)| area.place(share(x) * area.half.0, share(y) * area.half.1, me.at.z)).chain([area.nearest(me.at)]).collect();
        let dry = land::dry(bridge, &me.body, &places)?;
        let near = dry.into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b)));
        if let Some(at) = near.filter(|at| best.as_ref().is_none_or(|(_, other)| far(*at) < far(*other))) {
            best = Some((area.name, at));
        }
    }
    Ok(best)
}

/// A kind of Pal that is brought out somewhere.
#[derive(Debug, Clone, PartialEq)]
pub struct Dweller {
    /// its kind
    pub kind: String,
    /// its level, in the middle
    pub level: f64,
    /// how often it is that one, of 1
    pub share: f64,
}

/// The nearest of the Pals `afar` of a kind that is `wanted`, by the way there and up.
pub fn sighted(afar: &[Other], at: Place, wanted: impl Fn(&str) -> bool) -> Option<&Other> {
    let far = |pal: &Other| at.flat(pal.at) + (at.z - pal.at.z).abs() * STEEP;
    afar.iter().filter(|pal| wanted(&pal.kind)).min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// A place where wild Pals are brought out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Haunt {
    /// where it is
    pub at: Place,
    /// who lives there
    pub kinds: Vec<Dweller>,
}

impl Haunt {
    /// What it is called when it is left aside.
    pub fn name(&self) -> String {
        name(self.at)
    }
}

/// What a haunt at a place is called.
pub fn name(at: Place) -> String {
    format!("haunt {:.0} {:.0}", at.x, at.y)
}

/// Who is brought out at this time of day, as the game tells of a spawner.
fn dwellers(groups: &Value, night: bool) -> Vec<Dweller> {
    let now = |group: &&Value| night || group["OnlyTime"].s() != COMMON.1;
    let weight = |group: &Value| group["Weight"].float();
    let all: f64 = groups.list().iter().filter(now).map(weight).sum();
    let each = groups.list().iter().filter(now).flat_map(|group| group["PalList"].list().iter().map(move |pal| (group, pal)));
    each.map(|(group, pal)| Dweller { kind: pal["PalId"]["Key"].s().to_string(), level: (pal["Level"].float() + pal["Level_Max"].float()) / 2.0, share: weight(group) / all.max(1.0) })
        // (Nobody is looked for who cannot be caught.)
        .filter(|one| !matches!(one.kind.as_str(), "" | "None" | "RowName") && !one.kind.starts_with(PREDATOR))
        .collect()
}

/// Whether it is night in the world.
pub fn is_night(bridge: &Bridge) -> Result<bool, BridgeError> {
    Ok(bridge.call("first:PalTimeManager", "GetCurrentDayTimeType", Value::Null)?["return"].s() == COMMON.1)
}

/// Whether it is night in the world, or will be by the time it gets anywhere.
pub fn gets_dark(bridge: &Bridge) -> Result<bool, BridgeError> {
    Ok(is_night(bridge)? || bridge.call("first:PalTimeManager", "GetCurrentPalWorldTime_Hour", Value::Null)?["return"].int() >= EVENING)
}

/// Where wild Pals live, as far about the character as the game knows at present.
pub fn haunts(bridge: &Bridge, me: &Me) -> Result<Vec<Haunt>, BridgeError> {
    let night = is_night(bridge)?;
    let spawners = bridge.find(SPAWNER, &["RootComponent.RelativeLocation", "SpawnerType"], None)?;
    let common: Vec<_> = spawners.iter().filter(|s| s.value(1).s() == COMMON.0).filter_map(|s| Some((&s.id, Place::read(s.value(0))?))).collect();
    let told = bridge.ask(&common.iter().map(|(id, _)| Ask::call(id, "GetSpawnGroupList", json!({ "WorldContextObject": me.body }))).collect::<Vec<_>>())?;
    Ok(common.iter().zip(told).map(|((_, at), v)| Haunt { at: *at, kinds: dwellers(&v["return"], night) }).filter(|haunt| !haunt.kinds.is_empty()).collect())
}

/// Whether wild Pals live at a place, as far as can be told without having been there.
pub fn lives(haunts: &[Haunt], at: Place, place: Place) -> bool {
    at.flat(place) >= SEEN.0 && haunts.iter().any(|haunt| haunt.at == place)
}

/// What turning round for a place counts for, as centimetres of way: most for one right behind.
fn behind(at: Place, faces: f64, place: Place) -> f64 {
    BEHIND * (1.0 - (at.yaw(place) - faces).to_radians().cos()) / 2.0
}

/// The places near enough to `at` for all who are there to be [`SEEN`]: nobody is looked for there again for a while.
pub fn overlooks(haunts: &[Haunt], at: Place) -> impl Iterator<Item = String> + '_ {
    haunts.iter().filter(move |haunt| at.flat(haunt.at) < SEEN.0).map(Haunt::name)
}

/// Where best to look for one of the kinds that are `wanted`, and for which, from `at`: near, where they are common, and rather
/// ahead of where it `faces` than behind it. Not for any above the level `most`, nor where it is `aside`, nor so near that they
/// would be [`SEEN`] if they were there.
pub fn seek(haunts: &[Haunt], (at, faces): (Place, f64), most: f64, wanted: impl Fn(&str) -> bool, aside: impl Fn(&str) -> bool) -> Option<(String, Place)> {
    let found = haunts.iter().filter(|haunt| (SEEN.0..RARE.1).contains(&at.flat(haunt.at))).filter_map(|haunt| {
        let those: Vec<&Dweller> = haunt.kinds.iter().filter(|one| one.level <= most && wanted(&one.kind)).collect();
        let share: f64 = those.iter().map(|one| one.share).sum();
        let first = those.into_iter().max_by(|a, b| a.share.total_cmp(&b.share))?;
        (share >= RARE.0 && !aside(&haunt.name())).then(|| (at.flat(haunt.at) + (at.z - haunt.at.z).abs() * STEEP + ODDS / share + behind(at, faces, haunt.at), first.kind.clone(), haunt.at))
    });
    found.min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, kind, at)| (kind, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group of a spawner.
    fn group(kind: &str, level: i64, weight: i64, time: &str) -> Value {
        json!({"Weight": weight, "OnlyTime": time, "PalList": [{"PalId": {"Key": kind}, "Level": level, "Level_Max": level + 2}]})
    }

    #[test]
    fn who_lives_where_is_read_off_the_spawners() {
        let all = json!([group("Kitsunebi", 5, 30, "Undefined"), group("None", 1, 10, "Undefined"), group("NightFox", 5, 60, "Night")]);
        assert_eq!(dwellers(&all, false), [Dweller { kind: "Kitsunebi".into(), level: 6.0, share: 0.75 }]);
        assert_eq!(dwellers(&all, true).len(), 2);
    }

    #[test]
    fn an_area_is_entered_where_it_is_nearest_when_it_can_be_walked_to() {
        let area = Area { name: "Grass_5".into(), at: Place { x: 1000.0, y: 0.0, z: 0.0 }, half: (100.0, 100.0), yaw: 0.0 };
        assert_eq!(area.nearest(Place { x: 0.0, y: 50.0, z: 7.0 }), Place { x: 915.0, y: 50.0, z: 7.0 });
        let turned = Area { half: (400.0, 100.0), yaw: 90.0, ..area };
        let near = turned.nearest(Place { x: 0.0, y: 300.0, z: 7.0 });
        assert!(near.far(Place { x: 915.0, y: 300.0, z: 7.0 }) < 0.01, "{near:?}");
        assert!(open("Grass_5", 1) && open("Tower_Grass", 1) && !open("Grass_FixedDungeon_001", 50) && !open("Volcano_2", 9) && !open("Skyisland04", 50));
    }

    #[test]
    fn a_kind_is_looked_for_where_it_is_near_and_common() {
        let haunt = |x: f64, kind: &str, level: f64, share: f64| Haunt { at: Place { x, y: 0.0, z: 0.0 }, kinds: vec![Dweller { kind: kind.into(), level, share }] };
        let all = [haunt(19000.0, "Cat", 3.0, 0.5), haunt(18000.0, "Cat", 3.0, 0.04), haunt(11000.0, "Dog", 30.0, 1.0), haunt(1000.0, "Cat", 3.0, 1.0), haunt(30000.0, "Fox", 5.0, 1.0)];
        let found = |wanted: &str, aside: &str| seek(&all, (Place::default(), 0.0), 9.0, |kind| wanted.is_empty() || kind == wanted, |name| name == aside).map(|(kind, at)| (kind, at.x));
        assert_eq!(found("Cat", ""), Some(("Cat".into(), 19000.0)), "a little further, but far more likely; and none is to be seen close by");
        assert_eq!(found("", "haunt 19000 0"), Some(("Fox".into(), 30000.0)), "the other is as good as not there");
        assert_eq!((found("Dog", ""), found("Bird", "")), (None, None), "too strong, or nowhere");
    }

    #[test]
    fn it_looks_ahead_of_it_first_and_not_again_where_it_was() {
        let haunt = |x: f64| Haunt { at: Place { x, y: 0.0, z: 0.0 }, kinds: vec![Dweller { kind: "Boar".into(), level: 3.0, share: 0.5 }] };
        let all = [haunt(-9500.0), haunt(13_000.0), haunt(5000.0)];
        let to = |faces: f64| seek(&all, (Place::default(), faces), 9.0, |_| true, |_| false).map(|(_, at)| at.x);
        assert_eq!((to(0.0), to(180.0)), (Some(13_000.0), Some(-9500.0)));
        assert_eq!(overlooks(&all, Place::default()).collect::<Vec<_>>(), ["haunt 5000 0"]);
    }
}
