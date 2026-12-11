use std::cmp::Ordering;
use std::collections::BTreeMap;

use crate::error::{Error, Result};
use crate::id::Id;

pub const MAX_DEVICES: usize = 256;
const ENTRY_LEN: usize = 16 + 8;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Vector(BTreeMap<Id, u64>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Relation {
    Equal,
    Newer,
    Older,
    Concurrent,
}

impl Vector {
    pub fn get(&self, device: Id) -> u64 {
        self.0.get(&device).copied().unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn join(&mut self, other: &Vector) {
        for (device, counter) in &other.0 {
            let entry = self.0.entry(*device).or_insert(0);
            *entry = (*entry).max(*counter);
        }
    }

    pub fn joined<'a>(vectors: impl IntoIterator<Item = &'a Vector>) -> Vector {
        let mut joined = Vector::default();
        for vector in vectors {
            joined.join(vector);
        }
        joined
    }

    pub fn set(&mut self, device: Id, counter: u64) {
        if counter > 0 {
            self.0.insert(device, counter);
        }
    }

    pub fn advance(&mut self, device: Id) -> Result<()> {
        let entry = self.0.entry(device).or_insert(0);
        *entry = entry.checked_add(1).ok_or(Error::Corrupt)?;
        Ok(())
    }

    pub fn relation(&self, other: &Vector) -> Relation {
        let mut newer = false;
        let mut older = false;
        for device in self.0.keys().chain(other.0.keys()) {
            match self.get(*device).cmp(&other.get(*device)) {
                Ordering::Greater => newer = true,
                Ordering::Less => older = true,
                Ordering::Equal => {}
            }
        }
        match (newer, older) {
            (false, false) => Relation::Equal,
            (true, false) => Relation::Newer,
            (false, true) => Relation::Older,
            (true, true) => Relation::Concurrent,
        }
    }

    pub fn covers(&self, other: &Vector) -> bool {
        matches!(self.relation(other), Relation::Equal | Relation::Newer)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.0.len() * ENTRY_LEN);
        for (device, counter) in &self.0 {
            out.extend_from_slice(device.as_bytes());
            out.extend_from_slice(&counter.to_be_bytes());
        }
        out
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() || !bytes.len().is_multiple_of(ENTRY_LEN) || bytes.len() / ENTRY_LEN > MAX_DEVICES {
            return Err(Error::Corrupt);
        }
        let mut vector = BTreeMap::new();
        let mut previous: Option<Id> = None;
        for entry in bytes.as_chunks::<ENTRY_LEN>().0 {
            let device = Id::from_slice(&entry[..16])?;
            let counter = u64::from_be_bytes(entry[16..].try_into().map_err(|_| Error::Corrupt)?);
            if counter == 0 || previous.is_some_and(|previous| previous >= device) {
                return Err(Error::Corrupt);
            }
            previous = Some(device);
            vector.insert(device, counter);
        }
        Ok(Self(vector))
    }
}

impl FromIterator<(Id, u64)> for Vector {
    fn from_iter<T: IntoIterator<Item = (Id, u64)>>(entries: T) -> Self {
        Self(entries.into_iter().filter(|(_, counter)| *counter > 0).collect())
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn device(byte: u8) -> Id {
        Id([byte; 16])
    }

    fn vector(entries: &[(u8, u64)]) -> Vector {
        entries.iter().map(|(byte, counter)| (device(*byte), *counter)).collect()
    }

    #[test]
    fn relations_follow_every_device() {
        assert_eq!(vector(&[(1, 2)]).relation(&vector(&[(1, 2)])), Relation::Equal);
        assert_eq!(vector(&[(1, 2), (2, 1)]).relation(&vector(&[(1, 2)])), Relation::Newer);
        assert_eq!(vector(&[(1, 1)]).relation(&vector(&[(1, 2)])), Relation::Older);
        assert_eq!(vector(&[(1, 3)]).relation(&vector(&[(1, 2), (2, 1)])), Relation::Concurrent);
        assert!(vector(&[(1, 3), (2, 1)]).covers(&vector(&[(1, 2), (2, 1)])));
    }

    #[test]
    fn advancing_counts_only_the_device() {
        let mut clock = vector(&[(1, 4), (2, 1)]);
        clock.advance(device(2)).unwrap();
        clock.advance(device(3)).unwrap();
        assert_eq!(clock, vector(&[(1, 4), (2, 2), (3, 1)]));
        let mut full = vector(&[(1, u64::MAX)]);
        assert!(full.advance(device(1)).is_err());
    }

    #[test]
    fn encoding_is_canonical_and_strict() {
        let clock = vector(&[(2, 7), (1, 3)]);
        assert_eq!(Vector::from_bytes(&clock.to_bytes()).unwrap(), clock);
        assert!(Vector::from_bytes(&[]).is_err());
        assert!(Vector::from_bytes(&[0; 23]).is_err());
        let mut swapped = vector(&[(2, 7)]).to_bytes();
        swapped.extend(vector(&[(1, 3)]).to_bytes());
        assert!(Vector::from_bytes(&swapped).is_err(), "devices must be sorted");
        let mut zero = device(1).as_bytes().to_vec();
        zero.extend(0u64.to_be_bytes());
        assert!(Vector::from_bytes(&zero).is_err(), "zero counters are never stored");
        assert!(Vector::from_bytes(&vec![1; ENTRY_LEN * (MAX_DEVICES + 1)]).is_err());
    }

    fn arbitrary() -> impl Strategy<Value = Vector> {
        prop::collection::vec((0u8..6, 1u64..5), 0..6).prop_map(|entries| vector(&entries))
    }

    proptest! {
        #[test]
        fn join_is_the_least_upper_bound(a in arbitrary(), b in arbitrary(), c in arbitrary()) {
            let ab = Vector::joined([&a, &b]);
            prop_assert_eq!(&ab, &Vector::joined([&b, &a]));
            prop_assert_eq!(Vector::joined([&ab, &c]), Vector::joined([&a, &Vector::joined([&b, &c])]));
            prop_assert!(ab.covers(&a) && ab.covers(&b));
            prop_assert_eq!(Vector::joined([&a, &a]), a.clone());
            if c.covers(&a) && c.covers(&b) {
                prop_assert!(c.covers(&ab));
            }
        }

        #[test]
        fn relations_are_antisymmetric(a in arbitrary(), b in arbitrary()) {
            let expected = match a.relation(&b) {
                Relation::Equal => Relation::Equal,
                Relation::Newer => Relation::Older,
                Relation::Older => Relation::Newer,
                Relation::Concurrent => Relation::Concurrent,
            };
            prop_assert_eq!(b.relation(&a), expected);
        }
    }
}
