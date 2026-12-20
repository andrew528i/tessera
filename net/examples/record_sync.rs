use std::fs;
use std::path::{Path, PathBuf};

use prost::Message;
use tempfile::TempDir;
use tessera_core::crypto::KdfParams;
use tessera_core::id::Id;
use tessera_core::item::field;
use tessera_core::protocol::{Blob, Hello, Page, Welcome};
use tessera_core::sync::{self, Applied, Remote, Replica};
use tessera_core::{Change, Header, Kind, Result, Vault};

const PASSWORD: &[u8] = b"correct horse battery";

fn kdf() -> KdfParams {
    KdfParams::with_cost(KdfParams::MIN_MEMORY_KIB, KdfParams::MIN_ITERATIONS, 1).unwrap()
}

struct Device {
    _dir: TempDir,
    path: PathBuf,
    name: String,
    vault: Option<Vault>,
}

impl Device {
    fn founder(name: &str) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let vault = Vault::create(&path, PASSWORD, kdf()).unwrap();
        Self { _dir: dir, path, name: format!("{name:-<43}"), vault: Some(vault) }
    }

    fn join(name: &str, from: &Device) -> Self {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("replica.db");
        let source = Replica::open(&from.path).unwrap();
        Replica::open(&path).unwrap().join(&source.header().unwrap().unwrap(), &source.statements().unwrap()).unwrap();
        Self { _dir: dir, path, name: format!("{name:-<43}"), vault: None }
    }

    fn unlock(&mut self) {
        self.vault = Some(Vault::unlock(&self.path, PASSWORD).unwrap());
    }

    fn vault(&mut self) -> &mut Vault {
        self.vault.as_mut().unwrap()
    }
}

struct Recorder {
    server: Replica,
    client: String,
    directory: PathBuf,
    counter: usize,
    run: usize,
}

impl Recorder {
    fn write(&mut self, kind: &str, data: &[u8]) {
        self.counter += 1;
        let path = self.directory.join(format!("{}-{:03}-{kind}.bin", self.run, self.counter));
        fs::write(path, data).unwrap();
    }
}

impl Remote for Recorder {
    async fn hello(&mut self, hello: Hello) -> Result<Welcome> {
        self.write("hello-request", &tessera_net::convert::hello_to(&hello).encode_to_vec());
        let welcome = self.server.welcome(&self.client, hello)?;
        self.write("welcome", &tessera_net::convert::welcome_to(&welcome).encode_to_vec());
        Ok(welcome)
    }

    async fn statements(&mut self, header: Option<Header>, statements: Vec<Vec<u8>>) -> Result<()> {
        let message = tessera_net::pb::StatementList { header: header.as_ref().map(tessera_net::convert::header_to), statements: statements.clone() };
        self.write("statements", &message.encode_to_vec());
        if self.server.members()?.devices.is_empty() {
            self.server.adopt(header.as_ref(), &statements).map(drop)
        } else {
            self.server.accept_statements(&self.client, header.as_ref(), &statements).map(drop)
        }
    }

    async fn pull(&mut self, since: u64) -> Result<Page> {
        let page = self.server.serve_pull(&self.client, since)?;
        self.write("pull-page", &tessera_net::convert::page_to(&page).encode_to_vec());
        Ok(page)
    }

    async fn push(&mut self, log: Id, page: Page) -> Result<Applied> {
        self.write("push-page", &tessera_net::convert::page_to(&page).encode_to_vec());
        self.server.accept_push(&self.client, log, &page)
    }

    async fn blob(&mut self, id: Id) -> Result<Option<Blob>> {
        self.server.blob(id)
    }

    async fn put_blob(&mut self, blob: Blob) -> Result<()> {
        self.server.accept_blob(&blob).map(drop)
    }

    async fn missing(&mut self) -> Result<Vec<Id>> {
        self.server.missing()
    }
}

fn sync(client: &mut Device, server: &mut Device, directory: &Path, run: usize) {
    let mut replica = Replica::open(&client.path).unwrap();
    let mut remote = Recorder {
        server: Replica::open(&server.path).unwrap(),
        client: client.name.clone(),
        directory: directory.to_path_buf(),
        counter: 0,
        run,
    };
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(sync::sync(&mut replica, &server.name, &mut remote)).unwrap();
}

fn main() {
    let mut args = std::env::args().skip(1);
    let directory = PathBuf::from(args.next().expect("output directory"));
    fs::create_dir_all(&directory).unwrap();

    let mut desk = Device::founder("desk");
    let stamp = tessera_core::clock::Stamp { millis: 1, counter: 0, device: Id([1; 16]) };
    let id = desk
        .vault()
        .create_item(
            Kind::Login,
            &[
                Change::set(field::TITLE, "Mail"),
                Change::set(field::USERNAME, "me@example.com"),
                Change::secret(field::PASSWORD, "from desk"),
                Change::set(field::URLS, "https://mail.example.com"),
            ],
        )
        .unwrap();
    let note = desk.vault().create_item(Kind::Note, &[Change::set(field::TITLE, "Scratch"), Change::set(field::NOTES, "note")]).unwrap();
    let header = desk.vault().header().unwrap();
    fs::write(directory.join("header.json"), header.to_bytes()).unwrap();
    for item in desk.vault().items().unwrap() {
        fs::write(directory.join(format!("item-{}.json", item.id)), serde_json::to_vec(item).unwrap()).unwrap();
    }
    let mut phone = Device::join("phone", &desk);
    phone.unlock();
    sync(&mut phone, &mut desk, &directory, 0);
    desk.vault().update(id, &[Change::secret(field::PASSWORD, "from desk again")]).unwrap();
    phone.vault().update(id, &[Change::set(field::USERNAME, "me@phone")]).unwrap();
    phone.vault().update(note, &[Change::set(field::NOTES, "phone note")]).unwrap();
    sync(&mut phone, &mut desk, &directory, 1);
    sync(&mut desk, &mut phone, &directory, 2);
    sync(&mut phone, &mut desk, &directory, 3);
    for (index, statement) in Replica::open(&desk.path).unwrap().statements().unwrap().into_iter().enumerate() {
        fs::write(directory.join(format!("statement-{index}.json")), statement).unwrap();
    }
    for (index, item) in desk.vault().items().unwrap().enumerate() {
        fs::write(directory.join(format!("item-{index}.json")), serde_json::to_vec(&item).unwrap()).unwrap();
    }
    let _ = stamp;
}
