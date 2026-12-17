use zeroize::Zeroizing;

use crate::activity::{Activity, Action};
use crate::crypto::KdfParams;
use crate::error::Result;
use crate::id::Id;
use crate::vault::Vault;

pub struct Exported {
    pub activity: Id,
    pub data: Zeroizing<Vec<u8>>,
}

impl Vault {
    pub fn export(&mut self, password: &[u8], kdf: KdfParams, device_name: &str, now: u64) -> Result<Exported> {
        self.header()?.unlock(password)?;
        let count = self.entries()?.len();
        let old = crate::activity::old_activities(self)?;
        let data = Zeroizing::new(self.backup(password, kdf, now)?);
        let outcome = format!("{count} entries exported");
        let activity = self.write(|batch| {
            let action = Activity::new(Action::Export, now, device_name, "tessera backup", &outcome, "");
            crate::activity::save(batch, action, &old)
        })?;
        Ok(Exported { activity, data })
    }
}
