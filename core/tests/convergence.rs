use pollster::block_on;
use proptest::prelude::*;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::item::field;
use tessera_core::sync;
use tessera_core::{Change, Error, Hub, Kind, Vault};

const DEVICES: usize = 3;
const GROUP_NAMES: [&str; 3] = ["Work", "work", "Home"];
const FIELDS: [&str; 4] = [field::TITLE, field::USERNAME, field::PASSWORD, field::NOTES];

#[derive(Clone, Debug)]
enum Op {
    Create(usize),
    Edit { item: usize, field: usize, value: u8 },
    Clear { item: usize, field: usize },
    Trash(usize),
    Restore(usize),
    Purge(usize),
    Group(usize),
    Move { item: usize, group: Option<usize> },
    DeleteGroup(usize),
    Attach(usize),
    Detach(usize),
    Sync,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        3 => (0..DEVICES).prop_map(Op::Create),
        5 => (any::<usize>(), 0..FIELDS.len(), any::<u8>()).prop_map(|(item, field, value)| Op::Edit { item, field, value }),
        1 => (any::<usize>(), 0..FIELDS.len()).prop_map(|(item, field)| Op::Clear { item, field }),
        1 => any::<usize>().prop_map(Op::Trash),
        1 => any::<usize>().prop_map(Op::Restore),
        1 => any::<usize>().prop_map(Op::Purge),
        1 => (0..GROUP_NAMES.len()).prop_map(Op::Group),
        2 => (any::<usize>(), proptest::option::of(any::<usize>())).prop_map(|(item, group)| Op::Move { item, group }),
        1 => any::<usize>().prop_map(Op::DeleteGroup),
        1 => any::<usize>().prop_map(Op::Attach),
        1 => any::<usize>().prop_map(Op::Detach),
        4 => Just(Op::Sync),
    ]
}

fn tolerate(result: Result<(), Error>) {
    match result {
        Ok(()) | Err(Error::NotFound) | Err(Error::Invalid(_)) => {}
        Err(error) => panic!("unexpected error: {error}"),
    }
}

fn apply(vault: &mut Vault, hub: &mut Hub, op: &Op) {
    let items: Vec<_> = vault.items().unwrap().filter(|item| item.kind != Kind::Group).map(|item| item.id).collect();
    let groups: Vec<_> = vault.groups().unwrap().into_iter().map(|group| group.id).collect();
    let pick = |index: usize| items.get(index % items.len().max(1)).copied();
    match op {
        Op::Create(seed) => {
            tolerate(vault.create_item(Kind::Login, &[Change::set(field::TITLE, format!("item {seed}"))]).map(drop))
        }
        Op::Edit { item, field, value } => {
            if let Some(id) = pick(*item) {
                tolerate(vault.update(id, &[Change::set(FIELDS[*field], format!("v{value}"))]));
            }
        }
        Op::Clear { item, field } => {
            if let Some(id) = pick(*item) {
                tolerate(vault.update(id, &[Change::clear(FIELDS[*field])]));
            }
        }
        Op::Trash(item) => {
            if let Some(id) = pick(*item) {
                tolerate(vault.trash_item(id));
            }
        }
        Op::Restore(item) => {
            if let Some(id) = pick(*item) {
                tolerate(vault.restore_item(id));
            }
        }
        Op::Purge(item) => {
            if let Some(id) = pick(*item) {
                tolerate(vault.purge_item(id));
            }
        }
        Op::Group(name) => tolerate(vault.create_group(GROUP_NAMES[*name]).map(drop)),
        Op::Move { item, group } => {
            if let Some(id) = pick(*item) {
                let group = group.and_then(|group| groups.get(group % groups.len().max(1)).copied());
                tolerate(vault.move_to(id, group));
            }
        }
        Op::DeleteGroup(group) => {
            if let Some(group) = groups.get(group % groups.len().max(1)) {
                tolerate(vault.delete_group(*group));
            }
        }
        Op::Attach(item) => {
            if let Some(id) = pick(*item) {
                tolerate(vault.attach(id, "file.bin", &item.to_le_bytes()).map(drop));
            }
        }
        Op::Detach(item) => {
            if let Some(id) = pick(*item) {
                let attachment = vault.item(id).ok().and_then(|found| found.live_attachments().next().map(|(id, _)| *id));
                if let Some(attachment) = attachment {
                    tolerate(vault.detach(id, attachment));
                }
            }
        }
        Op::Sync => {
            block_on(sync::sync(vault, hub)).unwrap();
        }
    }
}

fn state(vault: &mut Vault) -> Vec<String> {
    let mut items: Vec<String> = vault.items().unwrap().map(|item| serde_json::to_string(item).unwrap()).collect();
    items.sort();
    items
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn devices_always_converge(ops in proptest::collection::vec((0..DEVICES, op()), 1..48)) {
        let dir = TempDir::new().unwrap();
        let mut hub = Hub::open(&dir.path().join("hub.db")).unwrap();
        let kdf = KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap();
        let mut first = Vault::create(&dir.path().join("0.db"), b"pw", kdf).unwrap();
        block_on(sync::sync(&mut first, &mut hub)).unwrap();
        let keys = first.keys().clone();
        let mut vaults = vec![first];
        for index in 1..DEVICES {
            let path = dir.path().join(format!("{index}.db"));
            block_on(sync::join(&path, &mut hub)).unwrap();
            vaults.push(Vault::with_keys(&path, keys.clone()).unwrap());
        }
        for (device, op) in &ops {
            apply(&mut vaults[*device], &mut hub, op);
        }
        for _ in 0..2 {
            for vault in &mut vaults {
                block_on(sync::sync(vault, &mut hub)).unwrap();
            }
        }
        let expected = state(&mut vaults[0]);
        for vault in &mut vaults[1..] {
            prop_assert_eq!(&state(vault), &expected);
        }
        let names: Vec<String> = vaults[0].groups().unwrap().iter().map(|group| group.name.to_lowercase()).collect();
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        prop_assert_eq!(names.len(), unique.len());
    }
}
