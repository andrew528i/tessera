use crate::item::Tag;

pub const RECENT_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;

const TITLE: i32 = 100;
const USERNAME: i32 = 72;
const WEBSITE: i32 = 58;
const GROUP: i32 = 40;
const NOTES: i32 = 24;
const TAG: i32 = 30;
const WHOLE_TITLE: i32 = 800;
const SEPARATORS: [char; 8] = ['-', '_', '.', ':', '/', '\\', '@', '('];

#[derive(Clone, Copy, Debug, Default)]
pub struct Candidate<'a> {
    pub title: &'a str,
    pub username: &'a str,
    pub urls: &'a [String],
    pub group: &'a str,
    pub notes: &'a str,
    pub tags: &'a [Tag],
    pub touched: u64,
    pub boost: u32,
}

pub fn rank(candidates: &[Candidate], query: &str, labels: &[(Tag, String)], now: u64) -> Vec<usize> {
    let query = query.to_lowercase();
    let tokens: Vec<Vec<char>> = query.split_whitespace().map(|token| token.chars().collect()).collect();
    let mut found: Vec<(usize, i32, u64, String)> = candidates
        .iter()
        .enumerate()
        .filter_map(|(index, candidate)| {
            let score = score(candidate, &tokens, labels)?;
            let recent = if now.saturating_sub(candidate.touched) < RECENT_MILLIS { candidate.touched } else { 0 };
            Some((index, score, recent, candidate.title.to_lowercase()))
        })
        .collect();
    found.sort_by(|left, right| {
        let (left_candidate, right_candidate) = (&candidates[left.0], &candidates[right.0]);
        right
            .1
            .cmp(&left.1)
            .then(right_candidate.boost.cmp(&left_candidate.boost))
            .then(right.2.cmp(&left.2))
            .then_with(|| left.3.cmp(&right.3))
            .then(left.0.cmp(&right.0))
    });
    found.into_iter().map(|(index, ..)| index).collect()
}

fn score(candidate: &Candidate, tokens: &[Vec<char>], labels: &[(Tag, String)]) -> Option<i32> {
    let title: Vec<char> = candidate.title.to_lowercase().chars().collect();
    let username: Vec<char> = candidate.username.to_lowercase().chars().collect();
    let websites: Vec<char> = candidate.urls.iter().map(|url| website(url)).collect::<Vec<_>>().join(" ").chars().collect();
    let group: Vec<char> = candidate.group.to_lowercase().chars().collect();
    let notes: Vec<char> = candidate.notes.to_lowercase().chars().collect();
    let tags = tag_words(candidate.tags, labels);
    let mut total = 0;
    for token in tokens {
        let best = [
            text(&title, token, TITLE).or_else(|| fuzzy(&title, token, TITLE)),
            text(&username, token, USERNAME),
            text(&websites, token, WEBSITE),
            text(&group, token, GROUP),
            text(&notes, token, NOTES),
            (token.len() >= 2 && tags.iter().any(|word| word.starts_with(token.as_slice()))).then_some(TAG * 10),
        ]
        .into_iter()
        .flatten()
        .max()?;
        total += best;
    }
    let whole: String = tokens.iter().map(|token| token.iter().collect::<String>()).collect::<Vec<_>>().join(" ");
    if !tokens.is_empty() && title.iter().collect::<String>() == whole {
        total += WHOLE_TITLE;
    }
    Some(total)
}

fn text(value: &[char], token: &[char], weight: i32) -> Option<i32> {
    let index = value.windows(token.len()).position(|window| window == token)?;
    let edge = if index == 0 {
        300
    } else if value[index - 1].is_whitespace() || SEPARATORS.contains(&value[index - 1]) {
        160
    } else {
        0
    };
    Some(weight * 10 - index.min(40) as i32 + edge)
}

fn fuzzy(value: &[char], token: &[char], weight: i32) -> Option<i32> {
    if token.len() < 2 {
        return None;
    }
    subsequence(value, token, weight).or_else(|| near(value, token, weight))
}

fn subsequence(value: &[char], token: &[char], weight: i32) -> Option<i32> {
    let mut position: Option<usize> = None;
    let mut first = 0;
    let (mut gaps, mut consecutive): (usize, i32) = (0, 0);
    for character in token {
        let start = position.map_or(0, |at| at + 1);
        let next = start + value.get(start..)?.iter().position(|candidate| candidate == character)?;
        match position {
            None => first = next,
            Some(at) if next == at + 1 => consecutive += 1,
            Some(at) => gaps += next - at - 1,
        }
        position = Some(next);
    }
    if gaps > token.len() * 2 {
        return None;
    }
    Some(weight * 35 / 10 + consecutive * 30 - gaps as i32 * 15 - first.min(40) as i32 * 2)
}

fn near(value: &[char], token: &[char], weight: i32) -> Option<i32> {
    let allowed = if token.len() >= 7 { 2 } else if token.len() >= 4 { 1 } else { return None };
    let Some(first) = token.first() else {
        return None;
    };
    let mut best: Option<(usize, usize)> = None;
    for start in 0..value.len() {
        if value[start] != *first {
            continue;
        }
        let limit = (start + token.len() + allowed).min(value.len());
        let mut row: Vec<usize> = (0..=token.len()).collect();
        for end in start + 1..=limit {
            let mut diagonal = row[0];
            row[0] = end - start;
            for index in 1..=token.len() {
                let above = row[index];
                let cost = usize::from(token[index - 1] != value[end - 1]);
                row[index] = (above + 1).min(row[index - 1] + 1).min(diagonal + cost);
                diagonal = above;
            }
            let distance = row[token.len()];
            if distance <= allowed && best.is_none_or(|(_, closest)| distance < closest) {
                best = Some((start, distance));
            }
        }
    }
    let (start, distance) = best?;
    Some(weight * 25 / 10 - distance as i32 * 25 - start.min(40) as i32 * 2)
}

fn website(url: &str) -> String {
    let url = url.trim().to_lowercase();
    let rest = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
    rest.strip_prefix("www.").unwrap_or(rest).to_owned()
}

fn tag_words(tags: &[Tag], labels: &[(Tag, String)]) -> Vec<Vec<char>> {
    tags.iter()
        .flat_map(|tag| {
            let localized = labels.iter().filter(|(labeled, _)| labeled == tag).map(|(_, label)| label.to_lowercase());
            english(*tag).split(' ').map(str::to_owned).chain(localized).collect::<Vec<_>>()
        })
        .flat_map(|text| {
            text.split(|character: char| !character.is_alphanumeric() && character != '-')
                .flat_map(|word| [word.to_owned(), word.replace('-', "")].into_iter().chain(word.split('-').map(str::to_owned)))
                .collect::<Vec<_>>()
        })
        .filter(|word| !word.is_empty())
        .map(|word| word.chars().collect())
        .collect()
}

fn english(tag: Tag) -> &'static str {
    match tag {
        Tag::Note => "note",
        Tag::Card => "card",
        Tag::Ssh => "ssh key",
        Tag::Wifi => "wi-fi wifi",
        Tag::App => "app",
        Tag::Totp => "2fa totp",
        Tag::Passkey => "passkey",
        Tag::Files => "files attachments",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        title: &'static str,
        username: &'static str,
        urls: Vec<String>,
        group: &'static str,
        notes: &'static str,
        tags: Vec<Tag>,
        touched: u64,
        boost: u32,
    }

    fn fixture(title: &'static str, username: &'static str, url: &str, group: &'static str) -> Fixture {
        let urls = if url.is_empty() { Vec::new() } else { vec![url.to_owned()] };
        Fixture { title, username, urls, group, notes: "", tags: Vec::new(), touched: 0, boost: 0 }
    }

    fn vault() -> Vec<Fixture> {
        vec![
            fixture("GitHub", "octocat", "https://github.com", "Work"),
            fixture("Gmail", "xoreodor@gmail.com", "https://mail.google.com", ""),
            fixture("Proton Mail", "me@proton.me", "https://account.proton.me", ""),
            fixture("Bank", "me", "https://www.online.bank.example", "Money"),
        ]
    }

    fn titles(fixtures: &[Fixture], query: &str, now: u64) -> Vec<&'static str> {
        titles_in(fixtures, query, &[], now)
    }

    fn titles_in(fixtures: &[Fixture], query: &str, labels: &[(Tag, String)], now: u64) -> Vec<&'static str> {
        let candidates: Vec<Candidate> = fixtures
            .iter()
            .map(|fixture| Candidate {
                title: fixture.title,
                username: fixture.username,
                urls: &fixture.urls,
                group: fixture.group,
                notes: fixture.notes,
                tags: &fixture.tags,
                touched: fixture.touched,
                boost: fixture.boost,
            })
            .collect();
        rank(&candidates, query, labels, now).into_iter().map(|index| fixtures[index].title).collect()
    }

    #[test]
    fn every_word_may_match_a_different_field_in_any_order() {
        let vault = vault();
        assert_eq!(titles(&vault, "gm xore", 0), ["Gmail"]);
        assert_eq!(titles(&vault, "XORE gm", 0), ["Gmail"]);
        assert_eq!(titles(&vault, "work octo", 0), ["GitHub"]);
        assert_eq!(titles(&vault, "online.bank", 0), ["Bank"]);
        assert_eq!(titles(&vault, "gm nothing", 0), Vec::<&str>::new());
        assert_eq!(titles(&vault, "www", 0), Vec::<&str>::new(), "a www prefix and the scheme are not part of a website");
    }

    #[test]
    fn titles_beat_usernames_which_beat_websites_and_groups() {
        let vault = vault();
        assert_eq!(titles(&vault, "mail", 0), ["Proton Mail", "Gmail"]);
        assert_eq!(titles(&vault, "g", 0), ["GitHub", "Gmail"]);
        assert_eq!(titles(&vault, "gmail", 0), ["Gmail"]);
        assert_eq!(titles(&vault, "proton", 0), ["Proton Mail"]);
        assert_eq!(titles(&vault, "money", 0), ["Bank"]);
    }

    #[test]
    fn a_typo_or_skipped_letters_still_find_the_title() {
        let vault = vault();
        assert_eq!(titles(&vault, "gthb", 0), ["GitHub"]);
        assert_eq!(titles(&vault, "githib", 0), ["GitHub"]);
        assert_eq!(titles(&vault, "gethub", 0), ["GitHub"]);
        assert_eq!(titles(&vault, "githubb", 0), ["GitHub"]);
        assert_eq!(titles(&vault, "prtnml", 0), ["Proton Mail"]);
        assert_eq!(titles(&vault, "gzzz", 0), Vec::<&str>::new());
    }

    #[test]
    fn the_whole_title_wins_over_a_longer_one_starting_the_same() {
        let vault = vec![fixture("Mail archive", "", "", ""), fixture("Mail", "", "", "")];
        assert_eq!(titles(&vault, "mail", 0), ["Mail", "Mail archive"]);
    }

    #[test]
    fn an_empty_query_lists_recent_entries_first_then_alphabetically() {
        let now = 3 * RECENT_MILLIS;
        let mut vault = vault();
        vault[2].touched = now - 60_000;
        vault[1].touched = now - RECENT_MILLIS - 1;
        vault[0].touched = now - 120_000;
        assert_eq!(titles(&vault, "  ", now), ["Proton Mail", "GitHub", "Bank", "Gmail"]);
        assert_eq!(titles(&vault, "", now + RECENT_MILLIS), ["Bank", "GitHub", "Gmail", "Proton Mail"]);
    }

    #[test]
    fn recency_breaks_ties_but_never_beats_a_better_match() {
        let mut vault = vault();
        vault[1].touched = 3_000;
        vault[2].touched = 2_000;
        assert_eq!(titles(&vault, "me", 10_000), ["Proton Mail", "Bank"]);
        assert_eq!(titles(&vault, "mail", 10_000), ["Proton Mail", "Gmail"]);
        let mut twins = [fixture("Mail", "first", "", ""), fixture("Mail", "second", "", "")];
        twins[1].touched = 5_000;
        let candidates: Vec<Candidate> =
            twins.iter().map(|twin| Candidate { title: twin.title, username: twin.username, touched: twin.touched, ..Candidate::default() }).collect();
        assert_eq!(rank(&candidates, "mail", &[], 10_000), [1, 0]);
    }

    #[test]
    fn a_boost_from_the_current_window_comes_right_after_the_match() {
        let mut vault = vault();
        vault[0].boost = 4;
        vault[1].touched = 5_000;
        assert_eq!(titles(&vault, "", 10_000), ["GitHub", "Gmail", "Bank", "Proton Mail"]);
        assert_eq!(titles(&vault, "mail", 10_000), ["Proton Mail", "Gmail"]);
    }

    #[test]
    fn tags_match_by_english_and_translated_names_from_two_letters() {
        let mut vault = vault();
        vault.push(Fixture { tags: vec![Tag::Wifi], ..fixture("Wi-Fi HomeNet", "", "androidapp://com.android.settings", "") });
        vault.push(Fixture { tags: vec![Tag::Wifi, Tag::Totp], ..fixture("Office", "", "", "Work") });
        vault.push(Fixture { tags: vec![Tag::Card], ..fixture("Visa", "", "", "") });
        assert_eq!(titles(&vault, "wifi", 0), ["Wi-Fi HomeNet", "Office"]);
        assert_eq!(titles(&vault, "wi-fi", 0), ["Wi-Fi HomeNet", "Office"]);
        assert_eq!(titles(&vault, "2fa", 0), ["Office"]);
        assert_eq!(titles(&vault, "totp", 0), ["Office"]);
        assert_eq!(titles(&vault, "card", 0), ["Visa"]);
        assert!(!titles(&vault, "c", 0).contains(&"Visa"), "one letter is too little to mean a tag");
        assert_eq!(titles_in(&vault, "карт", &[(Tag::Card, "Карта".to_owned())], 0), ["Visa"]);
        assert_eq!(titles_in(&vault, "код", &[(Tag::Totp, "2FA-код".to_owned())], 0), ["Office"]);
    }

    #[test]
    fn words_in_a_note_body_find_the_note() {
        let mut vault = vault();
        vault.push(Fixture { notes: "# Trip to Rome\nBook the Colosseum tour on Friday", ..fixture("Trip", "", "", "") });
        vault.push(fixture("Rome", "", "", ""));
        assert_eq!(titles(&vault, "colosseum", 0), ["Trip"]);
        assert_eq!(titles(&vault, "rome friday", 0), ["Trip"]);
        assert_eq!(titles(&vault, "colosseum nothing", 0), Vec::<&str>::new());
        assert_eq!(titles(&vault, "rome", 0)[0], "Rome", "a title match still beats a body match on another note");
    }
}
