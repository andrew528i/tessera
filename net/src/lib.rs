pub mod client;
pub mod codes;
mod convert;
pub mod devices;
pub mod identity;
pub mod pairing;
pub mod server;
pub mod tls;

pub mod pb {
    tonic::include_proto!("tessera.v1");
}

pub use client::HubClient;
pub use codes::{Codes, RelayedCode};
pub use devices::{Device, Devices};
pub use identity::Identity;
pub use pairing::Invite;
pub use server::{Event, HubService, serve};

pub const DEFAULT_PORT: u16 = 7700;
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
