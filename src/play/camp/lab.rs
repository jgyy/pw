//! The base's lab: what can be researched there, what of it is done, and how the next of it is begun. The Pals of the base do the work;
//! each thing takes materials, and most of them that another was done before.

use std::time::Duration;

use serde_json::{json, Value};

use super::super::lore::Cost;
use super::super::senses::Me;
use super::super::talk::tower;
use super::super::{menus, soon, until, Player, Step};
use super::{Building, LOG};
use crate::base::{named, JsonExt};
use crate::bridge::model::reference;
use crate::bridge::{Ask, Bridge, BridgeError, Input};
use crate::{log_debug, log_info};

/// The building.
pub const LAB: &str = "Lab";
/// The game's table of all that can be researched.
const TABLE: &str = "DT_LabResearchDataTable";
/// How many materials one takes at the most.
const PARTS: usize = 4;
/// The window of the lab, and what it does when one of the things in it is pressed, and then the button to begin with that.
const MENU: (&str, &str, &str) = (
    "WBP_ResearchMenu_C",
    "BndEvt__WBP_ResearchMenu_WBP_Research_Tree_K2Node_ComponentBoundEvent_1_OnResearchSelectDelegate__DelegateSignature",
    "BndEvt__WBP_ResearchMenu_WBP_CommonButton_K2Node_ComponentBoundEvent_4_OnClicked__DelegateSignature",
);
/// How long the window takes to come up, and how long it takes until the research is begun, in milliseconds.
const TAKES: (Duration, u64) = (Duration::from_secs(2), 2500);

/// Something that can be researched.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Project {
    /// what it goes by
    pub id: &'static str,
    /// what has to be done before it, if anything
    after: Option<&'static str>,
    /// how much work it is
    work: i64,
    /// what it takes
    pub cost: Cost,
}

/// How it stands at the lab.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lab {
    /// whether nothing is being researched
    pub idle: bool,
    /// what could be begun, by what was done before it, the least work first
    pub open: Vec<&'static str>,
    /// how much is done
    pub done: usize,
}

/// Reads the table, from the names of its rows and its columns: the work, what comes before, and then each material and how much of it.
fn read(rows: &Value, columns: &[Value]) -> Vec<Project> {
    let cell = |column: usize, row: usize| columns.get(column).and_then(|c| c["return"].list().get(row)).map(JsonExt::s).unwrap_or_default();
    let number = |column: usize, row: usize| cell(column, row).parse::<i64>().unwrap_or(0);
    let need = |part: usize, row: usize| Some((cell(2 + part * 2, row).to_string(), number(3 + part * 2, row))).filter(|(item, n)| *n > 0 && item != "None");
    let project = |(row, id): (usize, &Value)| Project {
        id: named(id.s()),
        after: Some(cell(1, row)).filter(|before| !before.is_empty() && *before != "None").map(named),
        work: number(0, row),
        cost: Cost { needs: (0..PARTS).filter_map(|part| need(part, row)).collect(), ..Cost::default() },
    };
    let mut all: Vec<Project> = rows["OutRowNames"].list().iter().enumerate().map(project).collect();
    all.sort_by_key(|project| project.work);
    all
}

/// All that can be researched; nothing when the game has no such table.
fn projects(bridge: &Bridge) -> Result<Vec<Project>, BridgeError> {
    let tables = bridge.find("DataTable", &[], None)?;
    let Some(table) = tables.iter().find(|t| t.name == TABLE) else { return Ok(Vec::new()) };
    let ask = |function: &str, args: Value| Ask::call("default:DataTableFunctionLibrary", function, args);
    let parts = (1..=PARTS).flat_map(|part| [format!("Material{part}_Id"), format!("Material{part}_Count")]);
    let names = ["RequiredWorkAmount".to_string(), "RequiredResearchId".to_string()].into_iter().chain(parts);
    let columns = names.map(|name| ask("GetDataTableColumnAsString", json!({ "DataTable": table.id, "PropertyName": name })));
    let told = bridge.ask(&std::iter::once(ask("GetDataTableRowNames", json!({ "Table": table.id }))).chain(columns).collect::<Vec<_>>())?;
    Ok(read(&told[0], &told[1..]))
}

/// How it stands with these projects, by what the lab tells: what it is at, and how far each of them is.
fn stands(all: &[Project], now: &str, told: &[Value]) -> Lab {
    let done: Vec<&str> =
        told.iter().filter(|one| one["RequiredWorkAmount"].float() > 0.0 && one["WorkAmount"].float() >= one["RequiredWorkAmount"].float()).map(|one| one["ResearchId"].s()).collect();
    let open = all.iter().filter(|project| !done.contains(&project.id) && project.after.is_none_or(|before| done.contains(&before)));
    Lab { idle: now.is_empty() || now == "None", open: open.map(|project| project.id).collect(), done: done.len() }
}

impl Player {
    /// How it stands at the lab, when the base has one.
    pub(crate) fn look_at_lab(&mut self, buildings: &[Building]) -> Result<Lab, BridgeError> {
        if !buildings.iter().any(|one| one.what == LAB && one.done) {
            return Ok(Lab::default());
        }
        if self.projects.is_empty() {
            self.projects = projects(&self.bridge)?;
            self.lore.costs.extend(self.projects.iter().map(|project| (project.id, project.cost.clone())));
            log_debug!(LOG, "{} things can be researched at the lab", self.projects.len());
        }
        let labs = self.bridge.find("PalGuildLab", &["CurrentResearchId", "ResearchRepInfoArray"], None)?;
        let Some(lab) = labs.first() else { return Ok(Lab::default()) };
        let lab = stands(&self.projects, lab.value(0).s(), lab.value(1)["Items"].list());
        if lab.done != self.camp.0.lab.done {
            log_info!(LOG, "{} things are researched at the lab", lab.done);
        }
        Ok(lab)
    }

    /// Begins with the research of something at the lab.
    pub(in crate::play) fn research(&mut self, me: &Me, lab: &Building, what: &'static str) -> Result<Step, BridgeError> {
        if !self.at_it(me, lab)? {
            return Ok(Step::Acted);
        }
        let bridge = self.bridge.clone();
        self.bridge.input(&[Input::Stop, Input::Tap("F")])?;
        let Some(menu) = until(TAKES.0, || bridge.shown(MENU.0))? else {
            self.tried(what, 4, "the window of the lab does not come up");
            return Ok(Step::Acted);
        };
        // (What is in it is there a moment after the window.)
        until(TAKES.0, || Ok(reference(&bridge.get(&menu, &["LabModel"])?[0])))?;
        super::super::pause(300);
        self.bridge.call(&menu, MENU.1, json!({ "ResearchId": what }))?;
        super::super::pause(200);
        self.bridge.call(&menu, MENU.2, Value::Null)?;
        // (The lab itself tells what it is at: what the window shows of it does not.)
        let begun = || Ok(bridge.find("PalGuildLab", &["CurrentResearchId"], None)?.iter().any(|lab| lab.value(0).s() == what));
        let on = soon(TAKES.1, || {
            let ui = bridge.ui()?;
            if let Some(text) = tower::press(&ui) {
                menus::press(&bridge, &ui, text)?;
            }
            begun()
        })?;
        if on {
            log_info!(LOG, "the research of {what} is begun");
            self.camp.1 = None;
        } else {
            let texts: Vec<String> = self.bridge.ui()?.iter().map(|w| w.text.trim().to_string()).filter(|text| !text.is_empty()).collect();
            log_debug!(LOG, "the research of {what} does not begin: {:?}", &texts[texts.len().saturating_sub(60)..]);
            self.tried(what, 3, "its research does not begin");
        }
        self.close()?;
        Ok(Step::Acted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A column of the table.
    fn column(cells: &[&str]) -> Value {
        json!({ "return": cells })
    }

    /// Three projects, of which the second comes after the third.
    fn three() -> Vec<Project> {
        let columns = [
            column(&["200", "90", "50"]),
            column(&["None", "Mining1", "None"]),
            column(&["Wood", "Coal", "Stone"]),
            column(&["50", "20", "40"]),
            column(&["None", "None", "cloth"]),
            column(&["0", "0", "10"]),
        ];
        read(&json!({ "OutRowNames": ["Handcraft1", "Mining2", "Mining1"] }), &columns)
    }

    #[test]
    fn the_table_tells_what_each_takes() {
        let all = three();
        assert_eq!(all.iter().map(|one| one.id).collect::<Vec<_>>(), ["Mining1", "Mining2", "Handcraft1"], "the least work first");
        assert_eq!(all[0].cost.needs, [("Stone".to_string(), 40), ("cloth".to_string(), 10)]);
        assert_eq!((all[0].after, all[1].after), (None, Some("Mining1")));
    }

    #[test]
    fn what_is_done_opens_what_comes_after_it() {
        let told = |done: f64| [json!({ "ResearchId": "Mining1", "WorkAmount": done, "RequiredWorkAmount": 50.0 })];
        assert_eq!(stands(&three(), "None", &told(0.0)), Lab { idle: true, open: vec!["Mining1", "Handcraft1"], done: 0 });
        assert_eq!(stands(&three(), "Handcraft1", &told(50.0)), Lab { idle: false, open: vec!["Mining2", "Handcraft1"], done: 1 });
    }
}
