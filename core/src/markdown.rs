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
