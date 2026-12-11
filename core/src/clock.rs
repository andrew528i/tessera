use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::id::Id;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Stamp {
    #[serde(rename = "m")]
    pub millis: u64,
    #[serde(rename = "c")]
    pub counter: u32,
    #[serde(rename = "d")]
    pub device: Id,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock {
    pub device: Id,
    pub millis: u64,
    pub counter: u32,
}

impl Clock {
    pub fn new(device: Id) -> Self {
        Self { device, millis: 0, counter: 0 }
    }

    pub fn tick(&mut self, now: u64) -> Stamp {
        if now > self.millis {
            self.millis = now;
            self.counter = 0;
        } else if let Some(counter) = self.counter.checked_add(1) {
            self.counter = counter;
        } else {
            self.millis += 1;
            self.counter = 0;
        }
        Stamp { millis: self.millis, counter: self.counter, device: self.device }
    }

    pub fn observe(&mut self, stamp: Stamp) {
        if (stamp.millis, stamp.counter) > (self.millis, self.counter) {
            self.millis = stamp.millis;
            self.counter = stamp.counter;
        }
    }
}

pub fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_never_go_back() {
        let mut clock = Clock::new(Id([1; 16]));
        let first = clock.tick(1000);
        let second = clock.tick(900);
        let third = clock.tick(1000);
        let fourth = clock.tick(1001);
        assert!(first < second && second < third && third < fourth);
        assert_eq!(fourth.counter, 0);
    }

    #[test]
    fn observed_stamps_push_the_clock_forward() {
        let mut clock = Clock::new(Id([1; 16]));
        clock.tick(1000);
        let remote = Stamp { millis: 5000, counter: 7, device: Id([2; 16]) };
        clock.observe(remote);
        assert!(clock.tick(1001) > remote);
    }

    #[test]
    fn counter_overflow_moves_to_the_next_millisecond() {
        let mut clock = Clock { device: Id::default(), millis: 10, counter: u32::MAX };
        let stamp = clock.tick(10);
        assert_eq!((stamp.millis, stamp.counter), (11, 0));
    }
}
