use std::path::Path;

use serde::{Deserialize, Serialize};
use tessera_core::{Error, Result, files};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub address: String,
    pub hub: String,
}

impl Peer {
    pub fn load(path: &Path) -> Result<Option<Self>> {
        files::read_optional(path)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt))
            .transpose()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        files::write_private(path, &serde_json::to_vec_pretty(self).map_err(|_| Error::Corrupt)?)
    }
}
