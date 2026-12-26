use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Mutex;

use crate::clock::now_millis;

pub const LIMIT: u64 = 512 * 1024;
const CURRENT: &str = "tessera.log";
const PREVIOUS: &str = "tessera.1.log";
const CLEANED: &str = "tessera.log.new";
const SCREEN: &str = " screen=";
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

    pub fn forget_screens(&self) -> io::Result<()> {
        let _writing = self.writing.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let cleaned = self.folder.join(CLEANED);
        for name in [PREVIOUS, CURRENT] {
            let file = self.folder.join(name);
            let Ok(text) = fs::read(&file) else { continue };
            let Some(text) = without_screens(&text) else { continue };
            let written = fs::File::create(&cleaned).and_then(|mut file| {
                file.write_all(&text)?;
                file.sync_all()
            });
            if let Err(error) = written.and_then(|()| fs::rename(&cleaned, &file)) {
                let _ = fs::remove_file(&cleaned);
                return Err(error);
            }
        }
        Ok(())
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

fn without_screens(text: &[u8]) -> Option<Vec<u8>> {
    let mut kept = Vec::with_capacity(text.len());
    let mut quoting = false;
    for line in text.split_inclusive(|byte| *byte == b'\n') {
        let shown = String::from_utf8_lossy(line);
        let heading = heading(shown.trim_end());
        if quoting && heading.is_none() && !shown.starts_with("  field role=") && !shown.starts_with("  card part=") {
            continue;
        }
        quoting = false;
        let at = heading.filter(|record| record.area == "autofill" && record.message.starts_with("form activity=")).and_then(|_| line.windows(SCREEN.len()).position(|part| part == SCREEN.as_bytes()));
        match at {
            Some(at) => {
                kept.extend_from_slice(&line[..at]);
                kept.push(b'\n');
                quoting = true;
            }
            None => kept.extend_from_slice(line),
        }
    }
    (kept != text).then_some(kept)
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
    fn the_quoted_screens_of_older_records_go_and_everything_else_stays() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path(), LIMIT);
        let form = |screen: &str| format!("form activity=a/.B domain=null notes=no sign-in signal screen={screen}\n  field role=Code why=code id=pin\n  card part=NUMBER id=n");
        journal.write_at(1_000, "sync", "with 1 devices, screen=off is no quote").unwrap();
        journal.write_at(2_000, "autofill", &form("hello anna\n\nyour code is 482913\nbalance 1204.50")).unwrap();
        journal.write_at(3_000, "autofill", "offered target=a.b generator=false").unwrap();
        fs::rename(folder.path().join(CURRENT), folder.path().join(PREVIOUS)).unwrap();
        journal.write_at(4_000, "autofill", "form activity=a/.B notes=n screen=setup key jbsw y3dp").unwrap();
        journal.write_at(5_000, "crash", "main: boom\n\tat Foo.bar").unwrap();
        fs::write(folder.path().join(CLEANED), "left by a run that was killed").unwrap();

        journal.forget_screens().unwrap();
        let messages: Vec<String> = journal.records().into_iter().map(|record| record.message).collect();
        assert_eq!(
            messages,
            [
                "main: boom\n\tat Foo.bar",
                "form activity=a/.B notes=n",
                "offered target=a.b generator=false",
                "form activity=a/.B domain=null notes=no sign-in signal\n  field role=Code why=code id=pin\n  card part=NUMBER id=n",
                "with 1 devices, screen=off is no quote",
            ]
        );
        assert_eq!(folder.path().read_dir().unwrap().count(), 2, "nothing is left over");
        let before = fs::read(folder.path().join(CURRENT)).unwrap();
        journal.forget_screens().unwrap();
        assert_eq!(fs::read(folder.path().join(CURRENT)).unwrap(), before, "a clean log is not touched again");
    }

    #[test]
    fn a_log_that_cannot_be_rewritten_stays_whole() {
        let folder = tempfile::tempdir().unwrap();
        let journal = Journal::new(folder.path(), LIMIT);
        journal.write_at(1_000, "autofill", "form activity=a/.B screen=anna").unwrap();
        fs::create_dir(folder.path().join(CLEANED)).unwrap();
        let before = fs::read(folder.path().join(CURRENT)).unwrap();
        assert!(journal.forget_screens().is_err());
        assert_eq!(fs::read(folder.path().join(CURRENT)).unwrap(), before);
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
