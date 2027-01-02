//! What can be done: each goal, where it leads, and how it is told in the log.

use super::super::camp::Building;
use super::super::senses::Other;
use crate::bridge::model::Place;

/// Something to be done.
#[derive(Debug, Clone, PartialEq)]
pub enum Goal {
    /// eat what is in this place of the pack
    Eat(String),
    /// give what is in this place of the pack to a Pal that goes with the character
    Feed(String, String),
    /// use up an item in this place of the pack: on the character itself, or on a Pal that goes with it
    Use(String, String, Option<String>),
    /// put what is in this place of the pack to use instead of what is in that one: something better (its name)
    Wear(String, String, String),
    /// have what is worn repaired
    Repair(Building),
    /// spend a point on the character's own strength
    Grow,
    /// learn a technology
    Learn(&'static str),
    /// finish a building, or what a bench is making
    Work(Building),
    /// make so many of an item at a bench
    Make(&'static str, i64, Building),
    /// put up a building
    Build(&'static str),
    /// see to the Pals at the Palbox: who goes with the character, who works, and who has to come round
    Station(Building, Option<&'static str>),
    /// raise the camp's level
    Upgrade(Building),
    /// begin with the research of something at the lab
    Research(Building, &'static str),
    /// send Pals out from the expedition station, or take what they brought
    Expedite(Building),
    /// put an egg into the incubator, or take out who has hatched
    Hatch(Building),
    /// get back what was dropped where the character died
    Fetch(Place),
    /// catch a Pal
    Catch(Other),
    /// fight off one of those who raid the base
    Defend(Other),
    /// look for a kind of Pal where it lives
    Seek(String, Place),
    /// go to an area of the world (its name) where it never was
    Visit(String, Place),
    /// go to an effigy or a note (what it goes by), and take it
    Collect(String, Place),
    /// go where a boss out in the land is (the name of its place), and beat it
    Boss(String, Place),
    /// go out of the sealed realm it is in
    Leave(Place),
    /// gather whatever is nearest of these
    Gather(Vec<&'static str>),
    /// go to where a mission (its name) leads, and talk to who is there
    Go(&'static str, Place),
    /// open the survival guide
    Guide,
    /// jump, and open the glider
    Glide,
    /// go back to the camp, where there is enough to do
    Home(Place),
    /// put what there is too much of (the places in the pack, and how many of each) into a chest
    Store(Building, Vec<(String, i64)>),
    /// take what is of use back out of a chest that the base does not reach: nothing there is made of what lies in it
    Regain(Building),
    /// throw away what there is too much of
    Shed(Vec<(String, i64)>),
}

impl Goal {
    /// Where it leads, when it is a walk.
    pub fn leads(&self) -> Option<Place> {
        match self {
            Self::Defend(foe) => Some(foe.at),
            Self::Go(_, to) | Self::Home(to) | Self::Fetch(to) | Self::Seek(_, to) | Self::Visit(_, to) | Self::Collect(_, to) | Self::Boss(_, to) | Self::Leave(to) => Some(*to),
            _ => self.at().map(|building| building.at),
        }
    }

    /// The building it is done at, when it is at one.
    pub fn at(&self) -> Option<&Building> {
        match self {
            Self::Repair(at)
            | Self::Work(at)
            | Self::Make(.., at)
            | Self::Station(at, _)
            | Self::Research(at, _)
            | Self::Expedite(at)
            | Self::Hatch(at)
            | Self::Upgrade(at)
            | Self::Store(at, _)
            | Self::Regain(at) => Some(at),
            _ => None,
        }
    }
}

impl std::fmt::Display for Goal {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Goal::Eat(_) => write!(f, "eating"),
            Goal::Feed(..) => write!(f, "feeding a Pal"),
            Goal::Use(_, item, _) => write!(f, "using a {item}"),
            Goal::Wear(_, _, item) => write!(f, "taking the {item} instead of what it had"),
            Goal::Repair(_) => write!(f, "repairing what is worn"),
            Goal::Grow => write!(f, "growing stronger"),
            Goal::Learn(what) => write!(f, "learning {what}"),
            Goal::Work(at) => write!(f, "working at the {}", at.what),
            Goal::Make(what, n, _) => write!(f, "making {n} {what}"),
            Goal::Build(what) => write!(f, "building a {what}"),
            Goal::Station(_, None) => write!(f, "seeing to the Pals at the Palbox"),
            Goal::Station(_, Some(kind)) => write!(f, "getting a {kind} from the Palbox to go along"),
            Goal::Expedite(_) => write!(f, "seeing to the expeditions"),
            Goal::Hatch(_) => write!(f, "seeing to the incubator"),
            Goal::Research(_, what) => write!(f, "beginning with the research of {what}"),
            Goal::Upgrade(_) => write!(f, "raising the camp's level"),
            Goal::Fetch(_) => write!(f, "getting back what was dropped"),
            Goal::Catch(pal) => write!(f, "catching a {} of level {}", pal.kind, pal.level),
            Goal::Defend(foe) => write!(f, "defending the base against a {}", foe.kind),
            Goal::Seek(kind, _) => write!(f, "looking for a {kind} where it lives"),
            Goal::Visit(area, _) => write!(f, "going to see {area}"),
            Goal::Collect(name, _) => write!(f, "collecting the {name}"),
            Goal::Boss(name, _) => write!(f, "going after the {name}"),
            Goal::Leave(_) => write!(f, "leaving the sealed realm"),
            Goal::Gather(what) => write!(f, "gathering {}", what.join(", ")),
            Goal::Go(mission, _) => write!(f, "going where {mission} leads"),
            Goal::Guide => write!(f, "opening the survival guide"),
            Goal::Glide => write!(f, "opening its glider"),
            Goal::Home(_) => write!(f, "going back to the camp"),
            Goal::Store(..) => write!(f, "putting into a chest what there is too much of"),
            Goal::Regain(_) => write!(f, "taking what is of use out of a chest that the base does not reach"),
            Goal::Shed(_) => write!(f, "throwing away what there is too much of"),
        }
    }
}
