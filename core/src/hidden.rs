use aws_lc_rs::digest;
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::crypto::{Key, SEAL_OVERHEAD};
use crate::error::{Error, Result, invalid};
use crate::id::{ID_LEN, Id};
use crate::item::Item;
use crate::keys::{HIDDEN_ATTACHMENT_PURPOSE, HIDDEN_ITEM_PURPOSE, HIDDEN_LABEL, HIDDEN_ROOT_LABEL, Keys, OUTER_PURPOSE, aad};
use crate::vector::Vector;

pub const FLOOR: usize = 64;
pub const MIN_RATIO: f64 = 0.5;
pub const MAX_RATIO: f64 = 1.5;
pub const DAILY_CAP: usize = 5;
pub const REWRAP_PER_WRITE: usize = 3;
pub const PAIR_MIN: f64 = 0.2;
pub const PAIR_SHARE: f64 = 0.6;
pub const LATE_PAIRS: f64 = 0.4;
pub const SWEEP_CHANCE: f64 = 1.0 / 32.0;
pub const SWEEP_MIN: usize = 4;
pub const SWEEP_MAX: usize = 96;
pub const RECORD_BUCKET: usize = 12288;
pub const RECORD_CHANCE: f64 = 1.0 / 16.0;

const BUCKETS: [usize; 24] = [
    1024, 1536, 2048, 3072, 4096, 6144, 8192, 12288, 16384, 24576, 32768, 49152, 65536, 98304, 131072, 196608, 262144, 393216,
    524288, 786432, 1048576, 1572864, 2097152, 3145728,
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Space {
    #[default]
    Ordinary,
    Hidden,
}

pub fn bucket_len(len: usize) -> usize {
    BUCKETS.iter().copied().find(|bucket| *bucket >= len).unwrap_or(len)
}

pub fn pad(mut plain: Vec<u8>) -> Vec<u8> {
    let target = bucket_len(plain.len());
    plain.resize(target, b' ');
    plain
}

pub fn bucket_of_plain(plain: &[u8]) -> usize {
    bucket_len(plain.len())
}

pub fn bucket_of_blob(blob_len: usize) -> Option<usize> {
    for overhead in [SEAL_OVERHEAD, SEAL_OVERHEAD * 2] {
        let Some(plain) = blob_len.checked_sub(overhead) else { continue };
        if BUCKETS.contains(&plain) {
            return Some(plain);
        }
    }
    None
}

pub fn compress_index(text: &str) -> Result<String> {
    use std::io::Write;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(text.as_bytes()).map_err(|_| Error::Corrupt)?;
    let compressed = encoder.finish().map_err(|_| Error::Corrupt)?;
    Ok(STANDARD.encode(compressed))
}

pub fn decompress_index(text: &str) -> Result<String> {
    use std::io::Read;
    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    let compressed = STANDARD.decode(text).map_err(|_| Error::Corrupt)?;
    let mut decoder = flate2::read::DeflateDecoder::new(&compressed[..]);
    let mut out = String::new();
    decoder.read_to_string(&mut out).map_err(|_| Error::Corrupt)?;
    Ok(out)
}

#[derive(Clone)]
pub struct HiddenKeys {
    pub master: Key,
    pub item: Key,
    pub attachment: Key,
    pub root: Id,
}

impl HiddenKeys {
    pub fn derive(kek: &Key) -> Result<Self> {
        let master = kek.derive(HIDDEN_LABEL)?;
        let item = master.derive(HIDDEN_ITEM_PURPOSE)?;
        let attachment = master.derive(HIDDEN_ATTACHMENT_PURPOSE)?;
        let root = hidden_root_id(&master)?;
        Ok(Self { master, item, attachment, root })
    }

    pub fn moved_id(&self, from: Id, created: crate::clock::Stamp) -> Result<Id> {
        let mut purpose = b"tessera/hidden/moved/v1".to_vec();
        purpose.extend_from_slice(from.as_bytes());
        purpose.extend_from_slice(&created.millis.to_be_bytes());
        purpose.extend_from_slice(&created.counter.to_be_bytes());
        purpose.extend_from_slice(created.device.as_bytes());
        let key = self.master.derive(&purpose)?;
        Id::from_slice(&key.as_bytes()[..ID_LEN])
    }

    pub fn seal_item(&self, epoch: u32, item: &Item) -> Result<Vec<u8>> {
        crate::format::check_item(item)?;
        let plain = Zeroizing::new(pad(serde_json::to_vec(item).map_err(|_| Error::Corrupt)?));
        self.item.seal(&aad(HIDDEN_ITEM_PURPOSE, epoch, &item.id), &plain)
    }

    pub fn open_item(&self, epoch: u32, id: Id, inner: &[u8]) -> Result<Item> {
        let plain = self.item.open(&aad(HIDDEN_ITEM_PURPOSE, epoch, &id), inner)?;
        let version = crate::format::version_of(&plain).ok_or(Error::Corrupt)?;
        if version > crate::format::CURRENT {
            return Err(Error::Newer);
        }
        let mut item: Item = serde_json::from_slice(&plain).map_err(|_| Error::Corrupt)?;
        if item.id != id {
            return Err(Error::Corrupt);
        }
        item.format = crate::format::CURRENT;
        Ok(item)
    }

    pub fn seal_attachment(&self, id: Id, epoch: u32, data: &[u8]) -> Result<Vec<u8>> {
        self.attachment.seal(&aad(HIDDEN_ATTACHMENT_PURPOSE, epoch, &id), data)
    }

    pub fn open_attachment(&self, id: Id, epoch: u32, data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        self.attachment.open(&aad(HIDDEN_ATTACHMENT_PURPOSE, epoch, &id), data)
    }
}

pub fn hidden_root_id(master: &Key) -> Result<Id> {
    let key = master.derive(HIDDEN_ROOT_LABEL)?;
    Id::from_slice(&key.as_bytes()[..ID_LEN])
}

pub fn outer_key_for_vault(vault: Id) -> Result<Key> {
    let digest = digest::digest(&digest::SHA256, &[b"tessera outer/v1".as_slice(), vault.as_bytes()].concat());
    Key::from_slice(digest.as_ref())
}

pub fn outer_key_for(header: &crate::keys::Header) -> Result<Key> {
    outer_key_for_vault(header.vault)
}

pub fn outer_seal(outer: &Key, epoch: u32, id: Id, inner: &[u8]) -> Result<Vec<u8>> {
    outer.seal(&aad(OUTER_PURPOSE, epoch, &id), inner)
}

pub fn outer_open(outer: &Key, epoch: u32, id: Id, blob: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    outer.open(&aad(OUTER_PURPOSE, epoch, &id), blob)
}

pub fn seal_hidden(outer: &Key, hidden: &HiddenKeys, epoch: u32, item: &Item) -> Result<Vec<u8>> {
    let inner = Zeroizing::new(hidden.seal_item(epoch, item)?);
    outer_seal(outer, epoch, item.id, &inner)
}

pub fn open_hidden(outer: &Key, hidden: &HiddenKeys, epoch: u32, id: Id, blob: &[u8]) -> Result<Item> {
    let inner = outer_open(outer, epoch, id, blob)?;
    hidden.open_item(epoch, id, &inner)
}

pub fn chaff_plain_len(plain_len: usize) -> usize {
    bucket_len(plain_len) + SEAL_OVERHEAD
}

pub fn seal_chaff(outer: &Key, epoch: u32, id: Id, plain_len: usize) -> Result<Vec<u8>> {
    let length = chaff_plain_len(plain_len);
    let mut inner = Zeroizing::new(vec![0u8; length]);
    crate::crypto::fill_random(&mut inner)?;
    outer_seal(outer, epoch, id, &inner)
}

pub fn copy_chaff(outer: &Key, epoch: u32, id: Id, inner: &[u8]) -> Result<Vec<u8>> {
    outer_seal(outer, epoch, id, inner)
}

pub fn aux_id(vault: Id) -> Id {
    let digest = digest::digest(&digest::SHA256, &[b"tessera aux/v1".as_slice(), vault.as_bytes()].concat());
    let mut id = Id::default();
    id.0.copy_from_slice(&digest.as_ref()[..ID_LEN]);
    id
}

pub const AUX_OUTER: &str = "custom.outer";
pub const AUX_SEED: &str = "custom.seed";
pub const AUX_RATIO: &str = "custom.ratio";
pub const AUX_SEEDED: &str = "custom.seeded";
pub const AUX_ORD: &str = "custom.ord";
pub const AUX_DAY: &str = "custom.day";
pub const AUX_DAY_COUNT: &str = "custom.daycount";
pub const AUX_WEEK: &str = "custom.week";
pub const AUX_PAIRED: &str = "custom.paired";

pub const DAY_MILLIS: u64 = 24 * 60 * 60 * 1000;
pub const WEEK_MILLIS: u64 = 7 * DAY_MILLIS;

pub fn ratio_from_seed(seed: u64) -> f64 {
    let unit = (seed >> 11) as f64 / (1u64 << 53) as f64;
    MIN_RATIO + unit * (MAX_RATIO - MIN_RATIO)
}

pub fn target_for(ordinary: usize, ratio: f64) -> usize {
    let scaled = (ratio * ordinary as f64).round() as usize;
    scaled.max(FLOOR)
}

pub fn target_for_seed(ordinary: usize, seed: u64) -> usize {
    target_for(ordinary, ratio_from_seed(seed))
}

#[derive(Clone, Copy, Debug)]
pub struct ChaffClock {
    pub now: u64,
}

impl ChaffClock {
    pub fn day(self) -> u64 {
        self.now / DAY_MILLIS
    }

    pub fn week(self) -> u64 {
        self.now / WEEK_MILLIS
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChaffState {
    pub seed: u64,
    pub seeded: u64,
    pub ord: u64,
    pub day: u64,
    pub day_count: usize,
    pub week: u64,
    pub paired: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VaultSize {
    pub ordinary_entries: usize,
    pub opaque_rows: usize,
    pub opaque_bytes: usize,
    pub ordinary_bytes: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChaffStats {
    pub target: usize,
    pub ceiling: usize,
    pub byte_ceiling: usize,
    pub allowed: bool,
}

impl ChaffStats {
    pub fn of(state: &ChaffState, size: &VaultSize, allowed: bool) -> Self {
        let ratio = ratio_from_seed(state.seed);
        let ceiling = target_for(size.ordinary_entries, ratio);
        let byte_ceiling = size.ordinary_bytes.saturating_mul(2).saturating_add(4 * 1024 * 1024);
        Self { target: ceiling, ceiling, byte_ceiling, allowed }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChaffReason {
    KeepUp,
    Drip,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChaffPlan {
    pub add: usize,
    pub reasons: Vec<ChaffReason>,
    pub update: bool,
    pub state: ChaffState,
}

fn mix(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub fn chance(seed: u64, domain: &[u8], index: u64) -> f64 {
    let mut value = seed;
    for byte in domain {
        value = mix(value ^ u64::from(*byte));
    }
    value = mix(value ^ index);
    (value >> 11) as f64 / (1u64 << 53) as f64
}

pub fn drip_for_week(seed: u64, week: u64) -> usize {
    let roll = chance(seed, b"drip", week);
    if roll < 0.25 {
        0
    } else if roll < 0.75 {
        1
    } else {
        2
    }
}

pub fn plan(state: &ChaffState, size: &VaultSize, allowed: bool, now: u64, new_entries: usize) -> ChaffPlan {
    if !allowed || state.seed == 0 {
        return ChaffPlan { state: state.clone(), ..ChaffPlan::default() };
    }
    let clock = ChaffClock { now };
    let ratio = ratio_from_seed(state.seed);
    let mut next = state.clone();
    let mut plan = ChaffPlan { state: state.clone(), ..ChaffPlan::default() };
    let ceiling = target_for(size.ordinary_entries, ratio);
    let byte_ceiling = size.ordinary_bytes.saturating_mul(2).saturating_add(4 * 1024 * 1024);
    let mut opaque_rows = size.opaque_rows;
    let mut opaque_bytes = size.opaque_bytes;
    let day = clock.day();
    if next.day != day {
        next.day = day;
        next.day_count = 0;
        plan.update = true;
    }
    let seeded_marker = if next.seeded != 0 { next.seeded } else { now.max(1) };
    let initial = state.seeded == 0;
    let add_within = |want: usize, plan: &mut ChaffPlan, next: &mut ChaffState, opaque_rows: &mut usize, opaque_bytes: &mut usize| -> usize {
        let mut added = 0usize;
        for _ in 0..want {
            if *opaque_rows >= ceiling || *opaque_bytes >= byte_ceiling {
                break;
            }
            if !initial && next.day_count >= DAILY_CAP {
                break;
            }
            *opaque_rows += 1;
            *opaque_bytes += 2048;
            if !initial {
                next.day_count += 1;
            }
            added += 1;
        }
        plan.add += added;
        added
    };

    if initial {
        let want = ceiling.saturating_sub(opaque_rows);
        add_within(want, &mut plan, &mut next, &mut opaque_rows, &mut opaque_bytes);
        plan.reasons.push(ChaffReason::KeepUp);
        next.seeded = seeded_marker;
        next.day = day;
        next.day_count = 0;
        next.week = clock.week();
        next.ord = state.ord;
        plan.update = true;
        plan.state = next;
        return plan;
    }

    if new_entries > 0 {
        let mut wanted = 0usize;
        for step in 0..new_entries {
            let index = state.ord.saturating_add(step as u64);
            let roll = chance(state.seed, b"keep", index);
            if roll < ratio {
                wanted += 1;
            } else if ratio > 1.0 {
                let extra = chance(state.seed, b"extra", index);
                if extra < (ratio - 1.0) {
                    wanted += 1;
                }
            }
        }
        if wanted > 0 {
            let added = add_within(wanted, &mut plan, &mut next, &mut opaque_rows, &mut opaque_bytes);
            if added > 0 {
                plan.reasons.push(ChaffReason::KeepUp);
            }
        }
        next.ord = state.ord.saturating_add(new_entries as u64);
        plan.update = true;
    }

    let week = clock.week();
    if next.week != week {
        let mut weeks = next.week;
        while weeks < week {
            weeks += 1;
            let want = drip_for_week(state.seed, weeks);
            if want > 0 {
                let added = add_within(want, &mut plan, &mut next, &mut opaque_rows, &mut opaque_bytes);
                if added > 0 {
                    plan.reasons.push(ChaffReason::Drip);
                }
            }
        }
        next.week = week;
        plan.update = true;
    }
    if next.day != state.day || next.day_count != state.day_count || next.ord != state.ord || next.week != state.week || next.seeded != state.seeded {
        plan.update = true;
    }
    plan.state = next;
    plan
}

pub fn ordinary_bytes_of(rows: &[(Id, u32, Vec<u8>)], keys: &Keys, space: Space, outer: Option<&Key>) -> (usize, usize, usize) {
    let mut ordinary_bytes = 0usize;
    let mut opaque_rows = 0usize;
    let mut opaque_bytes = 0usize;
    for (id, epoch, blob) in rows {
        let ordinary_ok = keys.open_item(*id, *epoch, blob).is_ok();
        if ordinary_ok {
            ordinary_bytes += blob.len();
            continue;
        }
        if let Some(outer) = outer
            && outer_open(outer, *epoch, *id, blob).is_ok()
        {
            opaque_rows += 1;
            opaque_bytes += blob.len();
            continue;
        }
        if keys.open_item(*id, *epoch, blob).is_ok() {
            ordinary_bytes += blob.len();
        }
    }
    let _ = space;
    (ordinary_bytes, opaque_rows, opaque_bytes)
}

pub fn invalid_password() -> Error {
    invalid("the hidden password must be different from the ordinary one")
}

pub const TOMBSTONE: &str = "custom.deleted";
pub const ROOT: &str = "custom.hidden";
pub const TARGET: &str = "custom.of";
pub const DEAD: &str = "custom.dead";

pub fn space_tag(root: crate::clock::Stamp) -> Result<String> {
    serde_json::to_string(&root).map_err(|_| Error::Corrupt)
}

pub fn dead_tags(item: &Item) -> Vec<String> {
    item.value(DEAD).and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default()
}

pub fn tombstone_target(item: &Item) -> Option<crate::clock::Stamp> {
    item.value(TARGET).and_then(|value| serde_json::from_str(value).ok())
}

pub fn is_tombstone(item: &Item) -> bool {
    item.kind == crate::item::Kind::InboxKey && item.value(TOMBSTONE).is_some()
}

pub fn is_root(item: &Item) -> bool {
    item.kind == crate::item::Kind::InboxKey && item.value(ROOT).is_some()
}

impl HiddenKeys {
    pub fn seal_tombstone(&self, outer: &Key, epoch: u32, id: Id, plain_len: usize, root: bool, target: Option<crate::clock::Stamp>, dead: &[String], stamp: crate::clock::Stamp) -> Result<Vec<u8>> {
        let mut item = Item::new(id, crate::item::Kind::InboxKey, stamp);
        item.set(TOMBSTONE, Some("1".into()), false, stamp);
        if !dead.is_empty() {
            item.set(DEAD, Some(serde_json::to_string(dead).map_err(|_| Error::Corrupt)?), false, stamp);
        }
        if let Some(target) = target {
            item.set(TARGET, Some(serde_json::to_string(&target).map_err(|_| Error::Corrupt)?), false, stamp);
        }
        if root {
            item.set(ROOT, Some("1".into()), false, stamp);
        }
        self.seal_sized(outer, epoch, &item, plain_len)
    }

    pub fn seal_sized(&self, outer: &Key, epoch: u32, item: &Item, plain_len: usize) -> Result<Vec<u8>> {
        let mut plain = Zeroizing::new(serde_json::to_vec(item).map_err(|_| Error::Corrupt)?);
        let target = bucket_len(plain_len.max(plain.len()));
        plain.resize(target, b' ');
        let inner = Zeroizing::new(self.item.seal(&aad(HIDDEN_ITEM_PURPOSE, epoch, &item.id), &plain)?);
        outer_seal(outer, epoch, item.id, &inner)
    }
}

pub fn lineage() -> Result<Vector> {
    let mut vector = Vector::default();
    vector.set(Id::random()?, 1);
    Ok(vector)
}

pub fn fresh(device: Id) -> Result<Vector> {
    derive([&lineage()?], device)
}

pub fn ticker(device: Id) -> Id {
    let digest = digest::digest(&digest::SHA256, &[b"tessera/opaque/ticker/v1".as_slice(), device.as_bytes()].concat());
    let mut id = Id::default();
    id.0.copy_from_slice(&digest.as_ref()[..ID_LEN]);
    id
}

pub fn derive<'a>(replaced: impl IntoIterator<Item = &'a Vector>, device: Id) -> Result<Vector> {
    let mut vector = Vector::joined(replaced);
    vector.advance(ticker(device))?;
    Ok(vector)
}

pub fn random_below(bound: usize) -> Result<usize> {
    if bound == 0 {
        return Ok(0);
    }
    let bound = bound as u64;
    let zone = u64::MAX - u64::MAX % bound;
    loop {
        let mut bytes = [0u8; 8];
        crate::crypto::fill_random(&mut bytes)?;
        let value = u64::from_be_bytes(bytes);
        if value < zone {
            return Ok((value % bound) as usize);
        }
    }
}

pub fn random_unit() -> Result<f64> {
    let mut bytes = [0u8; 8];
    crate::crypto::fill_random(&mut bytes)?;
    Ok((u64::from_be_bytes(bytes) >> 11) as f64 / (1u64 << 53) as f64)
}

pub fn is_pristine(vector: &Vector) -> bool {
    let bytes = vector.to_bytes();
    vector.len() == 1 && bytes[ID_LEN..] == 1u64.to_be_bytes()
}

pub fn pair_warning(opaque_ids: usize, pristine_ids: usize, pristine_pairs: usize) -> usize {
    let model = pair_cap(opaque_ids);
    if pristine_ids < FLOOR / 2 {
        return model;
    }
    let share = pristine_pairs as f64 / pristine_ids as f64;
    let total = opaque_ids as f64;
    let estimate = (share * total + 2.0 * (share * (1.0 - share) * total).sqrt()).floor() as usize;
    model.min(estimate)
}

pub fn pair_cap(opaque_ids: usize) -> usize {
    let seeded = opaque_ids.min(FLOOR) as f64;
    let later = opaque_ids.saturating_sub(FLOOR) as f64;
    let spread = 2.0 * (LATE_PAIRS * (1.0 - LATE_PAIRS) * later).sqrt();
    (PAIR_SHARE * seeded + LATE_PAIRS * later + spread).floor() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_uses_the_shared_buckets() {
        assert_eq!(bucket_len(10), 1024);
        assert_eq!(bucket_len(1024), 1024);
        assert_eq!(bucket_len(1025), 1536);
        assert_eq!(pad(vec![1; 10]).len(), 1024);
        assert_eq!(pad(vec![1; 2000]).len(), 2048);
        for bucket in BUCKETS {
            assert_eq!(bucket_len(bucket), bucket);
        }
    }

    #[test]
    fn ratio_stays_in_the_band_and_is_deterministic() {
        for seed in 1u64..1000 {
            let ratio = ratio_from_seed(seed * 7919);
            assert!((MIN_RATIO..=MAX_RATIO).contains(&ratio));
            assert_eq!(ratio, ratio_from_seed(seed * 7919));
            assert_eq!(target_for(0, ratio), FLOOR);
            let target = target_for(1000, ratio);
            assert!((500..=1500).contains(&target));
        }
    }
}
