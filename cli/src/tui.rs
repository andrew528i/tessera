use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ratatui::DefaultTerminal;
use ratatui::Frame;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style as Paint, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, List, ListItem, ListState, Padding, Paragraph, Tabs, Wrap};
use tessera_api::{Client, Code, Entry, ErrorCode, Generated, GroupView, ItemView, Request, Revealed, Secret, SmsCode, Style, SyncReport};
use tessera_core::Id;
use tessera_core::item::field;
use zeroize::Zeroizing;

use crate::clipboard::Clipboard;
use crate::{call, describe, features, fields, output, resolve};

const IDLE_LOCK: Duration = Duration::from_secs(5 * 60);
const TICK: Duration = Duration::from_millis(250);
const STATUS_FOR: Duration = Duration::from_secs(4);
const SMS_EVERY: Duration = Duration::from_secs(3);
const MASK: &str = "••••••••";
const ACCENT: Color = Color::Rgb(61, 139, 253);
const MUTED: Color = Color::Rgb(128, 134, 145);
const DANGER: Color = Color::Rgb(240, 98, 98);
const GENERAL: &str = "General";

#[derive(Clone, Debug, PartialEq, Eq)]
enum Tab {
    All,
    General,
    Group(Id, String),
}

impl Tab {
    fn title(&self) -> &str {
        match self {
            Tab::All => "All",
            Tab::General => GENERAL,
            Tab::Group(_, name) => name,
        }
    }

    fn admits(&self, entry: &Entry) -> bool {
        match self {
            Tab::All => true,
            Tab::General => entry.group.is_none(),
            Tab::Group(id, _) => entry.group.as_ref().is_some_and(|group| group.id == *id),
        }
    }
}

#[derive(Default)]
struct View {
    entries: Vec<Entry>,
    groups: Vec<GroupView>,
    tab: usize,
    query: String,
    selected: Option<Id>,
    item: Option<ItemView>,
    revealed: HashMap<String, Secret>,
    code: Option<Code>,
    confirm: Option<Id>,
    status: Option<(String, Instant)>,
    sms: Option<SmsCode>,
}

const RECENT_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;

fn touched(entry: &Entry, now: u64) -> u64 {
    let last = entry.used.unwrap_or(0).max(entry.modified);
    if now.saturating_sub(last) < RECENT_MILLIS { last } else { 0 }
}

impl View {
    fn load(&mut self, mut entries: Vec<Entry>, groups: Vec<GroupView>) {
        let now = tessera_core::clock::now_millis();
        entries.sort_by_cached_key(|entry| (std::cmp::Reverse(touched(entry, now)), entry.title.to_lowercase()));
        self.entries = entries;
        self.groups = groups;
        self.tab = self.tab.min(self.tabs().len() - 1);
        self.settle();
    }

    fn tabs(&self) -> Vec<Tab> {
        let mut tabs = vec![Tab::All];
        if !self.groups.is_empty() {
            if self.entries.iter().any(|entry| entry.group.is_none()) {
                tabs.push(Tab::General);
            }
            tabs.extend(self.groups.iter().map(|group| Tab::Group(group.id, group.name.clone())));
        }
        tabs
    }

    fn visible(&self) -> Vec<&Entry> {
        let tab = self.tabs().swap_remove(self.tab);
        let query = self.query.trim();
        self.entries
            .iter()
            .filter(|entry| tab.admits(entry) && (query.is_empty() || resolve::matches(entry, query)))
            .collect()
    }

    fn position(&self) -> Option<usize> {
        let selected = self.selected?;
        self.visible().iter().position(|entry| entry.id == selected)
    }

    fn current(&self) -> Option<&Entry> {
        let selected = self.selected?;
        self.entries.iter().find(|entry| entry.id == selected)
    }

    fn settle(&mut self) {
        if self.position().is_none() {
            self.selected = self.visible().first().map(|entry| entry.id);
        }
    }

    fn step(&mut self, delta: isize) {
        let visible = self.visible();
        if visible.is_empty() {
            return;
        }
        let last = visible.len() - 1;
        let next = match self.position() {
            Some(index) => index.saturating_add_signed(delta).min(last),
            None => 0,
        };
        self.selected = Some(visible[next].id);
    }

    fn jump(&mut self, last: bool) {
        let visible = self.visible();
        self.selected = if last { visible.last() } else { visible.first() }.map(|entry| entry.id);
    }

    fn cycle(&mut self, forward: bool) {
        let count = self.tabs().len();
        self.tab = if forward { (self.tab + 1) % count } else { (self.tab + count - 1) % count };
        self.settle();
    }

    fn type_char(&mut self, character: char) {
        self.query.push(character);
        self.settle();
    }

    fn erase(&mut self) {
        self.query.pop();
        self.settle();
    }

    fn clear_query(&mut self) {
        self.query.clear();
        self.settle();
    }

    fn say(&mut self, text: impl Into<String>) {
        self.status = Some((text.into(), Instant::now()));
    }
}

enum Flow {
    Stay,
    Quit,
}

struct Session<'a> {
    client: &'a mut Client,
    view: View,
    clipboard: Clipboard,
    shown: Option<Id>,
    code_due: Option<Instant>,
    sms_due: Instant,
    touched: Instant,
}

pub fn run(client: &mut Client) -> Result<(), String> {
    let mut session = Session {
        client,
        view: View::default(),
        clipboard: Clipboard::default(),
        shown: None,
        code_due: None,
        sms_due: Instant::now(),
        touched: Instant::now(),
    };
    session.refresh()?;
    let mut terminal = ratatui::try_init().map_err(|error| format!("cannot open the terminal: {error}"))?;
    let outcome = session.drive(&mut terminal);
    let _ = ratatui::try_restore();
    let _ = session.client.call::<()>(&Request::Lock);
    let idle = outcome?;
    if idle {
        eprintln!("Locked after {} minutes without input", IDLE_LOCK.as_secs() / 60);
    }
    Ok(())
}

pub fn unlock(client: &mut Client) -> Result<bool, String> {
    loop {
        let password = crate::prompt("Master password: ")?;
        if password.is_empty() {
            return Ok(false);
        }
        match client.call::<()>(&Request::Unlock { password }) {
            Ok(()) => return Ok(true),
            Err(error) if matches!(error.code, ErrorCode::WrongPassword | ErrorCode::Throttled { .. }) => {
                eprintln!("{}, try again or press Enter to quit", error.message)
            }
            Err(error) => return Err(describe(error)),
        }
    }
}

impl Session<'_> {
    fn drive(&mut self, terminal: &mut DefaultTerminal) -> Result<bool, String> {
        loop {
            self.follow()?;
            terminal.draw(|frame| render(frame, &self.view, self.clipboard.remaining())).map_err(|error| error.to_string())?;
            if self.touched.elapsed() >= IDLE_LOCK {
                return Ok(true);
            }
            if !event::poll(TICK).map_err(|error| error.to_string())? {
                self.clipboard.tick();
                continue;
            }
            if let Event::Key(key) = event::read().map_err(|error| error.to_string())?
                && key.kind != KeyEventKind::Release
            {
                self.touched = Instant::now();
                if let Flow::Quit = self.key(key)? {
                    return Ok(false);
                }
            }
        }
    }

    fn follow(&mut self) -> Result<(), String> {
        if self.view.status.as_ref().is_some_and(|(_, at)| at.elapsed() >= STATUS_FOR) {
            self.view.status = None;
        }
        let selected = self.view.selected;
        if selected != self.shown {
            self.shown = selected;
            self.view.revealed.clear();
            self.view.code = None;
            self.code_due = None;
            self.view.item = match selected {
                Some(id) => Some(features::item(call(self.client, &Request::Item { id })?)),
                None => None,
            };
        }
        let totp = self.view.current().filter(|entry| entry.totp).map(|entry| entry.id);
        if let Some(id) = totp
            && self.code_due.is_none_or(|due| Instant::now() >= due)
        {
            let code: Code = call(self.client, &Request::Totp { id })?;
            self.code_due = Some(Instant::now() + Duration::from_secs(code.remaining.max(1)));
            self.view.code = Some(code);
        }
        if Instant::now() >= self.sms_due {
            self.sms_due = Instant::now() + SMS_EVERY;
            self.view.sms = match self.client.call::<Vec<SmsCode>>(&Request::Codes) {
                Ok(codes) => codes.into_iter().next(),
                Err(error) if error.code == ErrorCode::Network => self.view.sms.clone(),
                Err(error) => return Err(describe(error)),
            };
        }
        Ok(())
    }

    fn refresh(&mut self) -> Result<(), String> {
        let entries: Vec<Entry> = call(self.client, &Request::List)?;
        let groups: Vec<GroupView> = call(self.client, &Request::Groups)?;
        self.view.load(features::entries(entries), groups);
        self.shown = None;
        Ok(())
    }

    fn key(&mut self, key: KeyEvent) -> Result<Flow, String> {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && matches!(key.code, KeyCode::Char('c' | 'q')) {
            return Ok(Flow::Quit);
        }
        if let Some(id) = self.view.confirm.take() {
            if matches!(key.code, KeyCode::Char('y' | 'Y')) {
                self.trash(id)?;
            } else {
                self.view.say("Kept it");
            }
            return Ok(Flow::Stay);
        }
        match key.code {
            KeyCode::Char('u') if control => self.copy(field::USERNAME)?,
            KeyCode::Char('t') if control => self.copy(field::TOTP)?,
            KeyCode::Char('r') if control => self.toggle_reveal()?,
            KeyCode::Char('o') if control => self.open(),
            KeyCode::Char('s') if control => self.sync()?,
            KeyCode::Char('g') if control => self.generate()?,
            KeyCode::Char('k') if control => self.copy_sms(),
            KeyCode::Char('d') if control => self.ask_trash(),
            KeyCode::Char(character) if !control => self.view.type_char(character),
            KeyCode::Delete => self.ask_trash(),
            KeyCode::Enter => self.copy(field::PASSWORD)?,
            KeyCode::Backspace => self.view.erase(),
            KeyCode::Esc if self.view.query.is_empty() => return Ok(Flow::Quit),
            KeyCode::Esc => self.view.clear_query(),
            KeyCode::Down => self.view.step(1),
            KeyCode::Up => self.view.step(-1),
            KeyCode::PageDown => self.view.step(10),
            KeyCode::PageUp => self.view.step(-10),
            KeyCode::Home => self.view.jump(false),
            KeyCode::End => self.view.jump(true),
            KeyCode::Tab => self.view.cycle(true),
            KeyCode::BackTab => self.view.cycle(false),
            _ => {}
        }
        Ok(Flow::Stay)
    }

    fn copy(&mut self, name: &str) -> Result<(), String> {
        let Some(entry) = self.view.current().cloned() else {
            return Ok(());
        };
        let username = entry.username.filter(|username| !username.is_empty());
        let available = match name {
            field::USERNAME => username.is_some(),
            field::TOTP => entry.totp,
            _ => entry.password,
        };
        if !available {
            self.view.say(format!("This item has no {}", fields::label(name).to_lowercase()));
            return Ok(());
        }
        let value: Secret = match name {
            field::USERNAME => Zeroizing::new(username.unwrap_or_default()),
            field::TOTP => call::<Code>(self.client, &Request::Totp { id: entry.id })?.code,
            _ => call::<Revealed>(self.client, &Request::Reveal { id: entry.id, field: name.to_owned(), version: None })?.value,
        };
        match self.clipboard.copy(&value) {
            Ok(()) => {
                let _ = self.client.call::<()>(&Request::Used { id: entry.id });
                self.view.say(format!("Copied the {}", fields::label(name).to_lowercase()));
            }
            Err(error) => self.view.say(error),
        }
        Ok(())
    }

    fn copy_sms(&mut self) {
        let Some(sms) = self.view.sms.clone() else {
            return self.view.say("No SMS code in the last 5 minutes");
        };
        match self.clipboard.copy(&sms.code) {
            Ok(()) => self.view.say(format!("Copied the code from {}", sms.sender)),
            Err(error) => self.view.say(error),
        }
    }

    fn toggle_reveal(&mut self) -> Result<(), String> {
        if !self.view.revealed.is_empty() {
            self.view.revealed.clear();
            return Ok(());
        }
        let Some(item) = &self.view.item else {
            return Ok(());
        };
        let id = item.entry.id;
        let hidden: Vec<String> = item
            .fields
            .iter()
            .filter(|field| field.value.is_none() && field.name != field::TOTP)
            .map(|field| field.name.clone())
            .collect();
        for name in hidden {
            let revealed: Revealed = call(self.client, &Request::Reveal { id, field: name.clone(), version: None })?;
            self.view.revealed.insert(name, revealed.value);
        }
        Ok(())
    }

    fn open(&mut self) {
        let Some(url) = self.view.current().and_then(|entry| entry.urls.first().cloned()) else {
            return self.view.say("This item has no URL");
        };
        let target = if url.contains("://") { url } else { format!("https://{url}") };
        let spawned = Command::new("xdg-open")
            .arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match spawned {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
                self.view.say(format!("Opened {target}"));
            }
            Err(error) => self.view.say(format!("cannot open {target}: {error}")),
        }
    }

    fn sync(&mut self) -> Result<(), String> {
        match self.client.call::<SyncReport>(&Request::Sync) {
            Ok(report) => {
                self.refresh()?;
                self.view.say(format!("Synced with {} devices: {} received, {} sent", report.peers, report.received, report.sent));
            }
            Err(error) if error.code == ErrorCode::Network => self.view.say(format!("Sync failed: {}", error.message)),
            Err(error) => return Err(describe(error)),
        }
        Ok(())
    }

    fn generate(&mut self) -> Result<(), String> {
        let generated: Generated = call(self.client, &Request::Generate { style: Style::Strong })?;
        match self.clipboard.copy(&generated.password) {
            Ok(()) => self.view.say("Copied a new password"),
            Err(error) => self.view.say(error),
        }
        Ok(())
    }

    fn ask_trash(&mut self) {
        self.view.confirm = self.view.selected;
    }

    fn trash(&mut self, id: Id) -> Result<(), String> {
        let title = self.view.current().map(|entry| output::fallback(&entry.title, "(untitled)")).unwrap_or_default();
        call::<()>(self.client, &Request::Trash { id })?;
        self.refresh()?;
        self.view.say(format!("Moved \"{title}\" to the trash"));
        Ok(())
    }
}

fn render(frame: &mut Frame, view: &View, clipboard: Option<Duration>) {
    let tabs = view.tabs();
    let tabs_height = if tabs.len() > 1 { 1 } else { 0 };
    let [search, tabs_area, body, footer] =
        Layout::vertical([Constraint::Length(3), Constraint::Length(tabs_height), Constraint::Fill(1), Constraint::Length(1)])
            .areas(frame.area());
    render_search(frame, view, search);
    if tabs_height > 0 {
        let titles = tabs.iter().map(|tab| format!(" {} ", tab.title()));
        let widget = Tabs::new(titles)
            .select(view.tab)
            .style(Paint::new().fg(MUTED))
            .highlight_style(Paint::new().fg(ACCENT).add_modifier(Modifier::BOLD))
            .divider(" ");
        frame.render_widget(widget, tabs_area);
    }
    let [list, details] = Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)]).areas(body);
    render_list(frame, view, list);
    render_details(frame, view, details);
    render_footer(frame, view, clipboard, footer);
}

fn panel(title: &str) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Paint::new().fg(MUTED))
        .title(Span::styled(format!(" {title} "), Paint::new().fg(ACCENT).add_modifier(Modifier::BOLD)))
        .padding(Padding::horizontal(1))
}

fn render_search(frame: &mut Frame, view: &View, area: Rect) {
    let line = if view.query.is_empty() {
        Line::from(vec![Span::raw("▏"), Span::styled("Type to search", Paint::new().fg(MUTED))])
    } else {
        Line::from(vec![Span::raw(view.query.as_str()), Span::raw("▏")])
    };
    let title = match &view.sms {
        Some(sms) => format!("Tessera · SMS code {} from {} · ^K copies", spaced(&sms.code), sms.sender),
        None => "Tessera".to_owned(),
    };
    frame.render_widget(Paragraph::new(line).block(panel(&title)), area);
}

fn render_list(frame: &mut Frame, view: &View, area: Rect) {
    let visible = view.visible();
    let title = format!("{} item{}", visible.len(), if visible.len() == 1 { "" } else { "s" });
    let items: Vec<ListItem> = visible
        .iter()
        .map(|entry| {
            let mut spans = vec![Span::raw(output::fallback(&entry.title, "(untitled)"))];
            if let Some(username) = entry.username.as_deref().filter(|username| !username.is_empty()) {
                spans.push(Span::styled(format!("  {username}"), Paint::new().fg(MUTED)));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let empty = items.is_empty();
    let list = List::new(items)
        .block(panel(&title))
        .highlight_style(Paint::new().bg(ACCENT).fg(Color::Black).add_modifier(Modifier::BOLD))
        .highlight_symbol("› ");
    let mut state = ListState::default().with_selected(view.position());
    frame.render_stateful_widget(list, area, &mut state);
    if empty {
        let inner = panel("").inner(area);
        frame.render_widget(Paragraph::new(Span::styled("Nothing here", Paint::new().fg(MUTED))), inner);
    }
}

fn render_details(frame: &mut Frame, view: &View, area: Rect) {
    let Some(item) = view.item.as_ref().filter(|item| Some(item.entry.id) == view.selected) else {
        frame.render_widget(panel("Details"), area);
        return;
    };
    let label = |text: String| Span::styled(format!("{text:<14}"), Paint::new().fg(MUTED));
    let mut lines = vec![Line::from(Span::styled(
        output::fallback(&item.entry.title, "(untitled)"),
        Paint::new().add_modifier(Modifier::BOLD),
    ))];
    let mut kind = output::kind(item.entry.kind).to_owned();
    kind.push_str(" · ");
    kind.push_str(item.entry.group.as_ref().map_or(GENERAL, |group| group.name.as_str()));
    lines.push(Line::from(Span::styled(kind, Paint::new().fg(MUTED))));
    lines.push(Line::default());
    for field in crate::fields::shown(&item.fields) {
        let value = if field.name == field::TOTP {
            view.code.as_ref().map_or_else(|| MASK.to_owned(), |code| format!("{}  {}s", spaced(&code.code), code.remaining))
        } else {
            match (&field.value, view.revealed.get(&field.name)) {
                (Some(value), _) => value.clone(),
                (None, Some(revealed)) => revealed.as_str().to_owned(),
                (None, None) => MASK.to_owned(),
            }
        };
        let accent = field.name == field::TOTP && view.code.is_some();
        let mut rows = value.lines();
        let first = rows.next().unwrap_or_default().to_owned();
        let paint = if accent { Paint::new().fg(ACCENT).add_modifier(Modifier::BOLD) } else { Paint::new() };
        lines.push(Line::from(vec![label(fields::label(&field.name)), Span::styled(first, paint)]));
        lines.extend(rows.map(|row| Line::from(vec![label(String::new()), Span::raw(row.to_owned())])));
    }
    for attachment in &item.attachments {
        lines.push(Line::from(vec![
            label("File".to_owned()),
            Span::raw(format!("{} ({})", attachment.name, output::size(attachment.size))),
        ]));
    }
    lines.push(Line::from(vec![label("Modified".to_owned()), Span::raw(output::date(item.entry.modified))]));
    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(panel("Details")), area);
}

fn spaced(code: &str) -> String {
    let middle = code.len() / 2;
    if code.len() >= 6 && code.is_char_boundary(middle) {
        format!("{} {}", &code[..middle], &code[middle..])
    } else {
        code.to_owned()
    }
}

fn render_footer(frame: &mut Frame, view: &View, clipboard: Option<Duration>, area: Rect) {
    let line = if let Some(title) = view.confirm.and_then(|_| view.current()).map(|entry| entry.title.clone()) {
        Line::from(vec![
            Span::styled(format!("Move \"{title}\" to the trash? "), Paint::new().fg(DANGER).add_modifier(Modifier::BOLD)),
            Span::raw("y / any other key"),
        ])
    } else if let Some((text, _)) = &view.status {
        let mut spans = vec![Span::styled(text.as_str(), Paint::new().fg(ACCENT))];
        if let Some(left) = clipboard {
            spans.push(Span::styled(format!(" · clears in {}s", left.as_secs() + 1), Paint::new().fg(MUTED)));
        }
        Line::from(spans)
    } else {
        let hints = [
            ("Enter", "password"),
            ("^U", "username"),
            ("^T", "code"),
            ("^R", "reveal"),
            ("^O", "open"),
            ("^G", "generate"),
            ("^S", "sync"),
            ("^D", "trash"),
            ("Tab", "group"),
            ("Esc", "quit"),
        ];
        let mut spans = Vec::new();
        for (key, action) in hints {
            spans.push(Span::raw(key).bold());
            spans.push(Span::styled(format!(" {action}  "), Paint::new().fg(MUTED)));
        }
        if let Some(left) = clipboard {
            spans.push(Span::styled(format!("clipboard clears in {}s", left.as_secs() + 1), Paint::new().fg(ACCENT)));
        }
        Line::from(spans)
    };
    frame.render_widget(Paragraph::new(line), area);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use tessera_api::{FieldView, GroupRef};
    use tessera_core::Kind;

    use super::*;

    fn entry(byte: u8, title: &str, group: Option<(u8, &str)>) -> Entry {
        Entry {
            id: Id([byte; 16]),
            kind: Kind::Login,
            title: title.into(),
            username: Some(format!("{}@example.com", title.to_lowercase())),
            urls: vec![format!("https://{}.example.com", title.to_lowercase())],
            group: group.map(|(id, name)| GroupRef { id: Id([id; 16]), name: name.into() }),
            password: true,
            totp: false,
            totp_period: None,
            attachments: 0,
            created: 0,
            modified: 0,
            trashed: None,
            used: None,
            tags: Vec::new(),
        }
    }

    fn view() -> View {
        let mut view = View::default();
        view.load(
            vec![entry(3, "mail", Some((9, "Work"))), entry(1, "Bank", None), entry(2, "Git", Some((9, "Work")))],
            vec![GroupView { id: Id([9; 16]), name: "Work".into(), count: 2 }],
        );
        view
    }

    fn titles(view: &View) -> Vec<&str> {
        view.visible().iter().map(|entry| entry.title.as_str()).collect()
    }

    #[test]
    fn tabs_filter_by_group_and_search_keeps_a_visible_selection() {
        let mut view = view();
        assert_eq!(view.tabs().iter().map(Tab::title).collect::<Vec<_>>(), ["All", "General", "Work"]);
        assert_eq!(titles(&view), ["Bank", "Git", "mail"]);
        assert_eq!(view.selected, Some(Id([1; 16])));
        view.cycle(true);
        assert_eq!(titles(&view), ["Bank"]);
        view.cycle(true);
        assert_eq!(titles(&view), ["Git", "mail"]);
        assert_eq!(view.selected, Some(Id([2; 16])));
        "mai".chars().for_each(|character| view.type_char(character));
        assert_eq!(titles(&view), ["mail"]);
        assert_eq!(view.selected, Some(Id([3; 16])));
        view.cycle(true);
        assert_eq!(view.tab, 0);
        view.clear_query();
        view.step(-5);
        assert_eq!(view.selected, Some(Id([1; 16])));
        view.step(10);
        assert_eq!(view.selected, Some(Id([3; 16])));
        "zzz".chars().for_each(|character| view.type_char(character));
        assert_eq!(view.selected, None);
        view.step(1);
        assert_eq!(view.selected, None);
    }

    #[test]
    fn recently_used_or_new_entries_come_first_and_the_rest_stay_alphabetical() {
        let now = tessera_core::clock::now_millis();
        let mut view = View::default();
        let mut git = entry(2, "Git", None);
        git.used = Some(now - 20_000);
        let mut mail = entry(3, "mail", None);
        mail.used = Some(now - 10_000);
        let mut fresh = entry(5, "Zeta", None);
        fresh.modified = now - 15_000;
        let mut forgotten = entry(6, "Beta", None);
        forgotten.used = Some(now - RECENT_MILLIS - 1);
        view.load(vec![entry(1, "Bank", None), git, entry(4, "Alpha", None), mail, fresh, forgotten], Vec::new());
        assert_eq!(titles(&view), ["mail", "Zeta", "Git", "Alpha", "Bank", "Beta"]);
        view.query = "git".into();
        assert_eq!(titles(&view), ["Git"]);
    }

    #[test]
    fn reload_keeps_the_selection_and_drops_tabs_of_deleted_groups() {
        let mut view = view();
        view.cycle(false);
        view.step(1);
        assert_eq!(view.selected, Some(Id([3; 16])));
        view.load(vec![entry(3, "mail", None), entry(1, "Bank", None)], Vec::new());
        assert_eq!(view.tabs(), [Tab::All]);
        assert_eq!(view.tab, 0);
        assert_eq!(view.selected, Some(Id([3; 16])));
    }

    #[test]
    fn secrets_stay_masked_until_revealed() {
        let mut view = view();
        view.item = Some(ItemView {
            entry: view.current().cloned().expect("a selection"),
            fields: vec![
                FieldView { name: field::USERNAME.into(), value: Some("bank@example.com".into()), protected: false },
                FieldView { name: field::PASSWORD.into(), value: None, protected: true },
            ],
            attachments: Vec::new(),
            history: 0,
            revision: String::new(),
            options: Vec::new(),
            markdown: false,
            passkey_added: None,
            changes: None,
            passkeys: Vec::new(),
        });
        let screen = |view: &View| {
            let mut terminal = Terminal::new(TestBackend::new(100, 20)).expect("a test terminal");
            terminal.draw(|frame| render(frame, view, None)).expect("a frame");
            let buffer = terminal.backend().buffer().clone();
            buffer.content.iter().map(|cell| cell.symbol()).collect::<String>()
        };
        let masked = screen(&view);
        assert!(masked.contains("bank@example.com"));
        assert!(masked.contains(MASK));
        assert!(!masked.contains("hunter2"));
        view.revealed.insert(field::PASSWORD.into(), Zeroizing::new("hunter2".into()));
        assert!(screen(&view).contains("hunter2"));
        assert!(!screen(&view).contains("SMS code"));
        view.sms = Some(SmsCode { code: Zeroizing::new("482913".into()), sender: "Bank".into(), received: 0, device: "Pixel".into() });
        assert!(screen(&view).contains("SMS code 482 913 from Bank"));
    }
}
