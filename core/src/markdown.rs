pub fn looks(text: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if heading(trimmed) || bullet(trimmed) || ordered(trimmed) || quote(trimmed) || fence(trimmed) || rule(trimmed) {
            return true;
        }
        if inline(trimmed) {
            return true;
        }
        if trimmed.contains('|') && lines.get(index + 1).is_some_and(|next| table_rule(next.trim())) {
            return true;
        }
    }
    false
}

fn heading(line: &str) -> bool {
    let hashes = line.chars().take_while(|character| *character == '#').count();
    (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') && !line[hashes + 1..].trim().is_empty()
}

fn bullet(line: &str) -> bool {
    ["- ", "* ", "+ "].iter().any(|marker| line.strip_prefix(marker).is_some_and(|rest| !rest.trim().is_empty()))
}

fn ordered(line: &str) -> bool {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return false;
    }
    let rest = &line[digits..];
    (rest.starts_with(". ") || rest.starts_with(") ")) && !rest[2..].trim().is_empty()
}

fn quote(line: &str) -> bool {
    line.strip_prefix("> ").is_some_and(|rest| !rest.trim().is_empty())
}

fn fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

fn rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|character| !character.is_whitespace()).collect();
    compact.len() >= 3 && (compact.chars().all(|character| character == '-') || compact.chars().all(|character| character == '*') || compact.chars().all(|character| character == '_'))
}

fn table_rule(line: &str) -> bool {
    if !line.contains('|') {
        return false;
    }
    let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
    cells.iter().all(|cell| !cell.is_empty() && cell.contains('-') && cell.chars().all(|character| character == '-' || character == ':'))
}

fn inline(line: &str) -> bool {
    delimited(line, "**") || delimited(line, "__") || delimited(line, "~~") || delimited(line, "`") || link(line) || italic(line, '*') || italic(line, '_')
}

fn delimited(line: &str, marker: &str) -> bool {
    let mut rest = line;
    while let Some(start) = rest.find(marker) {
        let after = &rest[start + marker.len()..];
        let Some(end) = after.find(marker) else {
            return false;
        };
        let inner = &after[..end];
        if !inner.trim().is_empty() && inner == inner.trim() {
            return true;
        }
        rest = &after[end + marker.len()..];
    }
    false
}

fn italic(line: &str, marker: char) -> bool {
    let characters: Vec<char> = line.chars().collect();
    let mut index = 0;
    while index < characters.len() {
        if characters[index] != marker || (index > 0 && characters[index - 1].is_alphanumeric()) {
            index += 1;
            continue;
        }
        if index + 1 >= characters.len() || characters[index + 1].is_whitespace() || characters[index + 1] == marker {
            index += 1;
            continue;
        }
        let mut end = index + 2;
        while end < characters.len() && characters[end] != marker {
            end += 1;
        }
        if end < characters.len() && !characters[end - 1].is_whitespace() && (end + 1 >= characters.len() || !characters[end + 1].is_alphanumeric()) {
            return true;
        }
        index += 1;
    }
    false
}

fn link(line: &str) -> bool {
    let Some(start) = line.find('[') else {
        return false;
    };
    let after = &line[start + 1..];
    let Some(close) = after.find(']') else {
        return false;
    };
    let target = &after[close + 1..];
    if !target.starts_with('(') {
        return false;
    }
    let Some(end) = target.find(')') else {
        return false;
    };
    !after[..close].trim().is_empty() && !target[1..end].trim().is_empty()
}

pub fn mark_task(text: &str, line: usize, done: bool) -> Option<String> {
    let mut fence: Option<&str> = None;
    for (index, (start, current)) in source_lines(text).enumerate() {
        let trimmed = current.trim();
        if let Some(open) = fence {
            if fence_marker(trimmed) == Some(open) {
                fence = None;
            }
        } else if index == line {
            let mark = start + task_mark(current)?;
            let mut marked = String::with_capacity(text.len());
            marked.push_str(&text[..mark]);
            marked.push_str(if done { "x" } else { " " });
            marked.push_str(&text[mark + 1..]);
            return Some(marked);
        } else {
            fence = fence_marker(trimmed);
        }
        if index >= line {
            return None;
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListEdit {
    pub text: String,
    pub cursor: usize,
}

pub fn continue_list(text: &str, cursor: usize) -> Option<ListEdit> {
    if cursor > text.len() || !text.is_char_boundary(cursor) {
        return None;
    }
    let start = text[..cursor].rfind('\n').map_or(0, |index| index + 1);
    let end = text[cursor..].find(['\r', '\n']).map_or(text.len(), |index| cursor + index);
    let line = &text[start..end];
    let (marker, body) = list_item(line)?;
    if cursor < start + body || in_code(&text[..start]) {
        return None;
    }
    let mut edited = String::with_capacity(text.len() + marker.len() + 1);
    edited.push_str(&text[..start]);
    if line[body..].trim().is_empty() {
        edited.push_str(&text[end..]);
        return Some(ListEdit { text: edited, cursor: start });
    }
    edited.push_str(&text[start..cursor]);
    edited.push('\n');
    edited.push_str(&marker);
    let caret = edited.len();
    edited.push_str(text[cursor..end].trim_start_matches([' ', '\t']));
    edited.push_str(&text[end..]);
    Some(ListEdit { text: edited, cursor: caret })
}

pub fn continue_list_utf16(text: &str, cursor: usize) -> Option<ListEdit> {
    let mut unit = 0;
    let at = text.char_indices().map(|(index, character)| {
        let here = (index, unit);
        unit += character.len_utf16();
        here
    });
    let byte = at.chain(std::iter::once((text.len(), text.encode_utf16().count()))).find(|(_, unit)| *unit == cursor)?.0;
    let edit = continue_list(text, byte)?;
    let cursor = edit.text[..edit.cursor].encode_utf16().count();
    Some(ListEdit { cursor, ..edit })
}

fn list_item(line: &str) -> Option<(String, usize)> {
    let content = line.trim_start_matches([' ', '\t']);
    if rule(content.trim()) {
        return None;
    }
    let indent = &line[..line.len() - content.len()];
    let (marker, after) = if content.starts_with(['-', '*', '+']) {
        (content[..1].to_string(), &content[1..])
    } else {
        let digits = content.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let delimiter = content[digits..].chars().next().filter(|delimiter| matches!(delimiter, '.' | ')'))?;
        let number: u32 = content[..digits].parse().ok()?;
        (format!("{}{delimiter}", number + 1), &content[digits + 1..])
    };
    let rest = after.trim_start_matches([' ', '\t']);
    if rest.len() == after.len() {
        return None;
    }
    let gap = &after[..after.len() - rest.len()];
    let task = rest.strip_prefix("[ ]").or_else(|| rest.strip_prefix("[x]")).or_else(|| rest.strip_prefix("[X]"));
    let (task, rest) = match task.filter(|after| after.is_empty() || after.starts_with([' ', '\t'])) {
        Some(after) => ("[ ] ", after.trim_start_matches([' ', '\t'])),
        None => ("", rest),
    };
    Some((format!("{indent}{marker}{gap}{task}"), line.len() - rest.len()))
}

fn in_code(before: &str) -> bool {
    let mut fence: Option<&str> = None;
    for (_, line) in source_lines(before) {
        let trimmed = line.trim();
        match fence {
            Some(open) if fence_marker(trimmed) == Some(open) => fence = None,
            Some(_) => {}
            None => fence = fence_marker(trimmed),
        }
    }
    fence.is_some()
}

fn source_lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut start = 0;
    let mut finished = false;
    std::iter::from_fn(move || {
        if finished {
            return None;
        }
        let rest = &text[start..];
        let line_start = start;
        match rest.find(['\r', '\n']) {
            Some(end) => {
                let skip = if rest[end..].starts_with("\r\n") { 2 } else { 1 };
                start += end + skip;
                Some((line_start, &rest[..end]))
            }
            None => {
                finished = true;
                Some((line_start, rest))
            }
        }
    })
}

fn fence_marker(line: &str) -> Option<&'static str> {
    ["```", "~~~"].into_iter().find(|marker| line.starts_with(marker))
}

fn task_mark(line: &str) -> Option<usize> {
    let content = line.trim_start();
    let body = ["- ", "* ", "+ "].iter().find_map(|marker| content.strip_prefix(marker))?;
    let task = body.trim_start();
    let rest = task.strip_prefix('[')?;
    let state = rest.chars().next().filter(|state| matches!(state, ' ' | 'x' | 'X'))?;
    let after = rest[state.len_utf8()..].strip_prefix(']')?;
    if !after.is_empty() && !after.starts_with(char::is_whitespace) {
        return None;
    }
    Some(line.len() - task.len() + 1)
}

pub const MAX_FORMAT_BYTES: usize = 60 * 1024;
const MAX_INLINE_DEPTH: usize = 8;
const MAX_INLINE_STEPS: i64 = 20_000;
const ESCAPABLE: &str = "\\`*_{}[]()#+-.!>~|";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Marker,
    Heading,
    Bold,
    Italic,
    Strike,
    Code,
    Link,
    Url,
    Task,
    Rule,
    Quote,
    TableHeader,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub style: Style,
    pub start: usize,
    pub end: usize,
}

pub fn highlights(text: &str) -> Vec<Highlight> {
    let mut found = Vec::new();
    if text.len() > MAX_FORMAT_BYTES {
        return found;
    }
    let lines: Vec<(usize, &str)> = source_lines(text).collect();
    let mut fence: Option<&str> = None;
    let mut table = false;
    let mut index = 0;
    while index < lines.len() {
        let (start, line) = lines[index];
        index += 1;
        let trimmed = line.trim();
        let lead = start + line.len() - line.trim_start().len();
        let whole = (lead, lead + trimmed.len());
        if let Some(open) = fence {
            if fence_marker(trimmed) == Some(open) {
                fence = None;
                push(&mut found, Style::Code, whole);
                push(&mut found, Style::Marker, whole);
            } else {
                push(&mut found, Style::Code, (start, start + line.len()));
            }
            continue;
        }
        if trimmed.is_empty() {
            table = false;
            continue;
        }
        if table && trimmed.contains('|') && !rule(trimmed) {
            table_row(&mut found, trimmed, lead);
            continue;
        }
        table = false;
        if let Some(open) = fence_marker(trimmed) {
            fence = Some(open);
            push(&mut found, Style::Code, whole);
            push(&mut found, Style::Marker, whole);
        } else if heading(trimmed) {
            let hashes = trimmed.chars().take_while(|character| *character == '#').count();
            push(&mut found, Style::Heading, whole);
            push(&mut found, Style::Marker, (lead, lead + hashes));
            let title = trimmed[hashes..].trim_start();
            Inline::scan(&mut found, title, lead + trimmed.len() - title.len());
        } else if rule(trimmed) {
            push(&mut found, Style::Rule, whole);
        } else if trimmed.contains('|') && lines.get(index).is_some_and(|(_, next)| table_rule(next.trim())) {
            push(&mut found, Style::TableHeader, whole);
            table_row(&mut found, trimmed, lead);
            let (next_start, next) = lines[index];
            let next_lead = next_start + next.len() - next.trim_start().len();
            push(&mut found, Style::Marker, (next_lead, next_lead + next.trim().len()));
            index += 1;
            table = true;
        } else if trimmed == ">" || trimmed.starts_with("> ") {
            push(&mut found, Style::Quote, whole);
            push(&mut found, Style::Marker, (lead, lead + 1));
            let rest = trimmed[1..].trim_start();
            Inline::scan(&mut found, rest, lead + trimmed.len() - rest.len());
        } else if let Some(marker) = list_marker(trimmed) {
            push(&mut found, Style::Marker, (lead, lead + marker));
            let mut body = trimmed[marker..].trim_start();
            if let Some(mark) = task_mark(line) {
                push(&mut found, Style::Task, (start + mark - 1, start + mark + 2));
                body = line[mark + 2..].trim();
            }
            Inline::scan(&mut found, body, lead + trimmed.len() - body.len());
        } else {
            Inline::scan(&mut found, trimmed, lead);
        }
    }
    found.sort_by_key(|highlight| highlight.start);
    found
}

pub fn highlights_utf16(text: &str) -> Vec<Highlight> {
    let found = highlights(text);
    if text.is_ascii() {
        return found;
    }
    let mut units = vec![0; text.len() + 1];
    let mut unit = 0;
    for (index, character) in text.char_indices() {
        units[index] = unit;
        unit += character.len_utf16();
    }
    units[text.len()] = unit;
    found.into_iter().map(|highlight| Highlight { start: units[highlight.start], end: units[highlight.end], ..highlight }).collect()
}

fn push(found: &mut Vec<Highlight>, style: Style, (start, end): (usize, usize)) {
    if start < end {
        found.push(Highlight { style, start, end });
    }
}

fn list_marker(line: &str) -> Option<usize> {
    if ["- ", "* ", "+ "].iter().any(|marker| line.starts_with(marker)) {
        return Some(1);
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &line[digits..];
    (rest.starts_with(". ") || rest.starts_with(") ")).then_some(digits + 1)
}

fn table_row(found: &mut Vec<Highlight>, row: &str, lead: usize) {
    let mut cell = 0;
    for (index, character) in row.char_indices() {
        if character == '|' {
            table_cell(found, &row[cell..index], lead + cell);
            push(found, Style::Marker, (lead + index, lead + index + 1));
            cell = index + 1;
        }
    }
    table_cell(found, &row[cell..], lead + cell);
}

fn table_cell(found: &mut Vec<Highlight>, cell: &str, start: usize) {
    Inline::scan(found, cell.trim(), start + cell.len() - cell.trim_start().len());
}

struct Inline<'a> {
    characters: Vec<char>,
    offsets: Vec<usize>,
    base: usize,
    budget: i64,
    found: &'a mut Vec<Highlight>,
}

impl Inline<'_> {
    fn scan(found: &mut Vec<Highlight>, text: &str, base: usize) {
        if text.is_empty() {
            return;
        }
        let mut offsets: Vec<usize> = text.char_indices().map(|(index, _)| index).collect();
        offsets.push(text.len());
        let characters: Vec<char> = text.chars().collect();
        let end = characters.len();
        Inline { characters, offsets, base, budget: MAX_INLINE_STEPS, found }.spans(0, end, 0);
    }

    fn mark(&mut self, style: Style, from: usize, to: usize) {
        push(self.found, style, (self.base + self.offsets[from], self.base + self.offsets[to]));
    }

    fn at(&self, index: usize, end: usize) -> Option<char> {
        (index < end).then(|| self.characters[index])
    }

    fn word_at(&self, index: usize, end: usize) -> bool {
        self.at(index, end).is_some_and(char::is_alphanumeric)
    }

    fn closing(&mut self, open: usize, marker: &[char], word_boundary: bool, end: usize) -> Option<usize> {
        let start = open + marker.len();
        if word_boundary && open > 0 && self.characters[open - 1].is_alphanumeric() {
            return None;
        }
        let mut index = start;
        while index + marker.len() <= end {
            self.budget -= 1;
            if self.budget < 0 {
                return None;
            }
            if self.characters[index..index + marker.len()] == *marker && self.characters[index - 1] != '\\' {
                let inner = &self.characters[start..index];
                let filled = inner.iter().any(|character| !character.is_whitespace());
                if filled && !inner[0].is_whitespace() && !inner[inner.len() - 1].is_whitespace() && (!word_boundary || !self.word_at(index + marker.len(), end)) {
                    return Some(index);
                }
            }
            index += 1;
        }
        None
    }

    fn find(&mut self, wanted: char, from: usize, end: usize) -> Option<usize> {
        for index in from..end {
            self.budget -= 1;
            if self.budget < 0 {
                return None;
            }
            if self.characters[index] == wanted {
                return Some(index);
            }
        }
        None
    }

    fn target(&mut self, open: usize, end: usize) -> Option<usize> {
        if self.at(open, end) != Some('(') {
            return None;
        }
        let mut depth = 0;
        for index in open..end {
            self.budget -= 1;
            if self.budget < 0 {
                return None;
            }
            match self.characters[index] {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(index);
                    }
                }
                _ => {}
            }
        }
        None
    }

    fn wrapped(&mut self, style: Style, open: usize, close: usize, width: usize, depth: usize) {
        self.mark(Style::Marker, open, open + width);
        self.mark(style, open + width, close);
        self.spans(open + width, close, depth + 1);
        self.mark(Style::Marker, close, close + width);
    }

    fn spans(&mut self, from: usize, end: usize, depth: usize) {
        if depth >= MAX_INLINE_DEPTH {
            return;
        }
        let mut index = from;
        while index < end {
            if self.budget <= 0 {
                return;
            }
            self.budget -= 1;
            let character = self.characters[index];
            let next = self.at(index + 1, end);
            if character == '\\' && next.is_some_and(|next| ESCAPABLE.contains(next)) {
                self.mark(Style::Marker, index, index + 1);
                index += 2;
            } else if character == '`' {
                let run = self.characters[index..end].iter().take_while(|character| **character == '`').count();
                let marker = vec!['`'; run];
                match self.closing(index, &marker, false, end) {
                    Some(close) => {
                        self.mark(Style::Code, index, close + run);
                        self.mark(Style::Marker, index, index + run);
                        self.mark(Style::Marker, close, close + run);
                        index = close + run;
                    }
                    None => index += run,
                }
            } else if (character == '*' || character == '_') && next == Some(character) {
                match self.closing(index, &[character, character], character == '_', end) {
                    Some(close) => {
                        self.wrapped(Style::Bold, index, close, 2, depth);
                        index = close + 2;
                    }
                    None => index += 2,
                }
            } else if character == '~' && next == Some('~') {
                match self.closing(index, &['~', '~'], false, end) {
                    Some(close) => {
                        self.wrapped(Style::Strike, index, close, 2, depth);
                        index = close + 2;
                    }
                    None => index += 2,
                }
            } else if character == '[' || (character == '!' && next == Some('[')) {
                let label = if character == '!' { index + 2 } else { index + 1 };
                let link = self.find(']', label, end).and_then(|close| self.target(close + 1, end).map(|stop| (close, stop)));
                let named = link.is_some_and(|(close, stop)| character == '!' || self.characters[close + 2..stop].iter().any(|character| !character.is_whitespace()));
                match link.filter(|_| named) {
                    Some((close, stop)) => {
                        self.mark(Style::Link, label, close);
                        self.mark(Style::Marker, index, label);
                        if character == '[' {
                            self.spans(label, close, depth + 1);
                        }
                        self.mark(Style::Marker, close, close + 2);
                        self.mark(Style::Url, close + 2, stop);
                        self.mark(Style::Marker, stop, stop + 1);
                        index = stop + 1;
                    }
                    None => index += 1,
                }
            } else if character == '*' || character == '_' {
                match self.closing(index, &[character], true, end) {
                    Some(close) => {
                        self.wrapped(Style::Italic, index, close, 1, depth);
                        index = close + 1;
                    }
                    None => index += 1,
                }
            } else {
                index += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_constructs_are_detected() {
        for text in [
            "# Plan\nbuy milk",
            "## Notes",
            "- one\n- two",
            "* one",
            "+ one",
            "- [ ] task\n- [x] done",
            "1. first\n2. second",
            "> quoted",
            "```\ncode\n```",
            "some **bold** text",
            "some __bold__ text",
            "some *italic* text",
            "some _italic_ text",
            "some `code` text",
            "a [link](https://example.com) here",
            "![logo](https://example.com/logo.png)",
            "~~gone~~",
            "| a | b |\n| --- | --- |\n| 1 | 2 |",
            "a | b\n--- | ---",
            "---",
        ] {
            assert!(looks(text), "{text:?}");
        }
        assert!(!looks("Hello, your Wi-Fi password is on the router."), "single sentence with - is not markdown");
    }

    #[test]
    fn the_shared_fixture_set_agrees_with_the_android_renderer() {
        for line in include_str!("../tests/fixtures/markdown_looks.txt").lines() {
            let Some((expected, text)) = line.split_once('\t') else { continue };
            let text = text.replace("\\n", "\n");
            assert_eq!(looks(&text), expected == "1", "{text:?}");
        }
    }

    #[test]
    fn marking_a_task_changes_only_its_box() {
        let note = "# Trip\r\n- [ ] Passport\r\n  * [x] Visa  \n+ [X]\n- [ ]tickets\n1. [ ] numbered\n> - [ ] quoted\n-   [ ] spaced";
        assert_eq!(mark_task(note, 1, true).unwrap(), note.replacen("- [ ] Passport", "- [x] Passport", 1));
        assert_eq!(mark_task(note, 2, false).unwrap(), note.replacen("* [x] Visa", "* [ ] Visa", 1));
        assert_eq!(mark_task(note, 3, false).unwrap(), note.replacen("+ [X]", "+ [ ]", 1), "an empty task can be cleared");
        assert_eq!(mark_task(note, 3, true).unwrap(), note.replacen("+ [X]", "+ [x]", 1));
        assert_eq!(mark_task(note, 7, true).unwrap(), note.replacen("-   [ ] spaced", "-   [x] spaced", 1));
        for line in [0, 4, 5, 6, 8, 100] {
            assert_eq!(mark_task(note, line, true), None, "line {line} is not a task");
        }
        let lone_returns = "- [ ] one\r- [ ] two";
        assert_eq!(mark_task(lone_returns, 1, true).unwrap(), "- [ ] one\r- [x] two", "a lone carriage return ends a line as in the renderers");
    }

    #[test]
    fn the_shared_task_fixtures_name_the_lines_the_renderers_show_as_boxes() {
        for case in include_str!("../tests/fixtures/markdown_tasks.txt").lines() {
            let Some((expected, text)) = case.split_once('\t') else { continue };
            let text = text.replace("\\r", "\r").replace("\\n", "\n");
            let expected: Vec<usize> = expected.split(',').filter(|line| !line.is_empty()).map(|line| line.parse().unwrap()).collect();
            let found: Vec<usize> = (0..=text.len()).filter(|line| mark_task(&text, *line, true).is_some()).collect();
            assert_eq!(found, expected, "{text:?}");
        }
    }

    #[test]
    fn tasks_inside_code_blocks_are_never_marked() {
        let note = "```\n- [ ] code\n```\n- [ ] real\n~~~\n- [ ] tilde\n```\n- [ ] still code\n~~~\n- [ ] after\n```\n- [ ] open";
        assert_eq!(mark_task(note, 1, true), None);
        assert_eq!(mark_task(note, 3, true).unwrap(), note.replacen("- [ ] real", "- [x] real", 1));
        assert_eq!(mark_task(note, 5, true), None);
        assert_eq!(mark_task(note, 7, true), None, "a different fence does not close the block");
        assert_eq!(mark_task(note, 9, true).unwrap(), note.replacen("- [ ] after", "- [x] after", 1));
        assert_eq!(mark_task(note, 11, true), None, "an unclosed fence runs to the end");
    }

    #[test]
    fn plain_notes_stay_plain() {
        for text in [
            "",
            "Buy milk",
            "5 * 3 = 15",
            "2 * 3 * 4",
            "file_name_with_underscores",
            "user@example.com",
            "call me at 12:30",
            "line one\nline two",
            "C:\\Users\\me",
            "https://example.com",
            "a - b",
            "-5 degrees",
            "#hashtag",
            "a | b",
            "[draft] something",
            "[not a link] (here)",
            "`unclosed",
            "cost: $5 * item",
            "under_score_here and more",
        ] {
            assert!(!looks(text), "{text:?}");
        }
    }

    fn styled(text: &str) -> Vec<(Style, &str)> {
        highlights(text).into_iter().map(|highlight| (highlight.style, &text[highlight.start..highlight.end])).collect()
    }

    fn has(text: &str, wanted: &[(Style, &str)]) {
        let found = styled(text);
        for pair in wanted {
            assert!(found.contains(pair), "{pair:?} missing in {text:?}: {found:?}");
        }
    }

    #[test]
    fn every_construct_is_highlighted_with_its_markers() {
        let note = "# Trip **to** Rome\n---\n- [ ] Passport\n  * [x] *Visa*\n1. Book `tour`\n> Bring ~~cash~~ water\n```js\nlet a = **1**;\n```\n| City | Day |\n|---|:-:|\n| Rome | [map](https://maps.example.com) |\nsee ![logo](logo.png) and \\*not\\* __this__";
        has(note, &[
            (Style::Heading, "# Trip **to** Rome"),
            (Style::Marker, "#"),
            (Style::Bold, "to"),
            (Style::Marker, "**"),
            (Style::Rule, "---"),
            (Style::Marker, "-"),
            (Style::Task, "[ ]"),
            (Style::Marker, "*"),
            (Style::Task, "[x]"),
            (Style::Italic, "Visa"),
            (Style::Marker, "1."),
            (Style::Code, "`tour`"),
            (Style::Marker, "`"),
            (Style::Quote, "> Bring ~~cash~~ water"),
            (Style::Marker, ">"),
            (Style::Strike, "cash"),
            (Style::Code, "```js"),
            (Style::Marker, "```js"),
            (Style::Code, "let a = **1**;"),
            (Style::Code, "```"),
            (Style::TableHeader, "| City | Day |"),
            (Style::Marker, "|"),
            (Style::Marker, "|---|:-:|"),
            (Style::Link, "map"),
            (Style::Marker, "["),
            (Style::Marker, "]("),
            (Style::Url, "https://maps.example.com"),
            (Style::Marker, ")"),
            (Style::Marker, "!["),
            (Style::Link, "logo"),
            (Style::Url, "logo.png"),
            (Style::Marker, "\\"),
            (Style::Bold, "this"),
        ]);
        let found = styled(note);
        assert!(!found.contains(&(Style::Bold, "**1**")), "nothing inside a code block is parsed");
        assert!(!found.iter().any(|(style, text)| *style == Style::Italic && text.contains("not")), "escaped markers stay literal");
    }

    #[test]
    fn highlights_are_ordered_from_outer_to_inner() {
        let found = highlights("**bold *both* bold**");
        let bold = found.iter().position(|highlight| highlight.style == Style::Bold).unwrap();
        let italic = found.iter().position(|highlight| highlight.style == Style::Italic).unwrap();
        assert!(bold < italic, "an inner style comes after the one around it, so it wins when they are layered");
        assert_eq!(styled("~~old~~")[1], (Style::Strike, "old"), "a style covers the words, its markers stay plain markers");
        assert_eq!(found.last().unwrap().style, Style::Marker, "the closing marker comes last");
    }

    #[test]
    fn task_boxes_sit_on_the_lines_the_core_marks() {
        for case in include_str!("../tests/fixtures/markdown_tasks.txt").lines() {
            let Some((expected, text)) = case.split_once('\t') else { continue };
            let text = text.replace("\\r", "\r").replace("\\n", "\n");
            let expected: Vec<usize> = expected.split(',').filter(|line| !line.is_empty()).map(|line| line.parse().unwrap()).collect();
            let starts: Vec<usize> = source_lines(&text).map(|(start, _)| start).collect();
            let lines: Vec<usize> = highlights(&text)
                .iter()
                .filter(|highlight| highlight.style == Style::Task)
                .map(|highlight| starts.iter().rposition(|start| *start <= highlight.start).unwrap())
                .collect();
            assert_eq!(lines, expected, "{text:?}");
        }
    }

    #[test]
    fn unfinished_syntax_stays_plain_while_typing() {
        for text in ["**bold", "*it", "`code", "~~gone", "[link](https://exa", "[link]", "![logo](", "#", "# ", "#nospace", "-", "- [", "- [x", "1.", "|", "\\"] {
            let found = styled(text);
            assert!(found.iter().all(|(style, _)| *style == Style::Marker), "{text:?} gives only markers at most: {found:?}");
        }
        assert_eq!(styled("- [x"), vec![(Style::Marker, "-")]);
        assert_eq!(styled("> "), vec![(Style::Quote, ">"), (Style::Marker, ">")], "an empty quote is still a quote, as in the renderers");
        let opened = styled("```\nlet a = 1;\n# not a heading");
        assert_eq!(opened.last(), Some(&(Style::Code, "# not a heading")), "an open fence runs to the end like in the renderers");
    }

    #[test]
    fn typing_a_line_never_restyles_the_lines_above_it() {
        let note = "# Plan\n- [ ] Pack *the* bag\n> **Remember** water\n1. Call [Anna](tel:123)\nPlain `words` and ~~more~~ here\n---\nДоброе **утро** 日本語 *テスト*";
        let full = highlights(note);
        for (cut, _) in note.char_indices().skip(1) {
            let typed = &note[..cut];
            let line_start = typed.rfind('\n').map_or(0, |at| at + 1);
            let before: Vec<Highlight> = highlights(typed).into_iter().filter(|highlight| highlight.end <= line_start).collect();
            let expected: Vec<Highlight> = full.iter().copied().filter(|highlight| highlight.end <= line_start).collect();
            assert_eq!(before, expected, "typing {typed:?}");
            for highlight in highlights(typed) {
                assert!(highlight.start < highlight.end && typed.is_char_boundary(highlight.start) && typed.is_char_boundary(highlight.end), "{highlight:?} in {typed:?}");
            }
        }
    }

    #[test]
    fn unicode_and_line_endings_keep_ranges_on_characters() {
        assert_eq!(styled("# Привет **мир**\r\n- [x] 日本語 `код`\r> цитата"), vec![
            (Style::Heading, "# Привет **мир**"),
            (Style::Marker, "#"),
            (Style::Marker, "**"),
            (Style::Bold, "мир"),
            (Style::Marker, "**"),
            (Style::Marker, "-"),
            (Style::Task, "[x]"),
            (Style::Code, "`код`"),
            (Style::Marker, "`"),
            (Style::Marker, "`"),
            (Style::Quote, "> цитата"),
            (Style::Marker, ">"),
        ]);
        let emoji = "😀 **мир**";
        let units: Vec<(Style, usize, usize)> = highlights_utf16(emoji).iter().map(|highlight| (highlight.style, highlight.start, highlight.end)).collect();
        assert_eq!(units, vec![(Style::Marker, 3, 5), (Style::Bold, 5, 8), (Style::Marker, 8, 10)], "clients get UTF-16 positions, an emoji counts twice");
        assert_eq!(highlights_utf16("**a**"), highlights("**a**"));
    }

    #[test]
    fn long_notes_highlight_fast_and_oversized_ones_stay_plain() {
        let line = "- [ ] **Pack** the *bag* with `gear` and [map](https://example.com) | x\n";
        let note = line.repeat(MAX_FORMAT_BYTES / line.len());
        let started = std::time::Instant::now();
        let found = highlights_utf16(&note);
        assert!(started.elapsed() < std::time::Duration::from_millis(500), "a full-size note takes {:?}", started.elapsed());
        assert_eq!(found.iter().filter(|highlight| highlight.style == Style::Task).count(), MAX_FORMAT_BYTES / line.len());
        let walls = ["*_`[".repeat(MAX_FORMAT_BYTES / 4), format!("{}\n", "**_~~[a](".repeat(140)).repeat(MAX_FORMAT_BYTES / 1270)];
        for wall in walls {
            let started = std::time::Instant::now();
            highlights(&wall);
            assert!(started.elapsed() < std::time::Duration::from_secs(1), "a wall of markers takes {:?}", started.elapsed());
        }
        assert!(highlights(&"# a\n".repeat(MAX_FORMAT_BYTES / 4 + 1)).is_empty(), "notes too long to format are not highlighted either");
    }

    #[test]
    fn enter_continues_a_list_item_with_the_same_indent() {
        let enter = |text: &str| continue_list(text, text.len()).map(|edit| (edit.text, edit.cursor));
        assert_eq!(enter("- milk"), Some(("- milk\n- ".into(), 9)));
        assert_eq!(enter("* milk"), Some(("* milk\n* ".into(), 9)));
        assert_eq!(enter("+ milk"), Some(("+ milk\n+ ".into(), 9)));
        assert_eq!(enter("  - nested"), Some(("  - nested\n  - ".into(), 15)));
        assert_eq!(enter("\t* tabbed"), Some(("\t* tabbed\n\t* ".into(), 13)));
        assert_eq!(enter("- [x] packed"), Some(("- [x] packed\n- [ ] ".into(), 19)));
        assert_eq!(enter("- [X] packed"), Some(("- [X] packed\n- [ ] ".into(), 19)));
        assert_eq!(enter("* [ ] todo"), Some(("* [ ] todo\n* [ ] ".into(), 17)));
        assert_eq!(enter("3. third"), Some(("3. third\n4. ".into(), 12)));
        assert_eq!(enter("9) ninth"), Some(("9) ninth\n10) ".into(), 13)));
        assert_eq!(enter("   12. deep"), Some(("   12. deep\n   13. ".into(), 19)));
        assert_eq!(enter("1. [x] done"), Some(("1. [x] done\n2. [ ] ".into(), 19)));
        assert_eq!(enter("-   wide"), Some(("-   wide\n-   ".into(), 13)), "the gap after the marker is kept");
        assert_eq!(enter("1.\tfirst"), Some(("1.\tfirst\n2.\t".into(), 12)));
        assert_eq!(enter("- [x]   packed"), Some(("- [x]   packed\n- [ ] ".into(), 21)));
        assert_eq!(continue_list("# Trip\n- passport\nnotes", 17), Some(ListEdit { text: "# Trip\n- passport\n- \nnotes".into(), cursor: 20 }));
    }

    #[test]
    fn enter_gives_what_the_desktop_editor_gave_before_the_core_owned_it() {
        for (text, expected) in [
            ("- milk", "- milk\n- "),
            ("- milk\n- ", "- milk\n"),
            ("1. first", "1. first\n2. "),
            ("- [x] passport", "- [x] passport\n- [ ] "),
            ("  * nested", "  * nested\n  * "),
        ] {
            assert_eq!(continue_list(text, text.len()).unwrap().text, expected, "{text:?}");
        }
        assert_eq!(continue_list("plain line", 10), None, "other text gets the editor's plain new line");
    }

    #[test]
    fn enter_in_the_middle_splits_the_item_and_leaves_other_lines_alone() {
        let text = "# Trip\n- passport visa\n- tickets";
        let edit = continue_list(text, 17).unwrap();
        assert_eq!(edit.text, "# Trip\n- passport\n- visa\n- tickets");
        assert_eq!(&edit.text[edit.cursor..], "visa\n- tickets");
        let edit = continue_list("- [x] a b", 7).unwrap();
        assert_eq!((edit.text.as_str(), edit.cursor), ("- [x] a\n- [ ] b", 14));
        let edit = continue_list("- milk\r\n- bread", 6).unwrap();
        assert_eq!(edit.text, "- milk\n- \r\n- bread", "a CRLF line keeps its own ending");
    }

    #[test]
    fn enter_on_an_empty_item_removes_its_marker() {
        for (text, expected, cursor) in [
            ("- milk\n- ", "- milk\n", 7),
            ("- milk\n- [ ] ", "- milk\n", 7),
            ("- milk\n- [ ]", "- milk\n", 7),
            ("1. one\n2. ", "1. one\n", 7),
            ("- milk\n  - \n- bread", "- milk\n\n- bread", 7),
            ("- ", "", 0),
            ("- milk\n-   ", "- milk\n", 7),
            ("- milk\n- [x]  ", "- milk\n", 7),
        ] {
            let edit = continue_list(text, text.find("\n- bread").unwrap_or(text.len())).unwrap();
            assert_eq!((edit.text.as_str(), edit.cursor), (expected, cursor), "{text:?}");
        }
    }

    #[test]
    fn enter_outside_a_list_item_is_left_to_the_editor() {
        for (text, cursor) in [
            ("plain text", 10),
            ("", 0),
            ("-", 1),
            ("-milk", 5),
            ("1.milk", 6),
            ("**bold**", 8),
            ("---", 3),
            ("- - -", 5),
            ("* * *", 5),
            ("1234567890. too long", 20),
            ("> - quoted", 10),
            ("- milk", 0),
            ("- milk", 1),
            ("  - milk", 2),
            ("- [ ] milk", 4),
            ("```\n- not a list\n", 16),
            ("~~~\n- not a list", 16),
            ("- milk", 7),
            ("- é", 3),
        ] {
            assert_eq!(continue_list(text, cursor), None, "{text:?} at {cursor}");
        }
        assert!(continue_list("```\ncode\n```\n- list", 19).is_some(), "a closed fence ends the code block");
        assert!(continue_list("```\ncode\n~~~\n- list", 19).is_none(), "only the same fence closes it");
    }

    #[test]
    fn the_utf16_cursor_counts_like_android_and_qt() {
        let text = "- 🎉 party";
        let edit = continue_list_utf16(text, text.encode_utf16().count()).unwrap();
        assert_eq!(edit.text, "- 🎉 party\n- ");
        assert_eq!(edit.cursor, edit.text.encode_utf16().count());
        let edit = continue_list_utf16("- é 🎉 a", 3).unwrap();
        assert_eq!((edit.text.as_str(), edit.cursor), ("- é\n- 🎉 a", 6));
        assert_eq!(continue_list_utf16("- 🎉", 3), None, "a cursor inside a surrogate pair is refused");
        assert_eq!(continue_list_utf16("- milk", 7), None);
    }
}
