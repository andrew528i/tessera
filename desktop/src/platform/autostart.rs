use std::fs;
use std::path::{Path, PathBuf};

const ENTRY: &str = "dev.panzer.tessera.Desktop.desktop";
const TEMPLATE: &str = "[Desktop Entry]\nType=Application\nName=Tessera\nComment=Start Tessera in the background\nExec={exec} --service\nIcon={icon}\nTerminal=false\nNoDisplay=true\nX-GNOME-Autostart-enabled=true\n";

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .unwrap_or_else(std::env::temp_dir)
}

pub fn path_in(config: &Path) -> PathBuf {
    config.join("autostart").join(ENTRY)
}

pub fn path() -> PathBuf {
    path_in(&config_home())
}

pub fn content(exec: &str, icon: &str) -> String {
    TEMPLATE.replace("{exec}", exec).replace("{icon}", icon)
}

#[cfg(test)]
pub fn enabled_in(config: &Path) -> bool {
    fs::read_to_string(path_in(config)).is_ok_and(|text| text.lines().any(|line| line.trim() == "X-GNOME-Autostart-enabled=true"))
}

pub fn set(enabled: bool, exec: &str, icon: &str) -> std::io::Result<()> {
    let target = path();
    if enabled {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(target, content(exec, icon))
    } else {
        match fs::remove_file(&target) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}

const LAUNCHER: &str = "tessera-desktop";
const STORE: &str = "/nix/store";

pub fn program() -> String {
    launcher(std::env::current_exe().ok(), std::env::var_os("PATH"))
}

fn launcher(exe: Option<PathBuf>, search: Option<std::ffi::OsString>) -> String {
    if let Some(exe) = exe.filter(|exe| !exe.starts_with(STORE)) {
        return exe.to_string_lossy().into_owned();
    }
    search
        .iter()
        .flat_map(std::env::split_paths)
        .filter(|directory| directory.is_absolute() && !directory.starts_with(STORE))
        .map(|directory| directory.join(LAUNCHER))
        .find(|candidate| candidate.is_file())
        .map_or_else(|| LAUNCHER.to_owned(), |candidate| candidate.to_string_lossy().into_owned())
}

pub const ICON: &str = "dev.panzer.tessera.Desktop";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_the_app_in_the_background() {
        let text = content("/nix/store/x/bin/tessera-desktop", ICON);
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("Exec=/nix/store/x/bin/tessera-desktop --service\n"));
        assert!(text.contains("Type=Application\n"));
        assert!(text.contains("NoDisplay=true\n"));
        assert!(text.contains("X-GNOME-Autostart-enabled=true\n"));
    }

    #[test]
    fn turning_autostart_on_and_off_writes_the_file_in_the_user_config() {
        let config = tempfile::tempdir().unwrap();
        assert!(!enabled_in(config.path()));
        let path = path_in(config.path());
        assert_eq!(path.file_name().unwrap(), "dev.panzer.tessera.Desktop.desktop");
        assert_eq!(path.parent().unwrap().file_name().unwrap(), "autostart");
        let directory = path.parent().unwrap();
        fs::create_dir_all(directory).unwrap();
        fs::write(&path, content("/tmp/tessera-desktop", ICON)).unwrap();
        assert!(enabled_in(config.path()));
        fs::remove_file(&path).unwrap();
        assert!(!enabled_in(config.path()));
    }

    #[test]
    fn a_nix_store_binary_starts_through_the_launcher_on_the_path() {
        let profile = tempfile::tempdir().unwrap();
        let wrapped = PathBuf::from("/nix/store/abc-tessera-desktop-1.3.0/bin/.tessera-desktop-wrapped");
        assert_eq!(launcher(Some(wrapped.clone()), None), "tessera-desktop", "never the store path of the wrapped binary");
        let search = std::env::join_paths(["/nix/store/abc-tessera-desktop-1.3.0/bin".into(), profile.path().to_path_buf()]).unwrap();
        assert_eq!(launcher(Some(wrapped.clone()), Some(search.clone())), "tessera-desktop", "a profile without the launcher is skipped");
        fs::write(profile.path().join("tessera-desktop"), "").unwrap();
        assert_eq!(launcher(Some(wrapped), Some(search)), profile.path().join("tessera-desktop").to_string_lossy(), "the launcher in a stable profile");
        assert_eq!(launcher(Some(PathBuf::from("/usr/bin/tessera-desktop")), None), "/usr/bin/tessera-desktop", "an ordinary install keeps its own path");
    }

    #[test]
    fn removing_a_missing_entry_is_not_an_error() {
        let config = tempfile::tempdir().unwrap();
        let target = path_in(config.path());
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        assert!(!target.exists());
        fs::remove_file(&target).ok();
        assert!(!enabled_in(config.path()));
    }
}
