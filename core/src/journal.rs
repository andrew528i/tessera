use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::clock::now_millis;

pub const LIMIT: u64 = 512 * 1024;
const CURRENT: &str = "tessera.log";
const PREVIOUS: &str = "tessera.1.log";
const DAY_MILLIS: u64 = 86_400_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub millis: u64,
    pub area: String,
    pub message: String,
}

pub struct Journal {
    folder: PathBuf,
    limit: u64,
    writing: Mutex<()>,
}

impl Journal {
    pub fn new(folder: impl Into<PathBuf>, limit: u64) -> Self {
        Self { folder: folder.into(), limit, writing: Mutex::new(()) }
    }

    pub fn write(&self, area: &str, message: &str) -> io::Result<()> {
        self.write_at(now_millis(), area, message)
    }

    pub fn write_at(&self, millis: u64, area: &str, message: &str) -> io::Result<()> {
        let line = format!("{} [{area}] {}\n", timestamp(millis), message.trim_end());
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        fs::create_dir_all(&self.folder)?;
        let current = self.folder.join(CURRENT);
        let size = fs::metadata(&current).map_or(0, |metadata| metadata.len());
        if size > 0 && size + line.len() as u64 > self.limit {
            fs::rename(&current, self.folder.join(PREVIOUS))?;
        }
        OpenOptions::new().create(true).append(true).open(current)?.write_all(line.as_bytes())
    }

    pub fn records(&self) -> Vec<Record> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut records: Vec<Record> = [PREVIOUS, CURRENT]
            .iter()
            .filter_map(|name| fs::read_to_string(self.folder.join(name)).ok())
            .flat_map(|text| parse(&text))
            .collect();
        records.reverse();
        records
    }
}

fn parse(text: &str) -> Vec<Record> {
    let mut records: Vec<Record> = Vec::new();
    for line in text.lines() {
        match heading(line) {
            Some(record) => records.push(record),
            None => {
                if let Some(last) = records.last_mut() {
                    last.message.push('\n');
                    last.message.push_str(line);
                }
            }
        }
    }
    records
}

fn heading(line: &str) -> Option<Record> {
    let (stamp, rest) = line.split_once(" [")?;
    let (area, message) = rest.split_once("] ").or_else(|| rest.strip_suffix(']').map(|area| (area, "")))?;
    Some(Record { millis: millis(stamp)?, area: area.to_owned(), message: message.to_owned() })
}

fn timestamp(millis: u64) -> String {
    let (year, month, day) = civil(millis / DAY_MILLIS);
    let rest = millis % DAY_MILLIS;
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}

fn millis(stamp: &str) -> Option<u64> {
    let stamp = stamp.strip_suffix('Z')?;
    let (date, time) = stamp.split_once(' ')?;
    let mut date = date.splitn(3, '-').map(str::parse::<u64>);
    let (year, month, day) = (date.next()?.ok()?, date.next()?.ok()?, date.next()?.ok()?);
    let (clock, fraction) = time.split_once('.')?;
    let mut clock = clock.splitn(3, ':').map(str::parse::<u64>);
    let (hours, minutes, seconds) = (clock.next()?.ok()?, clock.next()?.ok()?, clock.next()?.ok()?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hours > 23 || minutes > 59 || seconds > 59 || fraction.len() != 3 {
        return None;
    }
    let days = days(year, month, day)?;
    Some(days * DAY_MILLIS + ((hours * 60 + minutes) * 60 + seconds) * 1000 + fraction.parse::<u64>().ok()?)
}

fn civil(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let of_era = shifted % 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let day_of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

fn days(year: u64, month: u64, day: u64) -> Option<u64> {
    let year = year.checked_sub(u64::from(month <= 2))?;
    let era = year / 400;
    let year_of_era = year % 400;
    let day_of_year = (153 * if month > 2 { month - 3 } else { month + 9 } + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    (era * 146_097 + day_of_era).checked_sub(719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_read_back_newest_first_with_their_time_and_continued_lines() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path(), LIMIT);
        journal.write_at(1_765_880_103_123, "passkey", "github.com asked for a passkey, offered 1").unwrap();
        journal.write_at(1_765_880_104_000, "crash", "main: boom\n\tat Foo.bar\n").unwrap();
        let text = fs::read_to_string(folder.path().join(CURRENT)).unwrap();
        assert!(text.starts_with("2025-12-16 10:15:03.123Z [passkey] github.com asked"), "the file stays readable over adb: {text}");
        assert_eq!(
            journal.records(),
            [
                Record { millis: 1_765_880_104_000, area: "crash".into(), message: "main: boom\n\tat Foo.bar".into() },
                Record { millis: 1_765_880_103_123, area: "passkey".into(), message: "github.com asked for a passkey, offered 1".into() },
            ]
        );
    }

    #[test]
    fn the_journal_rotates_into_one_previous_file_and_keeps_both() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path(), 200);
        for index in 0..12 {
            journal.write_at(1_000 + index, "sync", &format!("fetched {index} changes")).unwrap();
        }
        let current = fs::metadata(folder.path().join(CURRENT)).unwrap().len();
        let previous = fs::metadata(folder.path().join(PREVIOUS)).unwrap().len();
        assert!(current <= 200 && previous <= 200, "neither file grows past the limit: {current} and {previous}");
        let records = journal.records();
        assert_eq!(records.first().unwrap().message, "fetched 11 changes");
        assert!(records.len() < 12, "the oldest records are dropped");
        assert!(records.windows(2).all(|pair| pair[0].millis > pair[1].millis), "newest first across both files");
        assert!(folder.path().read_dir().unwrap().count() == 2, "never more than two files");
    }

    #[test]
    fn dates_convert_both_ways_across_leap_years() {
        for millis in [0, 951_782_400_000, 951_868_799_999, 1_709_164_800_000, 4_102_444_800_000] {
            assert_eq!(super::millis(&timestamp(millis)), Some(millis), "{}", timestamp(millis));
        }
        assert_eq!(timestamp(951_782_400_000), "2000-02-29 00:00:00.000Z");
        assert_eq!(super::millis("2026-13-01 00:00:00.000Z"), None);
        assert!(parse("garbage without a heading\n").is_empty());
    }
}
