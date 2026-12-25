use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use futures_lite::future;
use serde::Serialize;
use zbus::Connection;

use super::guard;

const FILE: &str = "dev.panzer.tessera.json";
const HELPER: &str = "tessera-browser-host";
const PLACEHOLDER: &str = "@HOST@";
const STORE: &str = "/nix/store";
const FIREFOX: &str = include_str!("../../../extension/host/firefox.json");
const CHROMIUM: &str = include_str!("../../../extension/host/chromium.json");
const PORTAL: &str = "org.freedesktop.portal.WebExtensions";

struct Browser {
    name: &'static str,
    programs: &'static [&'static str],
    folders: &'static [&'static str],
    manifests: &'static [&'static str],
    manifest: &'static str,
    flatpak: &'static str,
    snap: &'static str,
}

const BROWSERS: [Browser; 7] = [
    Browser {
        name: "Firefox",
        programs: &["firefox", "firefox-esr", "firefox-developer-edition"],
        folders: &[".mozilla", ".config/mozilla"],
        manifests: &[".mozilla/native-messaging-hosts", ".config/mozilla/native-messaging-hosts"],
        manifest: FIREFOX,
        flatpak: "org.mozilla.firefox",
        snap: "firefox",
    },
    Browser {
        name: "LibreWolf",
        programs: &["librewolf"],
        folders: &[".librewolf"],
        manifests: &[".librewolf/native-messaging-hosts"],
        manifest: FIREFOX,
        flatpak: "io.gitlab.librewolf-community",
        snap: "librewolf",
    },
    Browser {
        name: "Brave",
        programs: &["brave", "brave-browser", "brave-browser-stable"],
        folders: &[".config/BraveSoftware/Brave-Browser"],
        manifests: &[".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"],
        manifest: CHROMIUM,
        flatpak: "com.brave.Browser",
        snap: "brave",
    },
    Browser {
        name: "Chrome",
        programs: &["google-chrome", "google-chrome-stable"],
        folders: &[".config/google-chrome"],
        manifests: &[".config/google-chrome/NativeMessagingHosts"],
        manifest: CHROMIUM,
        flatpak: "com.google.Chrome",
        snap: "",
    },
    Browser {
        name: "Chromium",
        programs: &["chromium", "chromium-browser"],
        folders: &[".config/chromium"],
        manifests: &[".config/chromium/NativeMessagingHosts"],
        manifest: CHROMIUM,
        flatpak: "org.chromium.Chromium",
        snap: "chromium",
    },
    Browser {
        name: "Edge",
        programs: &["microsoft-edge", "microsoft-edge-stable"],
        folders: &[".config/microsoft-edge"],
        manifests: &[".config/microsoft-edge/NativeMessagingHosts"],
        manifest: CHROMIUM,
        flatpak: "com.microsoft.Edge",
        snap: "",
    },
    Browser {
        name: "Vivaldi",
        programs: &["vivaldi", "vivaldi-stable"],
        folders: &[".config/vivaldi"],
        manifests: &[".config/vivaldi/NativeMessagingHosts"],
        manifest: CHROMIUM,
        flatpak: "com.vivaldi.Vivaldi",
        snap: "vivaldi",
    },
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Apart {
    pub name: &'static str,
    pub kind: &'static str,
}

struct System {
    home: PathBuf,
    search: Vec<PathBuf>,
    flatpaks: Vec<PathBuf>,
    snaps: PathBuf,
}

impl System {
    fn current() -> Option<Self> {
        let home = std::env::home_dir().filter(|home| home.is_absolute())?;
        Some(Self {
            search: std::env::var_os("PATH").iter().flat_map(std::env::split_paths).filter(|folder| folder.is_absolute()).collect(),
            flatpaks: vec![PathBuf::from("/var/lib/flatpak/app"), home.join(".local/share/flatpak/app")],
            snaps: PathBuf::from("/snap"),
            home,
        })
    }

    fn snap(&self, browser: &Browser) -> bool {
        !browser.snap.is_empty() && self.snaps.join(browser.snap).is_dir()
    }

    fn sandbox(&self, browser: &Browser) -> Option<&'static str> {
        if self.snap(browser) {
            Some("snap")
        } else {
            self.flatpaks.iter().any(|folder| folder.join(browser.flatpak).is_dir()).then_some("flatpak")
        }
    }

    fn program(&self, browser: &Browser) -> bool {
        self.search
            .iter()
            .filter(|folder| !folder.starts_with(&self.snaps))
            .any(|folder| browser.programs.iter().any(|program| executable(&folder.join(program))))
    }

    fn present(&self, browser: &Browser) -> bool {
        self.program(browser) || self.sandbox(browser).is_some() || browser.folders.iter().any(|folder| self.home.join(folder).is_dir())
    }

    fn connect(&self, helper: &Path) -> std::io::Result<()> {
        let helper = helper.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        for browser in BROWSERS.iter().filter(|browser| self.present(browser)) {
            let wanted = browser.manifest.replace(PLACEHOLDER, &helper);
            for folder in browser.manifests {
                let file = self.home.join(folder).join(FILE);
                if works(&file, &wanted) {
                    continue;
                }
                fs::create_dir_all(self.home.join(folder))?;
                let temporary = file.with_extension("new");
                fs::write(&temporary, &wanted)?;
                fs::rename(&temporary, &file)?;
            }
        }
        Ok(())
    }

    fn apart(&self, portal: bool) -> Vec<Apart> {
        BROWSERS
            .iter()
            .filter(|browser| !(portal && browser.manifest == FIREFOX))
            .filter(|browser| self.snap(browser) || !self.program(browser))
            .filter_map(|browser| self.sandbox(browser).map(|kind| Apart { name: browser.name, kind }))
            .collect()
    }
}

fn executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|found| found.is_file() && found.permissions().mode() & 0o111 != 0)
}

fn works(file: &Path, wanted: &str) -> bool {
    let read = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok();
    let Some((current, wanted)) = fs::read_to_string(file).ok().and_then(|text| read(&text)).zip(read(wanted)) else {
        return false;
    };
    let same = ["name", "type", "allowed_extensions", "allowed_origins"].iter().all(|key| current[key] == wanted[key]);
    same && current["path"].as_str().is_some_and(|helper| executable(Path::new(helper)))
}

fn helper(own: Option<PathBuf>, search: &[PathBuf]) -> Option<PathBuf> {
    own.into_iter()
        .filter_map(|own| own.parent().map(Path::to_path_buf))
        .chain(search.iter().cloned())
        .filter(|folder| !folder.starts_with(STORE))
        .map(|folder| folder.join(HELPER))
        .find(|helper| executable(helper))
}

fn portal() -> bool {
    future::block_on(async {
        let connection = Connection::session().await?;
        let reply = connection
            .call_method(Some("org.freedesktop.portal.Desktop"), "/org/freedesktop/portal/desktop", Some("org.freedesktop.DBus.Introspectable"), "Introspect", &())
            .await?;
        Ok::<_, zbus::Error>(reply.body().deserialize::<String>()?.contains(PORTAL))
    })
    .unwrap_or(false)
}

pub fn connect() {
    if let Err(error) = guard::check("connecting browsers") {
        eprintln!("{error}");
        return;
    }
    let Some(system) = System::current() else {
        return;
    };
    let Some(helper) = helper(std::env::current_exe().ok(), &system.search) else {
        return;
    };
    if let Err(error) = system.connect(&helper) {
        eprintln!("Browsers cannot find the Tessera helper: {error}");
    }
}

pub fn apart() -> Vec<Apart> {
    if guard::check("looking for browsers").is_err() {
        return Vec::new();
    }
    System::current().map(|system| system.apart(portal())).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn program(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn system(root: &Path) -> (System, PathBuf) {
        let helper = root.join("usr/bin").join(HELPER);
        program(&helper);
        let system = System { home: root.join("home"), search: vec![root.join("usr/bin")], flatpaks: vec![root.join("flatpak")], snaps: root.join("snap") };
        (system, helper)
    }

    fn named(system: &System, folder: &str) -> Option<String> {
        let text = fs::read_to_string(system.home.join(folder).join(FILE)).ok()?;
        serde_json::from_str::<serde_json::Value>(&text).unwrap()["path"].as_str().map(str::to_owned)
    }

    #[test]
    fn a_browser_learns_where_the_helper_is_even_before_its_first_start() {
        let root = tempfile::tempdir().unwrap();
        let (system, helper) = system(root.path());
        system.connect(&helper).unwrap();
        assert!(!system.home.exists(), "nothing is written without a browser");
        program(&root.path().join("usr/bin/firefox"));
        fs::create_dir_all(system.home.join(".config/BraveSoftware/Brave-Browser")).unwrap();
        system.connect(&helper).unwrap();
        let path = helper.to_str().map(str::to_owned);
        assert_eq!(named(&system, ".mozilla/native-messaging-hosts"), path);
        assert_eq!(named(&system, ".config/mozilla/native-messaging-hosts"), path, "newer Firefox versions keep their files here");
        assert_eq!(named(&system, ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"), path);
        assert!(!system.home.join(".config/chromium").exists(), "a browser nobody installed gets no folder");
        program(&root.path().join("usr/bin/chromium"));
        system.connect(&helper).unwrap();
        assert_eq!(named(&system, ".config/chromium/NativeMessagingHosts"), path, "a browser installed later is found the next time");
    }

    #[test]
    fn a_file_that_works_is_left_to_whoever_wrote_it() {
        let root = tempfile::tempdir().unwrap();
        let (system, helper) = system(root.path());
        let theirs = root.path().join("package/helper");
        program(&theirs);
        let managed = root.path().join("package/firefox.json");
        fs::write(&managed, FIREFOX.replace(PLACEHOLDER, theirs.to_str().unwrap())).unwrap();
        let link = system.home.join(".mozilla/native-messaging-hosts").join(FILE);
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&managed, &link).unwrap();
        let plain = system.home.join(".config/mozilla/native-messaging-hosts").join(FILE);
        fs::create_dir_all(plain.parent().unwrap()).unwrap();
        fs::copy(&managed, &plain).unwrap();
        system.connect(&helper).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), managed);
        assert_eq!(named(&system, ".config/mozilla/native-messaging-hosts").as_deref(), theirs.to_str());
        fs::remove_file(&theirs).unwrap();
        system.connect(&helper).unwrap();
        assert_eq!(named(&system, ".config/mozilla/native-messaging-hosts").as_deref(), helper.to_str(), "a helper that is gone is replaced");
        assert_eq!(named(&system, ".mozilla/native-messaging-hosts").as_deref(), helper.to_str());
        assert!(fs::read_to_string(&managed).unwrap().contains("package/helper"), "the package's own file is never written");
    }

    #[test]
    fn a_browser_kept_apart_is_named_with_the_reason() {
        let root = tempfile::tempdir().unwrap();
        let (system, _) = system(root.path());
        fs::create_dir_all(root.path().join("snap/firefox")).unwrap();
        fs::create_dir_all(root.path().join("snap/chromium")).unwrap();
        fs::create_dir_all(root.path().join("flatpak/com.brave.Browser")).unwrap();
        fs::create_dir_all(root.path().join("flatpak/com.google.Chrome")).unwrap();
        program(&root.path().join("usr/bin/firefox"));
        program(&root.path().join("usr/bin/google-chrome"));
        let kept = |portal| system.apart(portal).into_iter().map(|found| (found.name, found.kind)).collect::<Vec<_>>();
        assert_eq!(kept(false), [("Firefox", "snap"), ("Brave", "flatpak"), ("Chromium", "snap")], "Ubuntu's firefox program only starts the snap, and an ordinary Chrome beside the Flatpak works");
        assert_eq!(kept(true), [("Brave", "flatpak"), ("Chromium", "snap")], "the desktop portal starts the helper for Firefox");
    }

    #[test]
    fn the_helper_is_never_named_by_a_store_path() {
        let root = tempfile::tempdir().unwrap();
        let (system, installed) = system(root.path());
        assert_eq!(helper(Some(PathBuf::from("/nix/store/abc-tessera-desktop/bin/.tessera-desktop-wrapped")), &system.search), Some(installed.clone()));
        assert_eq!(helper(Some(installed.with_file_name("tessera-desktop")), &[]), Some(installed));
        assert_eq!(helper(None, &[root.path().to_path_buf()]), None);
    }
}
