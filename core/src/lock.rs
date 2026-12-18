use crate::site;

pub const FILL_IDLE_MILLIS: u64 = 60_000;
pub const FILL_MAX_MILLIS: u64 = 5 * 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Leave,
    OneMinute,
    ThreeMinutes,
    FiveMinutes,
    FifteenMinutes,
    OneHour,
    ScreenOff,
    Restart,
}

impl Choice {
    pub const ALL: [Choice; 8] = [
        Choice::Leave,
        Choice::OneMinute,
        Choice::ThreeMinutes,
        Choice::FiveMinutes,
        Choice::FifteenMinutes,
        Choice::OneHour,
        Choice::ScreenOff,
        Choice::Restart,
    ];
    pub const DEFAULT: Choice = Choice::ThreeMinutes;

    pub fn key(self) -> &'static str {
        match self {
            Choice::Leave => "leave",
            Choice::OneMinute => "1",
            Choice::ThreeMinutes => "3",
            Choice::FiveMinutes => "5",
            Choice::FifteenMinutes => "15",
            Choice::OneHour => "60",
            Choice::ScreenOff => "screen_off",
            Choice::Restart => "restart",
        }
    }

    pub fn minutes(self) -> Option<u32> {
        match self {
            Choice::OneMinute => Some(1),
            Choice::ThreeMinutes => Some(3),
            Choice::FiveMinutes => Some(5),
            Choice::FifteenMinutes => Some(15),
            Choice::OneHour => Some(60),
            Choice::Leave | Choice::ScreenOff | Choice::Restart => None,
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.key() == key)
    }

    pub fn from_minutes(minutes: u32) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.minutes() == Some(minutes))
    }

    pub fn choose(stored: Option<&str>, legacy_minutes: Option<u32>) -> Self {
        stored
            .and_then(Self::parse)
            .or_else(|| legacy_minutes.and_then(Self::from_minutes))
            .unwrap_or(Self::DEFAULT)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Events {
    pub left: bool,
    pub screen_off: bool,
    pub manual: bool,
    pub restart: bool,
    pub opened: bool,
}

pub fn due(now: u64, last_used: u64, choice: Choice, events: Events) -> bool {
    if events.manual || events.restart {
        return true;
    }
    if events.left && choice == Choice::Leave {
        return true;
    }
    if events.screen_off && choice == Choice::ScreenOff {
        return true;
    }
    let Some(minutes) = choice.minutes() else {
        return false;
    };
    last_used > 0 && now.saturating_sub(last_used) >= u64::from(minutes) * 60_000
}

pub fn deadline(last_used: u64, choice: Choice) -> Option<u64> {
    let minutes = choice.minutes()?;
    (last_used > 0).then(|| last_used.saturating_add(u64::from(minutes) * 60_000))
}

pub fn active(started: u64, touched: u64, now: u64) -> bool {
    now.saturating_sub(touched) < FILL_IDLE_MILLIS && now.saturating_sub(started) < FILL_MAX_MILLIS
}

pub fn fill_deadline(started: u64, touched: u64) -> u64 {
    started.saturating_add(FILL_MAX_MILLIS).min(touched.saturating_add(FILL_IDLE_MILLIS))
}

pub fn fill_ends(started: u64, touched: u64, now: u64, events: Events) -> bool {
    events.manual || events.screen_off || events.restart || events.opened || !active(started, touched, now)
}

pub fn same_target(
    open_domain: Option<&str>,
    open_package: Option<&str>,
    target_domain: Option<&str>,
    target_package: Option<&str>,
) -> bool {
    if let (Some(open), Some(target)) = (open_domain, target_domain) {
        return site::same_site(open, target);
    }
    matches!((open_package, target_package), (Some(open), Some(target)) if open == target && !open.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_live_once_in_order_with_keys_and_default() {
        let keys: Vec<&str> = Choice::ALL.iter().map(|choice| choice.key()).collect();
        assert_eq!(keys, ["leave", "1", "3", "5", "15", "60", "screen_off", "restart"]);
        let minutes: Vec<Option<u32>> = Choice::ALL.iter().map(|choice| choice.minutes()).collect();
        assert_eq!(minutes, [None, Some(1), Some(3), Some(5), Some(15), Some(60), None, None]);
        assert_eq!(Choice::DEFAULT, Choice::ThreeMinutes);
        assert_eq!(Choice::DEFAULT, Choice::choose(None, None));
    }

    #[test]
    fn the_stored_choice_wins_and_the_old_minute_value_migrates() {
        assert_eq!(Choice::choose(Some("screen_off"), Some(15)), Choice::ScreenOff);
        assert_eq!(Choice::choose(Some("60"), None), Choice::OneHour);
        assert_eq!(Choice::choose(None, Some(3)), Choice::ThreeMinutes);
        assert_eq!(Choice::choose(None, Some(1)), Choice::OneMinute);
        assert_eq!(Choice::choose(None, Some(5)), Choice::FiveMinutes);
        assert_eq!(Choice::choose(None, Some(15)), Choice::FifteenMinutes);
        assert_eq!(Choice::choose(None, Some(7)), Choice::ThreeMinutes);
        assert_eq!(Choice::choose(Some("nonsense"), None), Choice::ThreeMinutes);
    }

    #[test]
    fn leaving_locks_only_with_the_leave_choice() {
        let events = Events { left: true, ..Events::default() };
        assert!(due(1_000, 1_000, Choice::Leave, events));
        for choice in Choice::ALL.into_iter().filter(|choice| *choice != Choice::Leave) {
            assert!(!due(1_000, 1_000, choice, events), "{choice:?}");
        }
    }

    #[test]
    fn screen_off_locks_only_with_the_screen_off_choice() {
        let events = Events { screen_off: true, ..Events::default() };
        assert!(due(1_000, 1_000, Choice::ScreenOff, events));
        for choice in Choice::ALL.into_iter().filter(|choice| *choice != Choice::ScreenOff) {
            assert!(!due(1_000, 1_000, choice, events), "{choice:?}");
        }
    }

    #[test]
    fn timed_choices_lock_at_the_boundary_and_not_before() {
        for choice in Choice::ALL.into_iter().filter(|choice| choice.minutes().is_some()) {
            let wait = u64::from(choice.minutes().unwrap()) * 60_000;
            let events = Events::default();
            assert!(!due(10_000 + wait - 1, 10_000, choice, events), "{choice:?}");
            assert!(due(10_000 + wait, 10_000, choice, events), "{choice:?}");
            assert_eq!(deadline(10_000, choice), Some(10_000 + wait));
            assert!(!due(10_000, 10_000, choice, Events { left: true, ..events }), "{choice:?}");
            assert!(!due(10_000, 10_000, choice, Events { screen_off: true, ..events }), "{choice:?}");
        }
        assert_eq!(deadline(10_000, Choice::Leave), None);
        assert_eq!(deadline(10_000, Choice::ScreenOff), None);
        assert_eq!(deadline(10_000, Choice::Restart), None);
        assert_eq!(deadline(0, Choice::OneMinute), None);
    }

    #[test]
    fn manual_and_restart_always_lock() {
        for choice in Choice::ALL {
            assert!(due(1_000, 1_000, choice, Events { manual: true, ..Events::default() }), "{choice:?}");
            assert!(due(1_000, 1_000, choice, Events { restart: true, ..Events::default() }), "{choice:?}");
        }
    }

    #[test]
    fn the_restart_choice_ignores_time_and_leaving() {
        let events = Events { left: true, screen_off: true, ..Events::default() };
        assert!(!due(10_000_000_000, 1_000, Choice::Restart, events));
        assert_eq!(deadline(1_000, Choice::Restart), None);
    }

    #[test]
    fn fill_session_has_a_sliding_minute_and_a_five_minute_cap() {
        assert!(active(1_000, 1_000, 1_000 + 59_999));
        assert!(!active(1_000, 1_000, 1_000 + 60_000));
        assert_eq!(fill_deadline(1_000, 1_000), 1_000 + 60_000);
        let start = 1_000;
        for step in 1..=4 {
            let touched = start + step * 50_000;
            assert_eq!(fill_deadline(start, touched), (start + 300_000).min(touched + 60_000));
            assert!(active(start, touched, touched + 59_999));
        }
        assert!(active(start, start + 200_000, start + 259_999));
        assert!(!active(start, start + 200_000, start + 260_000));
        assert_eq!(fill_deadline(start, start + 200_000), start + 260_000);
        assert!(active(start, start + 250_000, start + 299_999));
        assert!(!active(start, start + 250_000, start + 300_000));
        assert_eq!(fill_deadline(start, start + 250_000), start + 300_000);
    }

    #[test]
    fn fill_session_ends_on_events_and_expiry() {
        let base = Events::default();
        assert!(!fill_ends(1_000, 1_000, 2_000, base));
        assert!(fill_ends(1_000, 1_000, 2_000, Events { manual: true, ..base }));
        assert!(fill_ends(1_000, 1_000, 2_000, Events { screen_off: true, ..base }));
        assert!(fill_ends(1_000, 1_000, 2_000, Events { restart: true, ..base }));
        assert!(fill_ends(1_000, 1_000, 2_000, Events { opened: true, ..base }));
        assert!(fill_ends(1_000, 1_000, 61_000, base));
    }

    #[test]
    fn a_target_matches_its_site_and_its_app_through_the_core_site_rules() {
        assert!(same_target(Some("shop.example.com"), Some("com.android.chrome"), Some("www.shop.example.com"), Some("com.android.chrome")));
        assert!(!same_target(Some("shop.example.com"), Some("com.android.chrome"), Some("other.org"), Some("com.android.chrome")));
        assert!(same_target(None, Some("com.example.app"), None, Some("com.example.app")));
        assert!(!same_target(None, Some("com.example.app"), None, Some("com.example.other")));
        assert!(!same_target(Some("shop.example.com"), Some("com.android.chrome"), None, Some("com.example.app")));
        assert!(!same_target(None, Some(""), None, Some("")));
    }
}
