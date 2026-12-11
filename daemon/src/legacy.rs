use std::path::Path;

use serde::Deserialize;
use tessera_core::{Error, Result, files};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LegacyPeer {
    pub address: String,
    pub hub: String,
}

impl LegacyPeer {
    pub fn load(path: &Path) -> Result<Option<Self>> {
        files::read_optional(path)?
            .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| Error::Corrupt))
            .transpose()
    }
}
