use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const FILE: &str = "NativeMessagingHosts/dev.panzer.tessera.json";
const SHARED: &str = "Google/Chrome";
const PLACEHOLDER: &str = "@HOST@";
const FIREFOX: &str = include_str!("../../../../extension/host/firefox.json");
const CHROMIUM: &str = include_str!("../../../../extension/host/chromium.json");
const BROWSERS: [(&str, &str); 8] = [
    ("Mozilla", FIREFOX),
    ("LibreWolf", FIREFOX),
    ("Google/Chrome", CHROMIUM),
    ("Chromium", CHROMIUM),
    ("BraveSoftware/Brave-Browser", CHROMIUM),
    ("Microsoft Edge", CHROMIUM),
    ("Vivaldi", CHROMIUM),
    ("Arc/User Data", CHROMIUM),
];

fn installed(helper: &Path) -> bool {
    !helper.starts_with("/Volumes") && !helper.components().any(|part| part.as_os_str() == "AppTranslocation")
}

fn root() -> Option<PathBuf> {
    if std::env::var_os("TESSERA_HOME").is_some() {
        return Some(tessera_api::home().join("browsers"));
    }
    std::env::home_dir().map(|home| home.join("Library/Application Support"))
}

fn connect_in(root: &Path, helper: &Path) -> std::io::Result<()> {
    let helper = helper.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    let present: Vec<(&str, &str)> = BROWSERS.into_iter().filter(|(browser, _)| root.join(browser).is_dir()).collect();
    let shared = present.iter().any(|(_, manifest)| *manifest == CHROMIUM).then_some((SHARED, CHROMIUM));
    for (browser, manifest) in present.into_iter().chain(shared) {
        let file = root.join(browser).join(FILE);
        let wanted = manifest.replace(PLACEHOLDER, &helper);
        if fs::read_to_string(&file).is_ok_and(|current| current == wanted) {
            continue;
        }
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let temporary = file.with_extension("new");
        fs::write(&temporary, wanted)?;
        fs::rename(&temporary, &file)?;
    }
    Ok(())
}

pub fn connect() {
    let Some((root, helper)) = root().zip(std::env::current_exe().ok().map(|program| program.with_file_name("tessera-browser-host"))) else {
        return;
    };
    if !installed(&helper) || !helper.is_file() {
        return;
    }
    if let Err(error) = connect_in(&root, &helper) {
        eprintln!("Browsers cannot find the Tessera helper: {error}");
    }
}

pub fn disconnect() -> std::io::Result<()> {
    let Some(root) = root() else {
        return Ok(());
    };
    for (browser, _) in BROWSERS {
        match fs::remove_file(root.join(browser).join(FILE)) {
            Err(error) if error.kind() != ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_browsers_that_exist_learn_where_the_helper_is() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("Mozilla")).unwrap();
        fs::create_dir_all(root.path().join("Arc/User Data")).unwrap();
        let helper = Path::new("/Applications/Tessera.app/Contents/MacOS/tessera-browser-host");
        connect_in(root.path(), helper).unwrap();
        let read = |browser: &str| -> serde_json::Value { serde_json::from_str(&fs::read_to_string(root.path().join(browser).join(FILE)).unwrap()).unwrap() };
        assert_eq!(read("Mozilla")["path"], helper.to_str().unwrap());
        assert_eq!(read("Mozilla")["allowed_extensions"][0], "tessera@panzer.dev");
        assert!(read("Arc/User Data")["allowed_origins"][0].as_str().unwrap().starts_with("chrome-extension://"));
        assert!(!root.path().join("Vivaldi").exists(), "a browser nobody installed gets no folder");
        assert_eq!(read("Google/Chrome")["path"], helper.to_str().unwrap(), "Brave looks for helpers in the folder of Chrome");
    }

    #[test]
    fn a_mac_with_only_firefox_gets_no_chrome_folder() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir_all(root.path().join("Mozilla")).unwrap();
        connect_in(root.path(), Path::new("/Applications/Tessera.app/Contents/MacOS/tessera-browser-host")).unwrap();
        assert!(root.path().join("Mozilla").join(FILE).is_file());
        assert!(!root.path().join("Google").exists());
    }

    #[test]
    fn a_copy_on_a_disk_image_is_never_announced_to_browsers() {
        assert!(!installed(Path::new("/Volumes/Tessera/Tessera.app/Contents/MacOS/tessera-browser-host")));
        assert!(!installed(Path::new("/private/var/folders/a/AppTranslocation/B/d/Tessera.app/Contents/MacOS/tessera-browser-host")));
        assert!(installed(Path::new("/Applications/Tessera.app/Contents/MacOS/tessera-browser-host")));
    }
}
