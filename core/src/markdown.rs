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
}
