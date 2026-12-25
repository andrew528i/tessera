use std::path::{Path, PathBuf};

use super::cocoa::{self, Removal};
use super::service::Service;
use super::{autostart, browsers, permission};
use crate::native::tr;

fn bundle(program: &Path) -> Option<PathBuf> {
    program.ancestors().find(|folder| folder.extension().is_some_and(|extension| extension == "app")).map(Path::to_path_buf)
}

fn interface_cache() -> PathBuf {
    std::env::home_dir().unwrap_or_default().join("Library/Caches/tessera-desktop")
}

fn asked() -> Removal {
    let answer = cocoa::confirm_removal(
        &tr("Remove Tessera from this Mac?"),
        &tr("Tessera moves to the Trash and stops filling in your browsers. Your vault stays on this Mac unless you choose otherwise."),
        Some(&tr("Also move the vault to the Trash")),
        &tr("Remove"),
        &tr("Cancel"),
    );
    if !matches!(answer, Removal::ProgramAndVault) {
        return answer;
    }
    match cocoa::confirm_removal(
        &tr("Move the vault to the Trash too?"),
        &tr("If no other device has this vault and you have no backup, its passwords are lost when you empty the Trash."),
        None,
        &tr("Move to the Trash"),
        &tr("Cancel"),
    ) {
        Removal::No => Removal::No,
        _ => Removal::ProgramAndVault,
    }
}

pub fn remove() -> bool {
    let answer = asked();
    if matches!(answer, Removal::No) {
        return false;
    }
    if let Err(error) = autostart::set(false, "", autostart::ICON) {
        eprintln!("The login item stays: {error}");
    }
    if let Err(error) = browsers::disconnect() {
        eprintln!("A browser keeps the entry of the Tessera helper: {error}");
    }
    permission::forget();
    Service::stop();
    if matches!(answer, Removal::ProgramAndVault) {
        cocoa::trash(&tessera_api::home().to_string_lossy());
    }
    for cache in [super::cache_dir(), interface_cache()] {
        if cache.exists() {
            cocoa::trash(&cache.to_string_lossy());
        }
    }
    if let Some(bundle) = std::env::current_exe().ok().as_deref().and_then(bundle) {
        cocoa::trash(&bundle.to_string_lossy());
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_application_itself_is_removed_never_the_folder_around_it() {
        assert_eq!(bundle(Path::new("/Applications/Tessera.app/Contents/MacOS/tessera-desktop")), Some(PathBuf::from("/Applications/Tessera.app")));
        assert_eq!(bundle(Path::new("/Users/ann/tessera/target/debug/tessera-desktop")), None);
    }
}
