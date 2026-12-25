use serde::{Deserialize, Serialize};

use crate::clock::Stamp;
use crate::error::{Error, Result};
use crate::id::Id;
use crate::item::{Item, Kind};
use crate::protocol::MAX_FIELD;
use crate::vault::{Batch, Vault};

pub const ACTIVITY_LIMIT: usize = 200;

const ACTION: &str = "activity.action";
const TIME: &str = "activity.time";
const DEVICE: &str = "activity.device";
const FORMAT: &str = "activity.format";
const OUTCOME: &str = "activity.outcome";
const PLACEMENT: &str = "activity.placement";
const ENTRIES: &str = "activity.entries";
const GROUPS: &str = "activity.groups";
const MERGED: &str = "activity.merged";
const RESTORE: &str = "activity.restore";
const REMOVED_GROUPS: &str = "activity.removed-groups";
const EDITED: &str = "activity.edited";
const UNDONE: &str = "activity.undone";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Import,
    Export,
    Inbox,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Export => "export",
            Self::Inbox => "inbox",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "import" => Some(Self::Import),
            "export" => Some(Self::Export),
            "inbox" => Some(Self::Inbox),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    pub id: Id,
    pub action: Action,
    pub time: u64,
    pub device: String,
    pub format: String,
    pub outcome: String,
    pub placement: String,
    pub entries: Vec<Id>,
    pub groups: Vec<Id>,
    pub merged: usize,
    pub restores: Vec<(Id, Stamp)>,
    pub removed_groups: Vec<(Id, String)>,
    pub edited: Option<usize>,
    pub undone: Option<u64>,
}

impl Activity {
    pub fn new(action: Action, now: u64, device: &str, format: &str, outcome: &str, placement: &str) -> Self {
        Self {
            id: Id([0; 16]),
            action,
            time: now,
            device: device.to_owned(),
            format: format.to_owned(),
            outcome: outcome.to_owned(),
            placement: placement.to_owned(),
            entries: Vec::new(),
            groups: Vec::new(),
            merged: 0,
            restores: Vec::new(),
            removed_groups: Vec::new(),
            edited: None,
            undone: None,
        }
    }

    pub(crate) fn from_item(item: &Item) -> Option<Self> {
        let action = Action::parse(item.value(ACTION)?)?;
        let ids = |name: &str| -> Vec<Id> { lines(item, name).filter_map(|line| line.parse::<Id>().ok()).collect() };
        Some(Self {
            id: item.id,
            action,
            time: item.value(TIME).and_then(|text| text.parse().ok()).unwrap_or(item.created.millis),
            device: item.value(DEVICE).unwrap_or_default().to_owned(),
            format: item.value(FORMAT).unwrap_or_default().to_owned(),
            outcome: item.value(OUTCOME).unwrap_or_default().to_owned(),
            placement: item.value(PLACEMENT).unwrap_or_default().to_owned(),
            entries: ids(ENTRIES),
            groups: ids(GROUPS),
            merged: item.value(MERGED).and_then(|text| text.parse().ok()).unwrap_or(0),
            restores: lines(item, RESTORE)
                .filter_map(|line| {
                    let mut parts = line.split(' ');
                    let id = parts.next()?.parse::<Id>().ok()?;
                    let millis = parts.next()?.parse::<u64>().ok()?;
                    let counter = parts.next()?.parse::<u32>().ok()?;
                    let device = parts.next()?.parse::<Id>().ok()?;
                    Some((id, Stamp { millis, counter, device }))
                })
                .collect(),
            removed_groups: item
                .value(REMOVED_GROUPS)
                .and_then(|text| serde_json::from_str::<Vec<(String, String)>>(text).ok())
                .map(|pairs| pairs.into_iter().filter_map(|(id, name)| Some((id.parse::<Id>().ok()?, name))).collect())
                .unwrap_or_default(),
            edited: item.value(EDITED).and_then(|text| text.parse().ok()),
            undone: item.value(UNDONE).and_then(|text| text.parse().ok()),
        })
    }

    fn write(&self, item: &mut Item, stamp: Stamp) {
        item.set(TIME, Some(self.time.to_string()), false, stamp);
        item.set(DEVICE, Some(self.device.clone()), false, stamp);
        item.set(FORMAT, Some(self.format.clone()), false, stamp);
        item.set(OUTCOME, Some(self.outcome.clone()), false, stamp);
        item.set(PLACEMENT, Some(self.placement.clone()), false, stamp);
        set_lines(item, ENTRIES, self.entries.iter().map(Id::to_string), stamp);
        set_lines(item, GROUPS, self.groups.iter().map(Id::to_string), stamp);
        item.set(MERGED, Some(self.merged.to_string()), false, stamp);
        set_lines(item, RESTORE, self.restores.iter().map(|(id, at)| format!("{id} {} {} {}", at.millis, at.counter, at.device)), stamp);
        let removed = self
            .removed_groups
            .iter()
            .map(|(id, name)| format!("{id} {name}"))
            .collect::<Vec<_>>()
            .join("\n");
        item.set(REMOVED_GROUPS, Some(removed), false, stamp);
    }
}

fn part(name: &str, index: usize) -> String {
    if index == 0 { name.to_owned() } else { format!("{name}.{}", index + 1) }
}

fn lines<'a>(item: &'a Item, name: &'a str) -> impl Iterator<Item = &'a str> {
    (0..).map_while(move |index| item.value(&part(name, index))).flat_map(str::lines)
}

fn set_lines(item: &mut Item, name: &str, lines: impl Iterator<Item = String>, stamp: Stamp) {
    let mut parts = vec![String::new()];
    for line in lines {
        if parts.last().is_some_and(|last| last.len() + line.len() + 1 > MAX_FIELD) {
            parts.push(String::new());
        }
        let last = parts.last_mut().expect("there is always a part");
        if !last.is_empty() {
            last.push('\n');
        }
        last.push_str(&line);
    }
    for (index, text) in parts.into_iter().enumerate() {
        item.set(&part(name, index), Some(text), false, stamp);
    }
}

impl Vault {
    pub fn activity(&mut self) -> Result<Vec<Activity>> {
        let mut items = self.records(Kind::Activity)?;
        items.sort_by(|left, right| right.created.cmp(&left.created).then(right.id.cmp(&left.id)));
        let actions: Vec<Activity> = items.iter().filter_map(Activity::from_item).collect();
        Ok(actions.into_iter().take(ACTIVITY_LIMIT).collect())
    }
}

pub(crate) fn old_activities(vault: &mut Vault) -> Result<Vec<(Stamp, Id)>> {
    Ok(vault.records(Kind::Activity)?.iter().map(|item| (item.created, item.id)).collect())
}

pub(crate) fn save(batch: &mut Batch<'_>, mut activity: Activity, old: &[(Stamp, Id)]) -> Result<Id> {
    let id = batch.new_id()?;
    let mut item = Item::new(id, Kind::Activity, batch.stamp);
    item.set(ACTION, Some(activity.action.name().to_owned()), false, batch.stamp);
    activity.id = id;
    activity.write(&mut item, batch.stamp);
    batch.save(item)?;
    let mut ordered = old.to_vec();
    ordered.sort_by(|left, right| left.0.cmp(&right.0).then(left.1.cmp(&right.1)));
    let total = ordered.len() + 1;
    if total > ACTIVITY_LIMIT {
        for (_, stale) in ordered.into_iter().take(total - ACTIVITY_LIMIT) {
            if stale == id {
                continue;
            }
            if let Ok(item) = batch.load(stale) {
                batch.purge(item)?;
            }
        }
    }
    Ok(id)
}

pub(crate) fn mark(batch: &mut Batch<'_>, id: Id, edited: Option<usize>, undone: u64, removed_groups: &[(Id, String)]) -> Result<()> {
    let mut item = batch.load(id)?;
    if item.kind != Kind::Activity {
        return Err(Error::NotFound);
    }
    if let Some(edited) = edited {
        item.set(EDITED, Some(edited.to_string()), false, batch.stamp);
    }
    item.set(UNDONE, Some(undone.to_string()), false, batch.stamp);
    let removed = removed_groups.iter().map(|(id, name)| (id.to_string(), name.as_str())).collect::<Vec<_>>();
    item.set(REMOVED_GROUPS, Some(serde_json::to_string(&removed).map_err(|_| Error::Corrupt)?), false, batch.stamp);
    batch.save(item)
}
