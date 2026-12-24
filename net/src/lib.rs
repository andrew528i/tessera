pub mod arrival;
pub mod client;
pub mod codes;
pub mod convert;
pub mod guests;
pub mod identity;
pub mod invites;
pub mod lan;
pub mod obstacle;
pub mod pairing;
pub mod server;
pub mod tls;

pub mod pb {
    tonic::include_proto!("tessera.v2");
}

pub use arrival::{Arrival, ArrivalOptions, ArrivalStage, ArrivalView};
pub use client::PeerClient;
pub use codes::{Codes, RelayedCode};
pub use guests::{GuestState, GuestView, Guests};
pub use identity::Identity;
pub use invites::{Invites, LegacyDevice, legacy_devices, legacy_fingerprints};
pub use obstacle::{Network, Obstacle};
pub use pairing::{Invite, JoinCode, Scanned};
pub use server::{Caller, Event, PeerService, Trust, reach, serve};

pub const DEFAULT_PORT: u16 = 7700;
pub const MAX_MESSAGE: usize = 16 * 1024 * 1024;
