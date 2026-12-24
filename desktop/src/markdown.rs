use serde_json::{Value, json};

const MAX_RENDER_BYTES: usize = 60 * 1024;
const MAX_INLINE_DEPTH: usize = 8;
const MAX_INLINE_STEPS: i64 = 20_000;
const MAX_LIST_LEVEL: usize = 8;
const MAX_PIECES: usize = 1500;
const MAX_COLUMNS: usize = 16;
const HEAD_CHARS: usize = 4000;
const ESCAPABLE: &str = "\\`*_{}[]()#+-.!>~|";

#[derive(Clone, Debug, PartialEq)]
enum Span {
    Text(String),
    Bold(Vec<Span>),
    Italic(Vec<Span>),
    Strike(Vec<Span>),
    Code(String),
    Link(Vec<Span>, String),
    Image(String),
}

#[derive(Clone, Debug, PartialEq)]
struct ListItem {
    spans: Vec<Span>,
    checked: Option<bool>,
    level: usize,
    ordered: bool,
    number: Option<u64>,
    line: usize,
}

#[derive(Clone, Debug, PartialEq)]
enum Block {
    Heading(usize, Vec<Span>),
    Paragraph(Vec<Span>),
    List(Vec<ListItem>),
    Quote(Vec<Span>),
    Code(String),
    Table(Vec<Vec<Span>>, Vec<Vec<Vec<Span>>>),
    Rule,
}

struct Marker {
    ordered: bool,
    content: String,
    level: usize,
    number: Option<u64>,
}

pub fn too_large(source: &str) -> bool {
    source.len() > MAX_RENDER_BYTES
}

fn pieces(blocks: &[Block]) -> usize {
    blocks
        .iter()
        .map(|block| match block {
            Block::List(items) => items.len(),
            Block::Table(headers, rows) => (rows.len() + 1) * headers.len().max(1),
            _ => 1,
        })
        .sum()
}

fn structured(source: &str) -> Option<Vec<Block>> {
    if too_large(source) {
        return None;
    }
    let blocks = parse(source);
    let wide = blocks.iter().any(|block| matches!(block, Block::Table(headers, _) if headers.len() > MAX_COLUMNS));
    (!wide && pieces(&blocks) <= MAX_PIECES).then_some(blocks)
}

fn parse(source: &str) -> Vec<Block> {
    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            index += 1;
            continue;
        }
        if let Some(fence) = fence_of(trimmed) {
            let mut body = Vec::new();
            index += 1;
            while index < lines.len() && fence_of(lines[index].trim()) != Some(fence) {
                body.push(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            blocks.push(Block::Code(body.join("\n")));
            continue;
        }
        if let Some((level, title)) = heading_of(trimmed) {
            blocks.push(Block::Heading(level, inline(title)));
            index += 1;
            continue;
        }
        if is_rule(trimmed) {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }
        if starts_table(&lines, index) {
            let headers = table_cells(line);
            index += 2;
            let mut rows = Vec::new();
            while index < lines.len() {
                let row = lines[index].trim();
                if row.is_empty() || !row.contains('|') || is_rule(row) {
                    break;
                }
                rows.push(table_cells(row));
                index += 1;
            }
            let columns = rows.iter().map(Vec::len).chain([headers.len()]).max().unwrap_or_default();
            let fit = |mut cells: Vec<Vec<Span>>| {
                cells.resize(columns, Vec::new());
                cells
            };
            blocks.push(Block::Table(fit(headers), rows.into_iter().map(fit).collect()));
            continue;
        }
        if quote_start(trimmed) {
            let mut quoted = Vec::new();
            while index < lines.len() && quote_start(lines[index].trim()) {
                let current = lines[index].trim();
                quoted.push(if current == ">" { "" } else { current[1..].trim_start() });
                index += 1;
            }
            blocks.push(Block::Quote(inline(&quoted.join("\n"))));
            continue;
        }
        if let Some(first) = list_marker(line) {
            let mut items: Vec<(Marker, usize, Vec<String>)> = Vec::new();
            while index < lines.len() {
                let current = lines[index];
                let current_trimmed = current.trim();
                if current_trimmed.is_empty() {
                    let next = lines.get(index + 1).and_then(|next| list_marker(next));
                    if next.is_some_and(|next| next.ordered == first.ordered || next.level != first.level) {
                        index += 1;
                        continue;
                    }
                    break;
                }
                if let Some(marker) = list_marker(current) {
                    if marker.level == first.level && marker.ordered != first.ordered {
                        break;
                    }
                    let content = marker.content.clone();
                    items.push((marker, index, vec![content]));
                    index += 1;
                    continue;
                }
                if heading_of(current_trimmed).is_some() || fence_of(current_trimmed).is_some() || is_rule(current_trimmed) || quote_start(current_trimmed) {
                    break;
                }
                let Some(last) = items.last_mut() else {
                    break;
                };
                last.2.push(current_trimmed.to_owned());
                index += 1;
            }
            let parsed = items
                .into_iter()
                .map(|(marker, line, body)| {
                    let text = body.join("\n").trim().to_owned();
                    let (checked, text) = if marker.ordered { (None, text) } else { task(&text).map_or((None, text.clone()), |(done, rest)| (Some(done), rest)) };
                    ListItem { spans: inline(&text), checked, level: marker.level, ordered: marker.ordered, number: marker.number, line }
                })
                .collect();
            blocks.push(Block::List(parsed));
            continue;
        }
        let mut paragraph = Vec::new();
        while index < lines.len() {
            let current = lines[index];
            let current_trimmed = current.trim();
            if current_trimmed.is_empty()
                || heading_of(current_trimmed).is_some()
                || fence_of(current_trimmed).is_some()
                || is_rule(current_trimmed)
                || quote_start(current_trimmed)
                || list_marker(current).is_some()
                || starts_table(&lines, index)
            {
                break;
            }
            paragraph.push(current_trimmed);
            index += 1;
        }
        blocks.push(Block::Paragraph(inline(&paragraph.join("\n"))));
    }
    blocks
}

fn starts_table(lines: &[&str], index: usize) -> bool {
    lines[index].trim().contains('|') && lines.get(index + 1).is_some_and(|next| is_table_rule(next.trim()))
}

fn fence_of(line: &str) -> Option<&'static str> {
    ["```", "~~~"].into_iter().find(|fence| line.starts_with(fence))
}

fn heading_of(line: &str) -> Option<(usize, &str)> {
    let hashes = line.chars().take_while(|character| *character == '#').count();
    if !(1..=6).contains(&hashes) || !line[hashes..].starts_with(' ') {
        return None;
    }
    let title = line[hashes..].trim();
    (!title.is_empty()).then_some((hashes, title))
}

fn is_rule(line: &str) -> bool {
    let compact: Vec<char> = line.chars().filter(|character| !character.is_whitespace()).collect();
    compact.len() >= 3 && ['-', '*', '_'].iter().any(|mark| compact.iter().all(|character| character == mark))
}

fn quote_start(line: &str) -> bool {
    line == ">" || line.starts_with("> ")
}

fn list_marker(line: &str) -> Option<Marker> {
    let indent: usize = line.chars().take_while(|character| *character == ' ' || *character == '\t').map(|character| if character == '\t' { 4 } else { 1 }).sum();
    let level = (indent / 2).min(MAX_LIST_LEVEL);
    let trimmed = line.trim_start();
    if let Some(content) = ["- ", "* ", "+ "].iter().find_map(|marker| trimmed.strip_prefix(marker)) {
        return Some(Marker { ordered: false, content: content.to_owned(), level, number: None });
    }
    let digits = trimmed.chars().take_while(char::is_ascii_digit).count();
    if digits == 0 || digits > 9 {
        return None;
    }
    let rest = &trimmed[digits..];
    let content = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "))?;
    Some(Marker { ordered: true, content: content.to_owned(), level, number: trimmed[..digits].parse().ok() })
}

fn task(text: &str) -> Option<(bool, String)> {
    let rest = text.strip_prefix('[')?;
    let mut characters = rest.chars();
    let done = match characters.next()? {
        ' ' => false,
        'x' | 'X' => true,
        _ => return None,
    };
    let rest = characters.as_str().strip_prefix(']')?;
    if rest.is_empty() {
        return Some((done, String::new()));
    }
    rest.starts_with(char::is_whitespace).then(|| (done, rest.trim_start().to_owned()))
}

fn is_table_rule(line: &str) -> bool {
    line.contains('|')
        && line.trim_matches('|').split('|').map(str::trim).all(|cell| !cell.is_empty() && cell.contains('-') && cell.chars().all(|character| character == '-' || character == ':'))
}

fn table_cells(line: &str) -> Vec<Vec<Span>> {
    line.trim().trim_matches('|').split('|').map(|cell| inline(cell.trim())).collect()
}

fn inline(text: &str) -> Vec<Span> {
    let characters: Vec<char> = text.chars().collect();
    let mut budget = MAX_INLINE_STEPS;
    parse_inline(&characters, 0, &mut budget)
}

fn starts_with_at(text: &[char], marker: &[char], index: usize) -> bool {
    text.get(index..index + marker.len()) == Some(marker)
}

fn alphanumeric_at(text: &[char], index: usize) -> bool {
    text.get(index).is_some_and(|character| character.is_alphanumeric())
}

fn delimited(text: &[char], marker_start: usize, marker: &[char], word_boundary: bool, budget: &mut i64) -> Option<usize> {
    let start = marker_start + marker.len();
    if word_boundary && marker_start > 0 && alphanumeric_at(text, marker_start - 1) {
        return None;
    }
    let mut index = start;
    while index + marker.len() <= text.len() {
        *budget -= 1;
        if *budget < 0 {
            return None;
        }
        if starts_with_at(text, marker, index) && text[index - 1] != '\\' {
            let inner = &text[start..index];
            let after = index + marker.len();
            let next_ok = !word_boundary || !alphanumeric_at(text, after);
            let blank = inner.iter().all(|character| character.is_whitespace());
            if !blank && !inner[0].is_whitespace() && !inner[inner.len() - 1].is_whitespace() && next_ok {
                return Some(index);
            }
        }
        index += 1;
    }
    None
}

fn find_char(text: &[char], wanted: char, from: usize, budget: &mut i64) -> Option<usize> {
    for (index, character) in text.iter().enumerate().skip(from) {
        *budget -= 1;
        if *budget < 0 {
            return None;
        }
        if *character == wanted {
            return Some(index);
        }
    }
    None
}

fn parse_target(text: &[char], start: usize, budget: &mut i64) -> Option<(String, usize)> {
    if text.get(start) != Some(&'(') {
        return None;
    }
    let mut depth = 0;
    for (index, character) in text.iter().enumerate().skip(start) {
        *budget -= 1;
        if *budget < 0 {
            return None;
        }
        match character {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((text[start + 1..index].iter().collect::<String>().trim().to_owned(), index + 1));
                }
            }
            _ => {}
        }
    }
    None
}

fn parse_inline(text: &[char], depth: usize, budget: &mut i64) -> Vec<Span> {
    if depth >= MAX_INLINE_DEPTH {
        return vec![Span::Text(text.iter().collect())];
    }
    let mut spans = Vec::new();
    let mut literal = String::new();
    let flush = |literal: &mut String, spans: &mut Vec<Span>| {
        if !literal.is_empty() {
            spans.push(Span::Text(std::mem::take(literal)));
        }
    };
    let mut index = 0;
    while index < text.len() {
        if *budget <= 0 {
            literal.extend(&text[index..]);
            break;
        }
        *budget -= 1;
        let character = text[index];
        let next = text.get(index + 1).copied();
        if character == '\\' && next.is_some_and(|next| ESCAPABLE.contains(next)) {
            literal.push(text[index + 1]);
            index += 2;
        } else if character == '`' {
            let run = text[index..].iter().take_while(|character| **character == '`').count();
            let marker = vec!['`'; run];
            match delimited(text, index, &marker, false, budget) {
                Some(close) => {
                    flush(&mut literal, &mut spans);
                    let code: String = text[index + run..close].iter().collect();
                    spans.push(Span::Code(code.split_whitespace().collect::<Vec<_>>().join(" ")));
                    index = close + run;
                }
                None => {
                    literal.extend(&marker);
                    index += run;
                }
            }
        } else if (character == '*' || character == '_') && next == Some(character) {
            let marker = [character, character];
            match delimited(text, index, &marker, character == '_', budget) {
                Some(close) => {
                    flush(&mut literal, &mut spans);
                    spans.push(Span::Bold(parse_inline(&text[index + 2..close], depth + 1, budget)));
                    index = close + 2;
                }
                None => {
                    literal.extend(&marker);
                    index += 2;
                }
            }
        } else if character == '~' && next == Some('~') {
            match delimited(text, index, &['~', '~'], false, budget) {
                Some(close) => {
                    flush(&mut literal, &mut spans);
                    spans.push(Span::Strike(parse_inline(&text[index + 2..close], depth + 1, budget)));
                    index = close + 2;
                }
                None => {
                    literal.push_str("~~");
                    index += 2;
                }
            }
        } else if character == '!' && next == Some('[') {
            let close = find_char(text, ']', index + 2, budget);
            match close.and_then(|close| parse_target(text, close + 1, budget).map(|target| (close, target))) {
                Some((close, (_, end))) => {
                    flush(&mut literal, &mut spans);
                    spans.push(Span::Image(text[index + 2..close].iter().collect()));
                    index = end;
                }
                None => {
                    literal.push('!');
                    index += 1;
                }
            }
        } else if character == '[' {
            let close = find_char(text, ']', index + 1, budget);
            match close.and_then(|close| parse_target(text, close + 1, budget).map(|target| (close, target))) {
                Some((close, (target, end))) if !target.trim().is_empty() => {
                    flush(&mut literal, &mut spans);
                    spans.push(Span::Link(parse_inline(&text[index + 1..close], depth + 1, budget), target));
                    index = end;
                }
                _ => {
                    literal.push('[');
                    index += 1;
                }
            }
        } else if character == '*' || character == '_' {
            match delimited(text, index, &[character], true, budget) {
                Some(close) => {
                    flush(&mut literal, &mut spans);
                    spans.push(Span::Italic(parse_inline(&text[index + 1..close], depth + 1, budget)));
                    index = close + 1;
                }
                None => {
                    literal.push(character);
                    index += 1;
                }
            }
        } else {
            literal.push(character);
            index += 1;
        }
    }
    flush(&mut literal, &mut spans);
    spans
}

fn image_label(alt: &str) -> String {
    if alt.trim().is_empty() { crate::native::tr("Image") } else { crate::native::trn("Image: %1", &[alt]) }
}

fn plain_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| match span {
            Span::Text(text) | Span::Code(text) => text.clone(),
            Span::Bold(inner) | Span::Italic(inner) | Span::Strike(inner) => plain_spans(inner),
            Span::Link(inner, url) => {
                let label = plain_spans(inner);
                let label = label.trim();
                if label.is_empty() || label == url { url.clone() } else { format!("{label} ({url})") }
            }
            Span::Image(alt) => format!("[{}]", image_label(alt)),
        })
        .collect()
}

pub fn plain_text(source: &str) -> String {
    let Some(blocks) = structured(source) else {
        return source.to_owned();
    };
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Heading(_, spans) | Block::Paragraph(spans) | Block::Quote(spans) => Some(plain_spans(spans)),
            Block::List(items) => Some(
                items
                    .iter()
                    .map(|item| {
                        let indent = "  ".repeat(item.level);
                        let prefix = match item.checked {
                            Some(true) => "\u{2611} ".to_owned(),
                            Some(false) => "\u{2610} ".to_owned(),
                            None if item.ordered => format!("{}. ", item.number.unwrap_or(1)),
                            None => "\u{2022} ".to_owned(),
                        };
                        let continuation = format!("\n{indent}{}", " ".repeat(prefix.chars().count()));
                        format!("{indent}{prefix}{}", plain_spans(&item.spans).replace('\n', &continuation))
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Block::Code(text) => Some(text.clone()),
            Block::Table(headers, rows) => Some(
                std::iter::once(headers)
                    .chain(rows)
                    .map(|row| row.iter().map(|cell| plain_spans(cell)).collect::<Vec<_>>().join("  "))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Block::Rule => None,
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub fn link_target(raw: &str) -> Option<String> {
    let target = raw.trim();
    if target.is_empty() {
        return None;
    }
    let scheme_end = target.find(':').filter(|&end| {
        let name = &target[..end];
        name.starts_with(|character: char| character.is_ascii_alphabetic())
            && name.chars().all(|character| character.is_ascii_alphanumeric() || "+.-".contains(character))
    });
    let Some(end) = scheme_end else {
        return Some(format!("https://{target}"));
    };
    let name = target[..end].to_ascii_lowercase();
    let rest = &target[end + 1..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let port = !rest.starts_with("//") && digits > 0 && rest[digits..].chars().next().is_none_or(|next| "/?#".contains(next));
    Some(if port && (name.contains('.') || name == "localhost") { format!("https://{target}") } else { target.to_owned() })
}

pub fn can_open(target: &str) -> bool {
    let target = target.trim().to_ascii_lowercase();
    target.starts_with("http://") || target.starts_with("https://")
}

pub fn bounded(target: &str) -> String {
    const LIMIT: usize = 160;
    let hidden = |character: &char| character.is_control() || matches!(character, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    let characters: Vec<char> = target.trim().chars().filter(|character| !hidden(character)).collect();
    if characters.len() <= LIMIT {
        return characters.into_iter().collect();
    }
    let head: String = characters[..LIMIT - 16].iter().collect();
    let tail: String = characters[characters.len() - 12..].iter().collect();
    format!("{head}\u{2026}{tail}")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\u{22}', "&quot;").replace('\'', "&#39;").replace('\n', "<br>")
}

fn color(value: &str) -> &str {
    let hex = value.strip_prefix('#').unwrap_or_default();
    if matches!(hex.len(), 6 | 8) && hex.chars().all(|character| character.is_ascii_hexdigit()) { value } else { "" }
}

struct Html<'a> {
    link: &'a str,
    code: &'a str,
    links: Vec<Value>,
}

impl Html<'_> {
    fn spans(&mut self, spans: &[Span]) -> String {
        spans
            .iter()
            .map(|span| match span {
                Span::Text(text) => escape(text),
                Span::Bold(inner) => format!("<b>{}</b>", self.spans(inner)),
                Span::Italic(inner) => format!("<i>{}</i>", self.spans(inner)),
                Span::Strike(inner) => format!("<s>{}</s>", self.spans(inner)),
                Span::Code(text) => format!("<span style=\"font-family:monospace;background-color:{}\">{}</span>", self.code, escape(text)),
                Span::Link(inner, url) => {
                    let label = self.spans(inner);
                    let label = if plain_spans(inner).trim().is_empty() { escape(url) } else { label };
                    let index = self.links.len();
                    let target = link_target(url).unwrap_or_default();
                    self.links.push(json!({ "target": target, "shown": bounded(&target), "open": can_open(&target) }));
                    format!("<a href=\"{index}\" style=\"color:{};text-decoration:underline\">{label}</a>", self.link)
                }
                Span::Image(alt) => format!("<i>{}</i>", escape(&image_label(alt))),
            })
            .collect()
    }
}

fn display_width(text: &str) -> usize {
    text.chars().map(|character| if u32::from(character) > 0x2E80 { 2 } else { 1 }).sum()
}

pub fn render(source: &str, link: &str, code: &str) -> Value {
    let Some(parsed) = structured(source) else {
        let mut head: String = source.chars().take(HEAD_CHARS).collect();
        if head.len() < source.len() {
            head.push('\u{2026}');
        }
        return json!({ "blocks": [], "links": [], "head": head, "plain": source, "tooLarge": true });
    };
    let mut html = Html { link: color(link), code: color(code), links: Vec::new() };
    let blocks: Vec<Value> = parsed
        .iter()
        .map(|block| match block {
            Block::Heading(level, spans) => json!({ "kind": "heading", "level": level, "html": html.spans(spans), "text": plain_spans(spans) }),
            Block::Paragraph(spans) => json!({ "kind": "paragraph", "html": html.spans(spans), "text": plain_spans(spans) }),
            Block::Quote(spans) => json!({ "kind": "quote", "html": html.spans(spans), "text": plain_spans(spans) }),
            Block::Code(text) => json!({ "kind": "code", "text": text }),
            Block::Rule => json!({ "kind": "rule" }),
            Block::List(items) => {
                let mut counter = 0;
                let items: Vec<Value> = items
                    .iter()
                    .map(|item| {
                        counter += 1;
                        let marker = if item.ordered { format!("{}.", item.number.unwrap_or(counter)) } else { "\u{2022}".to_owned() };
                        json!({ "html": html.spans(&item.spans), "text": plain_spans(&item.spans), "checked": item.checked, "level": item.level, "marker": marker, "line": item.line })
                    })
                    .collect();
                json!({ "kind": "list", "items": items })
            }
            Block::Table(headers, rows) => {
                let widths: Vec<usize> = (0..headers.len())
                    .map(|column| {
                        std::iter::once(headers).chain(rows).map(|row| display_width(&plain_spans(&row[column]))).max().unwrap_or_default().clamp(6, 32)
                    })
                    .collect();
                let headers: Vec<String> = headers.iter().map(|cell| html.spans(cell)).collect();
                let rows: Vec<Vec<String>> = rows.iter().map(|row| row.iter().map(|cell| html.spans(cell)).collect()).collect();
                json!({ "kind": "table", "widths": widths, "headers": headers, "rows": rows })
            }
        })
        .collect();
    json!({ "blocks": blocks, "links": html.links, "head": "", "plain": plain_text(source), "tooLarge": false })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(source: &str) -> Vec<String> {
        render(source, "#3d8bfd", "#23272c")["blocks"].as_array().unwrap().iter().map(|block| block["kind"].as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn checklist_boxes_carry_the_source_line_the_core_marks() {
        for case in include_str!("../../core/tests/fixtures/markdown_tasks.txt").lines() {
            let Some((expected, text)) = case.split_once('\t') else { continue };
            let text = text.replace("\\r", "\r").replace("\\n", "\n");
            let expected: Vec<u64> = expected.split(',').filter(|line| !line.is_empty()).map(|line| line.parse().unwrap()).collect();
            let rendered = render(&text, "#3d8bfd", "#23272c");
            let lines: Vec<u64> = rendered["blocks"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|block| block["items"].as_array())
                .flatten()
                .filter(|item| !item["checked"].is_null())
                .map(|item| item["line"].as_u64().unwrap())
                .collect();
            assert_eq!(lines, expected, "{text:?}");
        }
    }

    #[test]
    fn blocks_follow_the_android_reader() {
        let source = "# Trip\n\nBook the **Colosseum** tour\nat _noon_\n\n- [x] Passport\n- [ ] Tickets\n  - Rome\n1. First\n2) Second\n\n> Remember\n> water\n\n```\nlet x = 1;\n```\n---\n| City | Day |\n|---|:-:|\n| Rome | 1 |\n| Pisa |";
        assert_eq!(kinds(source), ["heading", "paragraph", "list", "list", "quote", "code", "rule", "table"]);
        let rendered = render(source, "#3d8bfd", "#23272c");
        let blocks = rendered["blocks"].as_array().unwrap();
        assert_eq!((blocks[0]["level"].clone(), blocks[0]["text"].clone()), (json!(1), json!("Trip")), "a heading names itself for screen readers");
        assert_eq!(blocks[1]["html"], "Book the <b>Colosseum</b> tour<br>at <i>noon</i>");
        let items = blocks[2]["items"].as_array().unwrap();
        assert_eq!((items[0]["checked"].clone(), items[1]["checked"].clone(), items[2]["checked"].clone()), (json!(true), json!(false), Value::Null));
        assert_eq!(items[2]["level"], 1, "a nested item keeps its depth");
        assert_eq!(blocks[3]["items"][1]["marker"], "2.");
        assert_eq!(blocks[4]["html"], "Remember<br>water");
        assert_eq!(blocks[5]["text"], "let x = 1;");
        assert_eq!(blocks[7]["rows"][1].as_array().unwrap().len(), 2, "a short row is padded to the header width");
        assert_eq!(blocks[7]["widths"], json!([6, 6]));
    }

    #[test]
    fn html_and_scripts_stay_text_and_nothing_is_loaded() {
        let rendered = render("<script>alert(1)</script> <img src=\"http://x/a.png\"> ![logo](http://x/logo.png) [a\"b](http://x/\"><b>)", "red", "#23272c");
        let html = rendered["blocks"][0]["html"].as_str().unwrap();
        assert!(!html.contains("<script") && !html.contains("<img"), "{html}");
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"), "{html}");
        assert!(html.contains("<i>Image: logo</i>"), "an image becomes a label: {html}");
        assert!(html.contains("<a href=\"0\" style=\"color:;text-decoration:underline\">a&quot;b</a>"), "links point to an index, colours are checked: {html}");
        assert_eq!(rendered["links"][0]["target"], "http://x/\"><b>");
        assert!(!html.contains("http://x/logo.png"));
    }

    #[test]
    fn plain_text_drops_the_markup() {
        assert_eq!(
            plain_text("## Plan\n- [x] **Pack** the bag\n1. Read [docs](https://example.com)\n\n`code`  and ~~old~~"),
            "Plan\n\n\u{2611} Pack the bag\n\n1. Read docs (https://example.com)\n\ncode  and old"
        );
        assert_eq!(plain_text("| A | B |\n|---|---|\n| 1 | 2 |"), "A  B\n1  2");
    }

    #[test]
    fn unclosed_markers_and_escapes_stay_literal() {
        assert_eq!(plain_text("5 * 3 = 15 and file_name_here **open"), "5 * 3 = 15 and file_name_here **open");
        assert_eq!(plain_text("\\*not italic\\* [no target] [](  )"), "*not italic* [no target] [](  )");
        assert_eq!(kinds("#nospace\n-not a list\n1.not ordered"), ["paragraph"]);
    }

    #[test]
    fn huge_notes_and_walls_of_markers_return_fast() {
        let huge = "*_`[\n".repeat(MAX_RENDER_BYTES / 5 + 1);
        assert!(too_large(&huge));
        let started = std::time::Instant::now();
        let rendered = render(&huge, "#3d8bfd", "#23272c");
        assert!(started.elapsed() < std::time::Duration::from_secs(1), "an oversized note is not parsed");
        assert_eq!((rendered["tooLarge"].clone(), rendered["blocks"].clone()), (json!(true), json!([])), "an oversized note draws no blocks");
        assert_eq!(rendered["head"].as_str().unwrap().chars().count(), HEAD_CHARS + 1, "only the start of it is shown");
        assert_eq!(rendered["plain"], huge.as_str(), "copying still gives the whole note");
        let wide = format!("{}\n{}", "|a".repeat(MAX_COLUMNS + 1), "|-".repeat(MAX_COLUMNS + 1));
        assert_eq!(render(&wide, "", "")["tooLarge"], true, "a table wider than the cap is shown as text");
        let long = "- item\n".repeat(MAX_PIECES + 1);
        assert_eq!(render(&long, "", "")["tooLarge"], true, "a list longer than the cap is shown as text");
        assert_eq!(render(&"- item\n".repeat(MAX_PIECES), "", "")["tooLarge"], false);
        let nested = format!("{}x{}", "**_".repeat(5000), "_**".repeat(5000));
        let started = std::time::Instant::now();
        assert!(!plain_text(&nested).is_empty());
        let wall = "[a](".repeat(10_000);
        assert!(plain_text(&wall).contains("[a]("));
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        assert!(!too_large(&"й".repeat(MAX_RENDER_BYTES / 2)));
        assert!(too_large(&"й".repeat(MAX_RENDER_BYTES / 2 + 1)), "the guard counts bytes like the core");
    }

    #[test]
    fn the_qml_fixture_is_what_the_renderer_produces() {
        let source = "# Rome, May\nBook the **Colosseum** tour <script>alert(1)</script>\n\n- [x] Passport\n- [ ] Tickets\n  - Vatican\n1. Fly\n\n> Bring water\n\n---\n\n| Day | Plan |\n|---|---|\n| Mon | Old town |\n| Tue | Vatican |\n\n```\nmetro B\nThe Vatican Museums open at 9 and the last entry is two hours before closing, so book a slot online\n```\n\n[Rome tours](https://tours.example.com/rome) and [mail us](mailto:trips@example.com)";
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/qml/tests/fixtures/markdown-rendered.json");
        let rendered = json!({ "source": source, "document": render(source, "#3d8bfd", "#282c32") });
        if std::env::var_os("TESSERA_UPDATE_FIXTURES").is_some() {
            std::fs::write(path, serde_json::to_string_pretty(&rendered).unwrap() + "\n").unwrap();
        }
        let stored: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(stored, rendered, "the QML test reads this file; regenerate it with TESSERA_UPDATE_FIXTURES=1 when the renderer changes on purpose");
    }

    #[test]
    fn link_targets_open_only_on_the_web() {
        assert_eq!(link_target("example.com/venue").as_deref(), Some("https://example.com/venue"));
        assert_eq!(link_target("example.com:8080/venue").as_deref(), Some("https://example.com:8080/venue"));
        assert_eq!(link_target("localhost:3000").as_deref(), Some("https://localhost:3000"));
        assert_eq!(link_target("mailto:me@example.com").as_deref(), Some("mailto:me@example.com"));
        assert_eq!(link_target("tel:5551234").as_deref(), Some("tel:5551234"));
        assert_eq!(link_target("javascript:alert(1)").as_deref(), Some("javascript:alert(1)"));
        assert_eq!(link_target("  "), None);
        assert!(can_open("HTTPS://example.com") && can_open("http://example.com"));
        assert!(!can_open("mailto:me@example.com") && !can_open("javascript:alert(1)") && !can_open("file:///etc/passwd"));
        let long = format!("https://example.com/{}", "a".repeat(300));
        let shown = bounded(&long);
        assert_eq!(shown.chars().count(), 157);
        assert!(shown.starts_with("https://example.com/") && shown.contains('\u{2026}'));
        assert_eq!(bounded("https://bank.example\u{202e}moc.evil\n.org"), "https://bank.examplemoc.evil.org", "the dialog never hides or reorders characters");
    }
}
