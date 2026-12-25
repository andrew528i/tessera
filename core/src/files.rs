use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use crate::error::{Error, Result};

#[cfg(unix)]
pub fn create_private(path: &Path, new: bool) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new().write(true).create_new(new).create(!new).truncate(!new).mode(0o600).open(path)
}

#[cfg(unix)]
pub fn restrict(file: &File) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o600))
}

#[cfg(unix)]
pub fn create_private_directory(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(windows)]
pub use crate::windows::{create_private, create_private_directory};

#[cfg(windows)]
pub fn restrict(_: &File) -> io::Result<()> {
    Ok(())
}

pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let failed = |error: io::Error| Error::Invalid(format!("cannot write {}: {error}", path.display()));
    let temporary = path.with_extension("tmp");
    let mut file = create_private(&temporary, false).map_err(failed)?;
    restrict(&file).map_err(failed)?;
    file.write_all(bytes).map_err(failed)?;
    file.sync_all().map_err(failed)?;
    fs::rename(&temporary, path).map_err(failed)
}

pub fn read_optional(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::Invalid(format!("cannot read {}: {error}", path.display()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn private_files_are_replaced_whole_and_kept_private() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("secret");
        assert_eq!(read_optional(&path).unwrap(), None);
        write_private(&path, b"one").unwrap();
        write_private(&path, b"two").unwrap();
        assert_eq!(read_optional(&path).unwrap().as_deref(), Some(b"two".as_slice()));
        #[cfg(unix)]
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions()) & 0o777, 0o600);
        #[cfg(windows)]
        assert_eq!(crate::windows::allowed(&path).unwrap(), [crate::windows::user_sid().unwrap()]);
        assert!(!path.with_extension("tmp").exists());
    }
}
