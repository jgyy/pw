//! The game's missions: what the ones under way ask for, read off their parts (each part is of a kind the game knows, a
//! number of buildings, a thing to craft, a Pal to catch, and says how much of it is done). They are only read here: a
//! mission is done by doing what it asks for, and the game notices by itself.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::{chiefs::BOSS, GEAR, PALBOX};
use crate::base::{named, JsonExt};
use crate::bridge::model::{reference, Place, Thing};
use crate::bridge::{Ask, Bridge, BridgeError};

/// What a part of a mission asks for, as far as the character knows how to go about it.
#[derive(Debug, Clone, PartialEq)]
pub enum Task {
    /// unlock a statue to travel by
    Statue,
    /// put up so many more of a building
    Build(&'static str, i64),
    /// make so many more of an item
    Craft(&'static str, i64),
    /// have so many of some items
    Have(Vec<(&'static str, i64)>),
    /// pick up so many more of an item, however many there are in the pack
    Pick(&'static str, i64),
    /// learn a technology
    Learn(&'static str),
    /// catch a Pal, of one kind or of any
    Catch(Option<&'static str>),
    /// have a Pal work at the camp
    Man,
    /// eat something
    Eat,
    /// open the survival guide
    Guide,
    /// open a glider in the air
    Glide,
    /// go somewhere, and talk to who is there
    Go(Place),
    /// go to somebody who may have something to be done, or a reward to give
    Meet(Place),
    /// give a Pal of one of these kinds to somebody
    Give(Vec<&'static str>, Place),
    /// talk to somebody while a Pal of one of these kinds is out
    Show(Vec<&'static str>, Place),
    /// talk to somebody while a Pal that has one of these passive skills is out
    Bring(Vec<&'static str>, Place),
    /// go into the tower of a boss of this level
    Tower(Place, i64),
    /// beat bosses out in the land
    Bosses,
    /// something else
    Other,
}

impl Task {
    /// The kinds of Pals of which somebody asks to be given one, or shown one; or the passive skills of one they ask to be shown.
    pub fn asks(&self) -> &[&'static str] {
        match self {
            Self::Give(kinds, _) | Self::Show(kinds, _) | Self::Bring(kinds, _) => kinds,
            _ => &[],
        }
    }

    /// Where it has to be done, when that is one place.
    pub fn place(&self) -> Option<Place> {
        match self {
            Self::Go(at) | Self::Meet(at) | Self::Give(_, at) | Self::Show(_, at) | Self::Bring(_, at) | Self::Tower(at, _) => Some(*at),
            _ => None,
        }
    }
}

/// How many places are kept free among the Pals that go with the character, for those that people ask for. (A passive skill is none to
/// go out and look for: one that has it takes another's place when it is there.)
pub fn asked(missions: &[Mission]) -> i64 {
    const MOST: usize = 1;
    missions.iter().filter(|m| !m.task.asks().is_empty() && !matches!(m.task, Task::Bring(..))).count().min(MOST) as i64
}

/// A mission under way.
#[derive(Debug, Clone, PartialEq)]
pub struct Mission {
    /// the mission, by the game's name for it (`Main_UnlockFastTravel`)
    pub id: &'static str,
    /// what it asks for, in the game's words
    pub what: String,
    /// what is to be done for it
    pub task: Task,
}

/// What is read of a part of a mission; each kind has some of these.
const ASKED: [&str; 28] = [
    "RequireUnlockCount",
    "RequireBuildObjectName",
    "RequireBuildCount",
    "NowBuildCount",
    "DetectItemName",
    "RequireCount",
    "NowCraftNumCount",
    "NowPickupCount",
    "RequireItemMap",
    "RequireTechnologyName",
    "DetectPalName",
    "CountPalName",
    "NowCaptureCount",
    "RequireWorkerCount",
    "NowMealCount",
    "TargetUniqueNPCIds",
    "bHideFromUI",
    "CanCompleteFlag",
    "RequirePassiveIdArray_OR",
    "RequireWorkSuitabilityArray_OR",
    "requireNum",
    "RequirePalIdArray_OR",
    "RequiredItem",
    "TargetPalId",
    "CountPalId",
    "CurrentCount",
    "RequireCampCount",
    "NowBaseCampCount",
];
/// Who can do a kind of work, by the game's name for it: those that are easiest to spare first.
const SUITED: [(&str, &[&str]); 1] = [("Watering", &["Ganesha", "Penguin", "KendoFrog"])];
/// The parts that want something worn and say so only by their kind, and what is made for each: the game puts it on by itself.
const DRESS: [(&str, &str); 2] = [("BP_PalQuestBlock_EquipArmor", "ClothArmor"), ("BP_PalQuestBlock_CraftShield", "Shield_01")];
/// The part that wants a glider worn and opened.
const GLIDES: &str = "BP_PalQuestBlock_TutorialGlider";
/// How the names of missions begin that the game keeps to itself.
const HIDDEN: &str = "Hidden_";

/// The name in a row's handle, unless there is none.
fn key(v: &Value) -> Option<&'static str> {
    Some(v["Key"].s()).filter(|name| !name.is_empty() && *name != "None").map(named)
}

/// Whether a part of a mission is done: the game goes on listing it until all of the mission's parts are.
fn done(t: &Thing) -> bool {
    let enough = |now: &[usize], need: usize| now.iter().any(|i| !t.value(*i).is_null()) && now.iter().map(|i| t.value(*i).int()).sum::<i64>() >= t.value(need).int().max(1);
    t.value(17).flag() || enough(&[3], 2) || enough(&[6, 7, 12, 25], 5) || enough(&[27], 26)
}

/// What a part of a mission asks for; `guide` when it is the one that wants the survival guide opened, `place` where the
/// map marks it.
fn task(t: &Thing, guide: bool, place: Option<Place>) -> Task {
    let (need, there) = (t.value(5).int().max(1), |i: usize| !t.value(i).is_null());
    if guide {
        return Task::Guide;
    }
    if there(0) {
        return Task::Statue;
    }
    // (A base is there as soon as its Palbox is.)
    if there(26) {
        return Task::Build(PALBOX, 1);
    }
    if let Some(what) = key(t.value(1)) {
        return Task::Build(what, (t.value(2).int().max(1) - t.value(3).int()).max(1));
    }
    if let Some(what) = key(t.value(4)) {
        let left = (need - t.value(6).int() - t.value(7).int()).max(1);
        return if there(6) { Task::Craft(what, left) } else { Task::Pick(what, left) };
    }
    let items: Vec<(&'static str, i64)> = t.value(8).list().iter().filter_map(|pair| Some((key(&pair[0])?, pair[1].int()))).collect();
    if !items.is_empty() {
        return Task::Have(items);
    }
    // (A tool or a weapon to have, by itself.)
    if let Some(what) = key(t.value(22)) {
        return Task::Have(vec![(what, 1)]);
    }
    if let Some((_, what)) = DRESS.iter().find(|(part, _)| t.class.starts_with(part)) {
        return Task::Have(vec![(what, 1)]);
    }
    if t.class.starts_with(GLIDES) {
        return Task::Glide;
    }
    if let Some(what) = key(t.value(9)) {
        return Task::Learn(what);
    }
    if there(12) {
        return Task::Catch(key(t.value(10)).or(key(t.value(11))));
    }
    // (Some to be beaten, or what they drop to be got: one that is caught counts for the one, and gives the other.)
    if let Some(kind) = [23, 24].iter().flat_map(|i| t.value(*i).list()).find_map(key) {
        return Task::Catch(Some(kind));
    }
    if there(13) {
        return Task::Man;
    }
    if there(14) {
        return Task::Eat;
    }
    let named: Vec<&'static str> = t.value(21).list().iter().filter_map(key).collect();
    let suited = || t.value(19).list().iter().find_map(|work| SUITED.iter().find(|(name, _)| *name == work.s())).map(|(_, kinds)| kinds.to_vec());
    if let (true, Some(kinds), Some(place)) = (there(20), Some(named.clone()).filter(|kinds| !kinds.is_empty()).or_else(suited), place) {
        return Task::Give(kinds, place);
    }
    if let (false, Some(place)) = (named.is_empty(), place) {
        return Task::Show(named, place);
    }
    let skills: Vec<&'static str> = t.value(18).list().iter().filter_map(key).collect();
    if let (false, Some(place)) = (skills.is_empty(), place) {
        return Task::Bring(skills, place);
    }
    // (Somebody wants to be shown a Pal that can do something rare: there is no use in going there without one.)
    if !t.value(18).list().is_empty() || !t.value(19).list().is_empty() || !named.is_empty() {
        return Task::Other;
    }
    place.map_or(Task::Other, Task::Go)
}

/// How the missions are called where somebody wants to be shown a Pal that only their text names.
const SHOWN: &str = "Sub_PalDisplay";
/// The table of the names of the Pals, what its rows' names begin with, and its column.
const NAMES: (&str, &str, &str) = ("DT_PalNameText_Common", "PAL_NAME_", "TextData");

/// What each kind of Pal is called on screen.
pub fn names(bridge: &Bridge) -> Result<Vec<(String, &'static str)>, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let Some(table) = tables.iter().find(|t| t.name == NAMES.0).map(|t| t.id.clone()) else { return Ok(Vec::new()) };
    let ask = |function: &str, args: Value| Ask::call("default:DataTableFunctionLibrary", function, args);
    let asks = [ask("GetDataTableRowNames", json!({ "Table": table })), ask("GetDataTableColumnAsString", json!({ "DataTable": table, "PropertyName": NAMES.2 }))];
    let told = bridge.ask(&asks)?;
    let (rows, texts) = (told[0]["OutRowNames"].list(), told[1]["return"].list());
    // (`NSLOCTEXT("table", "key", "Lifmunk")`: the last thing in quotes.)
    let name = |text: &str| text.rsplit('"').nth(1).filter(|name| !name.is_empty()).map(str::to_string);
    Ok(rows.iter().zip(texts).filter_map(|(row, text)| Some((name(text.s())?, named(row.s().strip_prefix(NAMES.1)?)))).collect())
}

/// The kind of the Pal that is named in a text: of several names in it the longest, for some begin with another.
fn named_in(text: &str, names: &[(String, &'static str)]) -> Option<&'static str> {
    names.iter().filter(|(name, _)| text.contains(name.as_str())).max_by_key(|(name, _)| name.len()).map(|(_, kind)| *kind)
}

/// Finds out which Pal is to be shown to somebody where only the mission's text names it. (One that was a boss is one of its kind as
/// well, though it goes by another name.)
pub fn shown(missions: &mut [Mission], names: &[(String, &'static str)]) {
    for mission in missions.iter_mut().filter(|m| m.id.starts_with(SHOWN)) {
        let Task::Go(place) = mission.task else { continue };
        mission.task = named_in(&mission.what, names).map_or(Task::Other, |kind| Task::Show(vec![kind, named(&format!("{BOSS}{kind}"))], place));
    }
}

/// What the game tells of its missions.
#[derive(Debug, Default)]
pub struct Book {
    /// those under way: a part each, the first that is not done
    pub now: Vec<Mission>,
    /// the names of those done
    pub over: Vec<String>,
    /// where the map marks one, by its name
    pub marks: BTreeMap<String, Place>,
}

/// The missions, as the game lists them.
pub fn missions(bridge: &Bridge) -> Result<Book, BridgeError> {
    let asks = [
        Ask::find("PalQuestData", &["QuestId", "NowQuestBlocks"], None),
        Ask::find("PalQuestBlock", &ASKED, None),
        Ask::find("PalQuestBlock_OpenSurvivalGuide", &[], None),
        Ask::find("PalLocationPoint_QuestStatic", &["Location"], None),
        Ask::find("PalQuestManager", &["CompletedQuestNames"], None),
        Ask::find("PalBossTower", &["RootComponent.RelativeLocation", "BossType"], None),
    ];
    let told: Vec<Vec<Thing>> = bridge.ask(&asks)?.iter().map(crate::bridge::model::things).collect();
    let [quests, parts, guides, marks, books, towers] = told.as_slice() else { return Ok(Default::default()) };
    let of = bridge.ask(&marks.iter().map(|m| Ask::call(&m.id, "GetQuestId", Value::Null)).collect::<Vec<_>>())?;
    let places: BTreeMap<String, Place> = of.iter().zip(marks).filter_map(|(v, m)| Some((v["return"].s().to_string(), Place::read(m.value(0))?))).collect();
    // (One that is done stays in the list for a few seconds.)
    let over: Vec<String> = books.iter().flat_map(|book| book.value(0).list()).map(|name| name.s().to_string()).collect();
    let open = quests.iter().filter(|q| !q.value(0).s().starts_with(HIDDEN) && !q.value(0).s().is_empty() && !over.iter().any(|id| id == q.value(0).s()));
    let found: Vec<(&str, &Thing)> = open
        .filter_map(|q| {
            let part = q.value(1).list().iter().filter_map(reference).find_map(|id| parts.iter().find(|p| p.id == id && !p.value(16).flag() && !done(p)))?;
            Some((q.value(0).s(), part))
        })
        .collect();
    let words = bridge.ask(&found.iter().map(|(_, part)| Ask::call(&part.id, "GetDescriptionText", Value::Null)).collect::<Vec<_>>())?;
    let read = |((id, part), words): (&(&str, &Thing), Value)| Mission {
        id: named(id),
        what: words["OutText"].s().replace(['\r', '\n'], " "),
        task: task(part, guides.iter().any(|g| g.id == part.id), places.get(*id).copied()),
    };
    let mut all: Vec<Mission> = found.iter().zip(words).map(read).collect();
    for mission in &mut all {
        let Task::Go(place) = mission.task else { continue };
        if let Some(tower) = towers.iter().find(|t| Place::read(t.value(0)).is_some_and(|at| at.flat(place) < AT_TOWER)) {
            mission.task = Task::Tower(place, boss_level(bridge, tower.value(1))?);
        }
    }
    Ok(Book { now: all, over, marks: places })
}

/// How near the door of a tower a mission's mark is that leads into it. (Its boss stands 12 m from it once it is beaten, to be talked to.)
const AT_TOWER: f64 = 500.0;

/// The level of the boss of a tower, on the lowest difficulty.
fn boss_level(bridge: &Bridge, boss: &Value) -> Result<i64, BridgeError> {
    let told = bridge.call("first:PalBossBattleManager", "GetStaticInfo", serde_json::json!({ "BossType": boss }))?;
    Ok(told["return"]["DifficultyParameter"].list().iter().map(|one| one[1]["Level"].int()).filter(|level| *level > 0).min().unwrap_or(i64::MAX / 2))
}

/// The game's table of where its missions lead, and how the names of the people's own begin.
const MARKS: (&str, &str) = ("DT_PalQuestLocationData", "Sub_");
/// How the names of marks end that are not the place of somebody who has something to be done.
const ELSEWHERE: [&str; 5] = ["_Target", "_Return", "_KillEnemy", "_Guide", "Area"];

/// Somebody who has something to be done, or a reward to give.
#[derive(Debug, Clone, PartialEq)]
pub struct Giver {
    /// the mission they give, or what the game's table calls them
    pub id: &'static str,
    /// where they are
    pub at: Place,
}

/// Reads a place as the engine writes a vector down: `(X=1.0,Y=2.0,Z=3.0)`.
pub fn written(text: &str) -> Option<Place> {
    let of = |axis: &str| text.split(['(', ',', ')']).find_map(|part| part.trim().strip_prefix(axis)?.strip_prefix('=')?.parse::<f64>().ok());
    Some(Place { x: of("X")?, y: of("Y")?, z: of("Z")? })
}

/// The people who have something to be done, anywhere in the world.
pub fn givers(bridge: &Bridge) -> Result<Vec<Giver>, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let Some(table) = tables.iter().find(|t| t.name == MARKS.0) else { return Ok(Vec::new()) };
    let ask = |function: &str, args: Value| Ask::call("default:DataTableFunctionLibrary", function, args);
    let told = bridge
        .ask(&[ask("GetDataTableRowNames", serde_json::json!({ "Table": table.id })), ask("GetDataTableColumnAsString", serde_json::json!({ "DataTable": table.id, "PropertyName": "Position" }))])?;
    let rows = told[0]["OutRowNames"].list().iter().zip(told[1]["return"].list());
    let gives = |name: &str| name.starts_with(MARKS.1) && !ELSEWHERE.iter().any(|end| name.ends_with(end));
    Ok(rows.filter(|(name, _)| gives(name.s())).filter_map(|(name, at)| Some(Giver { id: named(name.s()), at: written(at.s())? })).collect())
}

/// The technology of the bench for what Pals wear.
const GEARED: &str = "Product_WorkBench_SkillUnlock";

/// What the missions have made and built, and whether it is built (for looking up what it costs).
pub fn things(missions: &[Mission]) -> Vec<(&'static str, bool)> {
    let of = |task: &Task| match task {
        Task::Build(what, _) => vec![(*what, true)],
        Task::Craft(what, _) => vec![(*what, false)],
        Task::Pick(what, _) => vec![(*what, false)],
        Task::Have(items) => items.iter().map(|(what, _)| (*what, false)).collect(),
        _ => Vec::new(),
    };
    let all: Vec<_> = missions.iter().flat_map(|m| of(&m.task)).collect();
    // (What Pals wear has a bench of its own.)
    let bench = all.iter().any(|(what, _)| what.starts_with(GEAR.0)).then_some((GEAR.1, true));
    all.into_iter().chain(bench).collect()
}

/// The technologies the missions take: those they ask for, and those of what they have made.
pub fn learns(missions: &[Mission]) -> Vec<&'static str> {
    let asked = missions.iter().filter_map(|m| if let Task::Learn(what) = m.task { Some(what) } else { None });
    let gear: Vec<&'static str> = things(missions).into_iter().map(|(what, _)| what).filter(|what| what.starts_with(GEAR.0)).collect();
    let bench = (!gear.is_empty()).then_some(GEARED);
    asked.chain(gear).chain(bench).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part of a mission with these of the values in [`ASKED`].
    fn part(values: &[(usize, Value)]) -> Thing {
        let mut get = vec![Value::Null; ASKED.len()];
        values.iter().for_each(|(i, v)| get[*i] = v.clone());
        crate::bridge::model::things(&json!([{"ref": "1.1.1", "class": "BP_X_C", "get": get}])).remove(0)
    }

    #[test]
    fn what_a_mission_asks_for_is_read_off_its_kind() {
        let read = |values: &[(usize, Value)]| task(&part(values), false, None);
        assert_eq!(read(&[(0, json!(1))]), Task::Statue);
        assert_eq!(read(&[(1, json!({"Key": "HatchingPalEgg"})), (2, json!(2)), (3, json!(1))]), Task::Build("HatchingPalEgg", 1));
        assert_eq!(read(&[(4, json!({"Key": "PalSphere"})), (5, json!(5)), (6, json!(2))]), Task::Craft("PalSphere", 3));
        assert_eq!(read(&[(4, json!({"Key": "Wood"})), (5, json!(5)), (7, json!(1))]), Task::Pick("Wood", 4));
        assert_eq!(read(&[(8, json!([[{"Key": "Wood"}, 10], [{"Key": "None"}, 1]]))]), Task::Have(vec![("Wood", 10)]));
        assert_eq!(read(&[(9, json!({"Key": "PalBox"}))]), Task::Learn("PalBox"));
        assert_eq!(read(&[(22, json!({"Key": "Pickaxe_Tier_00"}))]), Task::Have(vec![("Pickaxe_Tier_00", 1)]), "as Main_CraftTools asks for it");
        assert_eq!(read(&[(5, json!(3)), (24, json!([{"Key": "Garm"}])), (25, json!(1))]), Task::Catch(Some("Garm")), "three of them to be beaten");
        assert_eq!(read(&[(26, json!(1)), (27, json!(0))]), Task::Build(PALBOX, 1), "as Main_WorkPal begins");
        assert!(done(&part(&[(26, json!(1)), (27, json!(1))])) && !done(&part(&[(26, json!(1)), (27, json!(0))])));
        assert_eq!(read(&[(23, json!([{"Key": "Garm"}]))]), Task::Catch(Some("Garm")), "what they drop");
        assert_eq!(read(&[(5, json!(1)), (10, json!({"Key": "SheepBall"})), (12, json!(0))]), Task::Catch(Some("SheepBall")));
        assert_eq!(read(&[(5, json!(30)), (11, json!({"Key": "None"})), (12, json!(3))]), Task::Catch(None));
        assert_eq!(read(&[]), Task::Other);
    }

    #[test]
    fn a_part_that_is_done_is_passed_over() {
        let is = |values: &[(usize, Value)]| done(&part(values));
        assert!(is(&[(5, json!(1)), (7, json!(1))]) && !is(&[(5, json!(5)), (7, json!(1))]) && !is(&[(5, json!(1)), (6, json!(0))]));
        assert!(is(&[(2, json!(2)), (3, json!(2))]) && !is(&[(2, json!(1)), (3, json!(0))]));
        assert!(is(&[(17, json!(true))]) && !is(&[(17, json!(false))]) && !is(&[]));
    }

    #[test]
    fn a_place_is_read_as_the_engine_writes_it() {
        assert_eq!(written("(X=-341803.5,Y=194395.000000,Z=-704.0)"), Some(Place { x: -341803.5, y: 194395.0, z: -704.0 }));
        assert_eq!(written("(Pitch=1.0)"), None);
    }

    #[test]
    fn a_mission_marked_on_the_map_is_gone_to() {
        let at = Place { x: 1.0, y: 2.0, z: 3.0 };
        assert_eq!(task(&part(&[]), false, Some(at)), Task::Go(at));
        let kind = |class: &str| task(&Thing { class: class.into(), ..part(&[]) }, false, None);
        assert_eq!(kind("BP_PalQuestBlock_CraftShield_C"), Task::Have(vec![("Shield_01", 1)]), "its kind is all that tells");
        assert_eq!((kind("BP_PalQuestBlock_TutorialGlider_C"), kind("BP_X_C")), (Task::Glide, Task::Other));
        assert_eq!(task(&part(&[]), true, Some(at)), Task::Guide);
        let glutton = task(&part(&[(18, json!([{"Key": "PAL_FullStomach_Up_1"}, {"Key": "PAL_FullStomach_Up_2"}]))]), false, Some(at));
        assert_eq!(glutton, Task::Bring(vec!["PAL_FullStomach_Up_1", "PAL_FullStomach_Up_2"], at), "one that can do something rare");
        assert_eq!(asked(&[Mission { id: "a", what: String::new(), task: glutton }]), 0, "no place is kept free for that");
        assert!(matches!(task(&part(&[(19, json!(["Watering"])), (20, json!(1))]), false, Some(at)), Task::Give(kinds, _) if kinds.contains(&"Penguin")));
        let tombat = part(&[(20, json!(1)), (21, json!([{"Key": "CatBat"}]))]);
        assert_eq!(task(&tombat, false, Some(at)), Task::Give(vec!["CatBat"], at), "a Pal by its name");
        assert_eq!(task(&part(&[(21, json!([{"Key": "CatBat"}]))]), false, Some(at)), Task::Show(vec!["CatBat"], at), "one that is only to be shown");
        let names = [("Kitsun", "AmaterasuWolf"), ("Kitsun Noct", "AmaterasuWolf_Dark"), ("Lifmunk", "Carbunclo")].map(|(name, kind)| (name.to_string(), kind));
        assert_eq!(named_in("Speak to the Pal Critic while Lifmunk is summoned.", &names), Some("Carbunclo"));
        assert_eq!(named_in("Speak to the Pal Critic while Kitsun Noct is summoned.", &names), Some("AmaterasuWolf_Dark"));
        assert_eq!(named_in("Speak to the Pal Critic.", &names), None);
        assert_eq!(task(&part(&[(19, json!(["Mining"])), (20, json!(1))]), false, Some(at)), Task::Other, "nobody known who can do that");
        let gear = [Mission { id: "b", what: String::new(), task: Task::Have(vec![("SkillUnlock_Kitsunebi", 1)]) }];
        assert_eq!(things(&gear), [("SkillUnlock_Kitsunebi", false), ("WorkBench_SkillUnlock", true)]);
        assert_eq!(learns(&gear), ["SkillUnlock_Kitsunebi", GEARED]);
        assert_eq!(things(&[Mission { id: "a", what: String::new(), task: Task::Craft("Shield_01", 1) }]), [("Shield_01", false)]);
    }

    #[test]
    fn one_that_was_a_boss_can_be_shown_as_well() {
        let at = Place::default();
        let mut all = [Mission { id: "Sub_PalDisplay_A_01", what: "Speak to the Pal Critic while Penking is summoned.".into(), task: Task::Go(at) }];
        shown(&mut all, &[("Pengullet".into(), "Penguin"), ("Penking".into(), "CaptainPenguin")]);
        assert_eq!(all[0].task, Task::Show(vec!["CaptainPenguin", "BOSS_CaptainPenguin"], at));
    }
}
