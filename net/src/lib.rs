pub mod client;
pub mod codes;
pub mod convert;
pub mod identity;
pub mod invites;
pub mod pairing;
pub mod server;
pub mod tls;

pub mod pb {
    tonic::include_proto!("tessera.v2");
}

pub use client::PeerClient;
pub use codes::{Codes, RelayedCode};
pub use identity::Identity;
pub use invites::{Invites, LegacyDevice, legacy_devices, legacy_fingerprints};
pub use pairing::Invite;
pub use server::{Caller, Event, PeerService, Trust, serve};

pub const DEFAULT_PORT: u16 = 7700;
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
