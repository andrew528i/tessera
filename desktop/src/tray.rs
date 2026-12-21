use std::collections::BTreeMap;

pub const ICON_LOCKED: &str = "tessera-locked";
pub const ICON_UNLOCKED: &str = "tessera-unlocked";
pub const ICON_ATTENTION: &str = "tessera-attention";

pub trait Phrases {
    fn phrase(&self, code: &str) -> String;
    fn ago(&self, seconds: u64) -> String;
}

#[cfg(test)]
pub struct English;

#[cfg(test)]
impl Phrases for English {
    fn phrase(&self, code: &str) -> String {
        english()[code].to_owned()
    }

    fn ago(&self, seconds: u64) -> String {
        match seconds {
            0..=59 => "just now".to_owned(),
            60..=3599 => format!("{} min ago", seconds / 60),
            3600..=86399 => format!("{} h ago", seconds / 3600),
            _ => format!("{} d ago", seconds / 86400),
        }
    }
}

#[derive(Clone, Default)]
pub struct Table {
    phrases: BTreeMap<String, String>,
}

impl Table {
    pub fn insert(&mut self, code: &str, text: &str) {
        self.phrases.insert(code.to_owned(), text.to_owned());
    }
}

impl Phrases for Table {
    fn phrase(&self, code: &str) -> String {
        self.phrases.get(code).cloned().or_else(|| english().get(code).map(|text| (*text).to_owned())).unwrap_or_else(|| code.to_owned())
    }

    fn ago(&self, seconds: u64) -> String {
        match seconds {
            0..=59 => self.phrase("time.just-now"),
            60..=3599 => self.phrase("time.minutes-ago").replacen("{n}", &(seconds / 60).to_string(), 1),
            3600..=86399 => self.phrase("time.hours-ago").replacen("{n}", &(seconds / 3600).to_string(), 1),
            _ => self.phrase("time.days-ago").replacen("{n}", &(seconds / 86400).to_string(), 1),
        }
    }
}

fn english() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("tray.locked", "Tessera is locked"),
        ("tray.no-vault", "This computer has no vault yet"),
        ("tray.unlocked", "Unlocked"),
        ("tray.synced", "Unlocked · synced {ago}"),
        ("tray.never-synced", "Unlocked · not synced yet"),
        ("tray.sync-failed", "Sync failed - {reason}"),
        ("tray.recovery", "Action needed - recover your changes"),
        ("tray.tooltip-locked", "Tessera - locked"),
        ("tray.tooltip-no-vault", "Tessera - not set up yet"),
        ("tray.tooltip-unlocked", "Tessera - unlocked"),
        ("tray.tooltip-synced", "Tessera - unlocked · synced {ago}"),
        ("tray.tooltip-sync-failed", "Tessera - sync failed: {reason}"),
        ("tray.tooltip-recovery", "Tessera - recovery needed"),
        ("tray.open", "Open Tessera"),
        ("tray.generate", "Generate password"),
        ("tray.sync", "Sync now"),
        ("tray.lock", "Lock"),
        ("tray.unlock", "Unlock…"),
        ("tray.setup", "Set up Tessera…"),
        ("tray.devices", "Devices…"),
        ("tray.settings", "Settings…"),
        ("tray.quit", "Quit Tessera"),
        ("time.just-now", "just now"),
        ("time.minutes-ago", "{n} min ago"),
        ("time.hours-ago", "{n} h ago"),
        ("time.days-ago", "{n} d ago"),
    ])
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayText {
    pub code: &'static str,
    pub age: Option<u64>,
    pub reason: Option<String>,
}

impl TrayText {
    pub fn plain(code: &'static str) -> Self {
        Self { code, age: None, reason: None }
    }

    pub fn with_age(code: &'static str, seconds: u64) -> Self {
        Self { code, age: Some(seconds), reason: None }
    }

    pub fn with_reason(code: &'static str, reason: &str) -> Self {
        Self { code, age: None, reason: Some(reason.to_owned()) }
    }

    pub fn render(&self, phrases: &impl Phrases) -> String {
        let mut text = phrases.phrase(self.code);
        if let Some(age) = self.age {
            text = text.replacen("{ago}", &phrases.ago(age), 1);
        }
        if let Some(reason) = &self.reason {
            text = text.replacen("{reason}", reason, 1);
        }
        text
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayEntry {
    pub id: &'static str,
    pub label: TrayText,
    pub enabled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayModel {
    pub vault: bool,
    pub unlocked: bool,
    pub syncing: bool,
    pub last_sync: u64,
    pub sync_error: Option<String>,
    pub recovery: bool,
    pub now: u64,
}

pub struct TrayState {
    pub icon: &'static str,
    pub tooltip: TrayText,
    pub entries: Vec<TrayEntry>,
}

impl TrayModel {
    fn failed(&self) -> bool {
        self.sync_error.as_deref().is_some_and(|error| !error.is_empty())
    }

    fn synced_ago(&self) -> Option<u64> {
        (self.last_sync > 0).then(|| self.now.saturating_sub(self.last_sync) / 1000)
    }

    pub fn attention(&self) -> bool {
        self.unlocked && (self.failed() || self.recovery)
    }

    pub fn icon(&self) -> &'static str {
        if !self.unlocked {
            ICON_LOCKED
        } else if self.attention() {
            ICON_ATTENTION
        } else {
            ICON_UNLOCKED
        }
    }

    pub fn status(&self) -> TrayText {
        if !self.vault {
            return TrayText::plain("tray.no-vault");
        }
        if !self.unlocked {
            return TrayText::plain("tray.locked");
        }
        if let Some(reason) = self.sync_error.as_deref().filter(|error| !error.is_empty()) {
            return TrayText::with_reason("tray.sync-failed", reason);
        }
        if self.recovery {
            return TrayText::plain("tray.recovery");
        }
        self.synced_ago().map_or_else(|| TrayText::plain("tray.never-synced"), |age| TrayText::with_age("tray.synced", age))
    }

    pub fn tooltip(&self) -> TrayText {
        if !self.vault {
            return TrayText::plain("tray.tooltip-no-vault");
        }
        if !self.unlocked {
            return TrayText::plain("tray.tooltip-locked");
        }
        if let Some(reason) = self.sync_error.as_deref().filter(|error| !error.is_empty()) {
            return TrayText::with_reason("tray.tooltip-sync-failed", reason);
        }
        if self.recovery {
            return TrayText::plain("tray.tooltip-recovery");
        }
        self.synced_ago().map_or_else(|| TrayText::plain("tray.tooltip-unlocked"), |age| TrayText::with_age("tray.tooltip-synced", age))
    }

    fn lock_label(&self) -> &'static str {
        if !self.vault {
            "tray.setup"
        } else if self.unlocked {
            "tray.lock"
        } else {
            "tray.unlock"
        }
    }

    pub fn state(&self) -> TrayState {
        let entry = |id, label, enabled| TrayEntry { id, label, enabled };
        TrayState {
            icon: self.icon(),
            tooltip: self.tooltip(),
            entries: vec![
                entry("status", self.status(), false),
                entry("open", TrayText::plain("tray.open"), true),
                entry("generate", TrayText::plain("tray.generate"), self.unlocked),
                entry("sync", TrayText::plain("tray.sync"), self.unlocked && !self.syncing),
                entry("lock", TrayText::plain(self.lock_label()), true),
                entry("devices", TrayText::plain("tray.devices"), self.vault),
                entry("settings", TrayText::plain("tray.settings"), self.vault),
                entry("quit", TrayText::plain("tray.quit"), true),
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(unlocked: bool) -> TrayModel {
        TrayModel { vault: true, unlocked, now: 2_000_000_000, last_sync: 2_000_000_000 - 120_000, ..TrayModel::default() }
    }

    fn labels(state: &TrayState) -> Vec<(&'static str, String, bool)> {
        state.entries.iter().map(|entry| (entry.id, entry.label.render(&English), entry.enabled)).collect()
    }

    #[test]
    fn a_locked_tray_offers_unlock_and_sync_is_disabled() {
        let state = model(false).state();
        assert_eq!(state.icon, ICON_LOCKED);
        assert_eq!(state.tooltip.render(&English), "Tessera - locked");
        let entries = labels(&state);
        assert_eq!(
            entries,
            [
                ("status", "Tessera is locked".to_owned(), false),
                ("open", "Open Tessera".to_owned(), true),
                ("generate", "Generate password".to_owned(), false),
                ("sync", "Sync now".to_owned(), false),
                ("lock", "Unlock…".to_owned(), true),
                ("devices", "Devices…".to_owned(), true),
                ("settings", "Settings…".to_owned(), true),
                ("quit", "Quit Tessera".to_owned(), true),
            ]
        );
    }

    #[test]
    fn a_computer_without_a_vault_offers_set_up_instead_of_unlock() {
        let state = TrayModel { vault: false, ..model(false) }.state();
        assert_eq!(state.icon, ICON_LOCKED);
        assert_eq!(state.tooltip.render(&English), "Tessera - not set up yet");
        assert_eq!(
            labels(&state),
            [
                ("status", "This computer has no vault yet".to_owned(), false),
                ("open", "Open Tessera".to_owned(), true),
                ("generate", "Generate password".to_owned(), false),
                ("sync", "Sync now".to_owned(), false),
                ("lock", "Set up Tessera…".to_owned(), true),
                ("devices", "Devices…".to_owned(), false),
                ("settings", "Settings…".to_owned(), false),
                ("quit", "Quit Tessera".to_owned(), true),
            ]
        );
    }

    #[test]
    fn an_unlocked_tray_tells_how_long_ago_it_synced() {
        let state = model(true).state();
        assert_eq!(state.icon, ICON_UNLOCKED);
        assert_eq!(state.tooltip.render(&English), "Tessera - unlocked · synced 2 min ago");
        let entries = labels(&state);
        assert_eq!(entries[0], ("status", "Unlocked · synced 2 min ago".to_owned(), false));
        assert!(entries.iter().find(|(id, ..)| *id == "sync").unwrap().2);
        assert!(entries.iter().find(|(id, ..)| *id == "generate").unwrap().2);
        assert_eq!(entries.iter().find(|(id, ..)| *id == "lock").unwrap().1, "Lock");
        let hours = TrayModel { last_sync: 2_000_000_000 - 3 * 3_600_000, ..model(true) };
        assert_eq!(hours.status().render(&English), "Unlocked · synced 3 h ago");
        let days = TrayModel { last_sync: 2_000_000_000 - 2 * 86_400_000, ..model(true) };
        assert_eq!(days.status().render(&English), "Unlocked · synced 2 d ago");
        let never = TrayModel { last_sync: 0, ..model(true) };
        assert_eq!(never.status().render(&English), "Unlocked · not synced yet");
    }

    #[test]
    fn a_sync_problem_needs_attention() {
        let state = TrayModel { sync_error: Some("Phone did not answer".into()), ..model(true) }.state();
        assert_eq!(state.icon, ICON_ATTENTION);
        assert_eq!(state.tooltip.render(&English), "Tessera - sync failed: Phone did not answer");
        let entries = labels(&state);
        assert_eq!(entries[0], ("status", "Sync failed - Phone did not answer".to_owned(), false));
        assert!(entries.iter().find(|(id, ..)| *id == "sync").unwrap().2, "a failed sync can be retried");
        let syncing = model(true);
        let state = TrayModel { syncing: true, ..syncing }.state();
        assert!(!labels(&state).iter().find(|(id, ..)| *id == "sync").unwrap().2);
    }

    #[test]
    fn recovery_also_needs_attention() {
        let locked = TrayModel { recovery: true, ..model(false) };
        assert!(!locked.attention(), "a locked vault cannot recover yet");
        assert_eq!(locked.icon(), ICON_LOCKED);
        let state = TrayModel { recovery: true, ..model(true) }.state();
        assert_eq!(state.icon, ICON_ATTENTION);
        assert_eq!(state.entries[0].label.render(&English), "Action needed - recover your changes");
        let empty_error = TrayModel { sync_error: Some(String::new()), ..model(true) }.state();
        assert_eq!(empty_error.icon, ICON_UNLOCKED);
    }

    #[test]
    fn phrases_come_from_the_table_so_the_tray_speaks_the_users_language() {
        let mut table = Table::default();
        table.insert("tray.synced", "Разблокировано · синхронизировано {ago}");
        table.insert("time.minutes-ago", "{n} мин назад");
        table.insert("tray.tooltip-synced", "Tessera - синхронизировано {ago}");
        let state = model(true).state();
        assert_eq!(state.tooltip.render(&table), "Tessera - синхронизировано 2 мин назад");
        assert_eq!(state.entries[0].label.render(&table), "Разблокировано · синхронизировано 2 мин назад");
        assert_eq!(state.entries[1].label.render(&table), "Open Tessera", "missing phrases fall back to English");
    }
}
