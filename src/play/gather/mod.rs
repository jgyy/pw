//! What lies, stands and grows about the character that it can take: things to pick up, rocks and trees to strike,
//! chests to open, effigies to touch. How one of them is got is in [`job`].

pub mod job;

use serde_json::{json, Value};

use crate::base::JsonExt;
use crate::bridge::model::{reference, Place, Thing};
use crate::bridge::{Ask, Bridge, BridgeError};
use crate::play::senses::Me;

/// How something is got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// walked up to and taken
    Take,
    /// walked up to and opened, the key held
    Open,
    /// struck until it breaks
    Strike,
}

/// Something to be had.
#[derive(Debug, Clone, PartialEq)]
pub struct Find {
    /// the thing (a tree: its mesh and its number in it)
    pub id: String,
    /// where it is
    pub at: Place,
    /// what it gives (`Wood`; for a chest or an effigy, what it is)
    pub gives: &'static str,
    /// how it is got
    pub how: How,
}

/// How far trees are looked for (there are thousands).
const TREES: f64 = 6000.0;
/// How far what the map only holds near the character is looked for; beyond it there are the things in [`AFAR`].
pub const LOADED: f64 = 40000.0;
/// The classes of what lies all over the world and is always there to be found: effigies, notes, statues, towers of gifts.
const AFAR: [&str; 2] = ["PalLevelObjectObtainable", "PalLevelObjectUnlockableFastTravelPoint"];

/// What a kind of thing gives, by a part of its class's name (the first that fits), and how it is got.
const KINDS: [(&str, &str, How); 20] = [
    ("PickupItem_Log", "Wood", How::Take),
    ("PickupItem_SmallStone", "Stone", How::Take),
    ("PickupItem_RedBerry", "Berries", How::Take),
    ("PickupItem_PalEgg", "Egg", How::Take),
    ("PickupItem_Mushroom", "Mushroom", How::Take),
    ("PickupItem_Flint", "Stone", How::Take),
    ("PickupItem_PalSphere", "PalSphere", How::Take),
    ("PickupItem_CaveMushroom", "CaveMushroom", How::Take),
    ("DropItem", "Drop", How::Take),
    ("TreasureBox", "Chest", How::Open),
    ("LevelObject_Relic", "Relic", How::Take),
    ("LevelObject_Note", "Note", How::Take),
    ("LevelObject_ItemPickupTower", "Gift", How::Take),
    ("LevelObject_TowerFastTravelPoint", "Statue", How::Take),
    // (Read off the names of what spawns each: rock, copper, coal, sulfur, quartz, paldium.)
    ("DamagableRock0017", "Pal_crystal_S", How::Strike),
    ("DamagableRock0002", "CopperOre", How::Strike),
    ("DamagableRock0009", "Stone", How::Strike),
    ("DamagableRock0010", "Stone", How::Strike),
    ("DamagableRock0011", "Stone", How::Strike),
    ("DamagableRock0012", "Stone", How::Strike),
];

/// What a thing of this class gives.
pub fn kind(class: &str) -> Option<(&'static str, How)> {
    KINDS.iter().find(|(part, ..)| class.contains(part)).map(|(_, gives, how)| (*gives, *how))
}

/// What is asked of a thing: where it is, and what tells whether it was taken already (a thing has one of these).
const ASKED: [&str; 7] = [
    "RootComponent.RelativeLocation",
    "MapObjectModel.ConcreteModel",
    "bPickedInClient",
    "bUnlocked",
    "MapObjectModel.ConcreteModel.bOpened",
    "MapObjectModel.ConcreteModel.TreasureGradeType",
    HEALTH,
];
/// How much is left of a rock. A broken one has none: its shell stands there for the next, seen by nobody.
const HEALTH: &str = "MapObjectModel.Hp.CurrentValue";

/// How long the key is held to open a chest, and how long it takes at a cage, in seconds.
const HELD: &str = "MapObjectModel.ConcreteModel.LongHoldInteractDuration";
/// See [`HELD`].
const CAGED: f64 = 3.0;

/// The chests that are locked: their grade, what they are called here, and the key each takes.
pub const LOCKED: [(&str, &str, &str); 3] = [("Grade2", "Chest2", "TreasureBoxKey01"), ("Grade4", "Chest4", "TreasureBoxKey02"), ("Grade6", "Chest6", "TreasureBoxKey03")];

/// Reads a thing the map holds, unless it was taken already (the game keeps the shell of it for the next).
fn read(t: &Thing) -> Option<Find> {
    let (gives, how) = kind(&t.class)?;
    let there = match gives {
        "Relic" | "Note" | "Gift" => !t.value(2).flag(),
        "Statue" => !t.value(3).flag(),
        // (An open chest stands there for a while yet.)
        "Chest" => reference(t.value(1)).is_some() && !t.value(4).flag(),
        _ if how == How::Strike => t.value(6).int() > 0,
        _ => reference(t.value(1)).is_some(),
    };
    let gives = LOCKED.iter().find(|(grade, ..)| t.value(5).s() == *grade).map_or(gives, |(_, locked, _)| locked);
    there.then_some(Find { id: t.id.clone(), at: Place::read(t.value(0))?, gives, how })
}

/// The class of the cages in the camps of gangs, each with a Pal in it that goes with whoever opens it.
const CAGE: &str = "PalCapturedCage";

/// The cages that are shut within `reach` of a place. (Each is a part of its camp, and tells where it is only when asked.)
fn cages(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Find>, BridgeError> {
    let all = bridge.find(CAGE, &["bIsDoorOpened", "SpawnedPalId"], None)?;
    let shut: Vec<&Thing> = all.iter().filter(|t| !t.value(0).flag() && !["", "None"].contains(&t.value(1).s())).collect();
    if shut.is_empty() {
        return Ok(Vec::new());
    }
    let told = bridge.ask(&shut.iter().map(|t| Ask::call(&t.id, "K2_GetActorLocation", Value::Null)).collect::<Vec<_>>())?;
    let cage = |(t, v): (&&Thing, &Value)| Some(Find { id: t.id.clone(), at: Place::read(&v["return"])?, gives: "Cage", how: How::Open });
    Ok(shut.iter().zip(&told).filter_map(cage).filter(|find| find.at.far(at) < reach).collect())
}

/// What is to be had within `reach` of a place, the nearest first. Trees and cages take some more questions each, and are only looked for
/// when they are among what is `wanted`, or when that is nothing in particular.
pub fn about(bridge: &Bridge, at: Place, reach: f64, wanted: &[&str]) -> Result<Vec<Find>, BridgeError> {
    let asks = |what: &str| wanted.is_empty() || wanted.contains(&what);
    let near = Some([at.x, at.y, at.z, reach]);
    if reach > LOADED {
        let all = bridge.ask(&AFAR.map(|class| Ask::find(class, &ASKED, near)))?;
        return Ok(all.iter().flat_map(crate::bridge::model::things).filter_map(|t| read(&t)).collect());
    }
    let all = bridge.ask(&[Ask::find("PalMapObject", &ASKED, near), Ask::find("PalLevelObjectActor", &ASKED, near)])?;
    let mut finds: Vec<Find> = all.iter().flat_map(crate::bridge::model::things).filter_map(|t| read(&t)).collect();
    if asks("Wood") {
        finds.extend(trees(bridge, at, reach.min(TREES))?);
    }
    if asks("Cage") {
        finds.extend(cages(bridge, at, reach)?);
    }
    finds.sort_by(|a, b| at.far(a.at).total_cmp(&at.far(b.at)));
    Ok(finds)
}

/// What stands and lies within `reach` of a place, without the trees: looked up often, on the way to something else.
pub fn beside(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Find>, BridgeError> {
    let near = Some([at.x, at.y, at.z, reach]);
    let all = bridge.ask(&[Ask::find("PalMapObject", &ASKED, near), Ask::find("PalLevelObjectActor", &ASKED, near)])?;
    let mut finds: Vec<Find> = all.iter().flat_map(crate::bridge::model::things).filter_map(|t| read(&t)).collect();
    finds.extend(cages(bridge, at, reach)?);
    Ok(finds)
}

/// The bag with what the character carried when it died, near where that was; none once it is empty.
pub fn bag(bridge: &Bridge, near: Place) -> Result<Option<Place>, BridgeError> {
    let bags = bridge.find("PalMapObject", &ASKED[..2], Some([near.x, near.y, near.z, 4000.0]))?;
    let full = bags.iter().filter(|t| t.class.contains("DeathPenaltyChest") && reference(t.value(1)).is_some());
    Ok(full.filter_map(|t| Place::read(t.value(0))).min_by(|a, b| near.far(*a).total_cmp(&near.far(*b))))
}

/// For how long the key has to be held to open something, in seconds: for most chests not at all.
pub fn holds(bridge: &Bridge, find: &Find) -> Result<f64, BridgeError> {
    match find.gives {
        "Cage" => Ok(CAGED),
        _ => bridge.get(&find.id, &[HELD]).map(|v| v[0].float_or(CAGED)),
    }
}

/// Whether a find is still there to be had.
pub fn still(bridge: &Bridge, find: &Find) -> Result<bool, BridgeError> {
    let told = match find.id.split_once('#') {
        Some((mesh, n)) => {
            bridge.call(mesh, "GetInstanceTransform", json!({ "InstanceIndex": n.parse::<i64>().unwrap_or(-1), "bWorldSpace": true })).map(|v| Place::read(&v["OutInstanceTransform"]["Translation"]))
        }
        None if find.gives == "Cage" => bridge.get(&find.id, &["bIsDoorOpened"]).map(|v| (!v[0].flag()).then_some(find.at)),
        None => {
            let (at, taken) = (bridge.get(&find.id, &[ASKED[0], HEALTH]), ["bPickedInClient", "bUnlocked"]);
            match at {
                Ok(at) if find.how == How::Strike => Ok(Place::read(&at[0]).filter(|_| at[1].int() > 0)),
                Ok(at) => {
                    let gone = match find.gives {
                        "Relic" | "Note" | "Gift" => bridge.get(&find.id, &taken[..1])?[0].flag(),
                        "Statue" => bridge.get(&find.id, &taken[1..])?[0].flag(),
                        gives if gives.starts_with("Chest") => {
                            let told = bridge.get(&find.id, &[ASKED[1], ASKED[4]])?;
                            reference(&told[0]).is_none() || told[1].flag()
                        }
                        _ => reference(&bridge.get(&find.id, &ASKED[1..2])?[0]).is_none(),
                    };
                    Ok(Place::read(&at[0]).filter(|_| !gone))
                }
                Err(e) => Err(e),
            }
        }
    };
    match told {
        // (A tree felled gives its number to another, somewhere else.)
        Ok(at) => Ok(at.is_some_and(|at| at.far(find.at) < 50.0)),
        Err(BridgeError::Refused(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// How much of it is left, for a rock (trees do not tell).
pub fn whole(bridge: &Bridge, find: &Find) -> Result<Option<f64>, BridgeError> {
    if find.id.contains('#') {
        return Ok(None);
    }
    Ok(bridge.get(&find.id, &[HEALTH])?[0].as_f64())
}

/// How far above its foot a rock is looked at, and how thick what feels for its face is.
const FEELS: (f64, f64) = (50.0, 15.0);

/// How far off the face of a rock is that somebody looks at from where it stands; none when something else is in between. (From its
/// middle that is one and a half to three metres, by its size and the side it is come up to from. A tree is thin, and is none of this.)
pub fn face(bridge: &Bridge, me: &Me, find: &Find) -> Result<Option<f64>, BridgeError> {
    if find.id.contains('#') {
        return Ok(None);
    }
    let to = Place { z: find.at.z + FEELS.0, ..find.at };
    let args = json!({ "WorldContextObject": me.body, "Start": me.at.vector(), "End": to.vector(), "Radius": FEELS.1, "TraceChannel": "TraceTypeQuery1", "bTraceComplex": false, "ActorsToIgnore": [], "DrawDebugType": "None", "bIgnoreSelf": true });
    let met = bridge.call("default:KismetSystemLibrary", "SphereTraceSingle", args)?;
    let (hit, its) = (&met["OutHit"], reference(&met["OutHit"]["HitObjectHandle"]["Actor"]));
    Ok(its.filter(|id| met["return"].flag() && *id == find.id).map(|_| hit["Distance"].float()))
}

/// Whether what a mesh shows is a tree that gives wood.
fn is_tree(mesh: &str) -> bool {
    ["Oak", "Tree", "Birch", "Pine", "Palm", "Willow", "Maple"].iter().any(|part| mesh.contains(part))
}

/// The trees within `reach` (they are no objects of their own: each is one of the many places a mesh is drawn at).
fn trees(bridge: &Bridge, at: Place, reach: f64) -> Result<Vec<Find>, BridgeError> {
    let meshes: Vec<String> = bridge.find("PalFoliageISMComponentBase", &["StaticMesh"], None)?.into_iter().filter(|c| is_tree(c.value(0)["name"].s())).map(|c| c.id).collect();
    let within = json!({ "Center": at.vector(), "Radius": reach, "bSphereInWorldSpace": true });
    let numbers = bridge.ask(&meshes.iter().map(|id| Ask::call(id, "GetInstancesOverlappingSphere", within.clone())).collect::<Vec<_>>())?;
    let each: Vec<(&String, i64)> = meshes.iter().zip(&numbers).flat_map(|(id, all)| all["return"].list().iter().map(move |n| (id, n.int()))).collect();
    let places = bridge.ask(&each.iter().map(|(id, n)| Ask::call(id, "GetInstanceTransform", json!({ "InstanceIndex": n, "bWorldSpace": true }))).collect::<Vec<_>>())?;
    let tree = |((id, n), v): ((&String, i64), Value)| Some(Find { id: format!("{id}#{n}"), at: Place::read(&v["OutInstanceTransform"]["Translation"])?, gives: "Wood", how: How::Strike });
    Ok(each.into_iter().zip(places).filter_map(tree).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::model::things;

    #[test]
    fn what_was_taken_already_is_left_out() {
        let at = json!({"X": 1.0, "Y": 2.0, "Z": 3.0});
        let all = things(&json!([
            {"ref": "1.1.1", "class": "BP_MapObject_PickupItem_Log_C", "get": [at, {"ref": "2.2.2"}, null, null]},
            {"ref": "3.3.3", "class": "BP_MapObject_PickupItem_Log_C", "get": [at, null, null, null]},
            {"ref": "4.4.4", "class": "BP_LevelObject_Relic_C", "get": [at, null, false, null]},
            {"ref": "7.7.7", "class": "BP_LevelObject_Relic_C", "get": [at, null, true, null]},
            {"ref": "5.5.5", "class": "BP_BuildObject_WorkBench_C", "get": [at, {"ref": "6.6.6"}]},
            {"ref": "8.8.8", "class": "BP_MapObject_TreasureBox_C", "get": [at, {"ref": "2.2.2"}, null, null, true, "Grade1"]},
            {"ref": "1.2.3", "class": "BP_MapObject_DamagableRock0009_C", "get": [at, {"ref": "2.2.2"}, null, null, null, null, null]},
            {"ref": "9.9.9", "class": "BP_MapObject_TreasureBox_C", "get": [at, {"ref": "2.2.2"}, null, null, false, "Grade2"]}
        ]));
        let finds: Vec<(&str, How)> = all.iter().filter_map(read).map(|f| (f.gives, f.how)).collect();
        assert_eq!(finds, [("Wood", How::Take), ("Relic", How::Take), ("Chest2", How::Open)]);
    }

    #[test]
    fn kinds_are_told_by_their_class() {
        assert_eq!(kind("BP_MapObject_DamagableRock0017_C"), Some(("Pal_crystal_S", How::Strike)));
        assert_eq!(kind("BP_MapObject_TreasureBox_VisibleContent_AdjustFloor_C"), Some(("Chest", How::Open)));
        assert!(kind("BP_Something_C").is_none());
        assert!(is_tree("Oak_White_Desktop_Field_3_001") && !is_tree("SM_Bush"));
    }
}
