use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, io};

use crate::extension::{Engine, Place};

const KNOWN: [(&str, Engine, &str, &str); 7] = [
    ("Firefox", Engine::Firefox, "Firefox/Profiles", "Firefox.app"),
    ("LibreWolf", Engine::Firefox, "librewolf/Profiles", "LibreWolf.app"),
    ("Brave", Engine::Chromium, "BraveSoftware/Brave-Browser", "Brave Browser.app"),
    ("Chrome", Engine::Chromium, "Google/Chrome", "Google Chrome.app"),
    ("Chromium", Engine::Chromium, "Chromium", "Chromium.app"),
    ("Edge", Engine::Chromium, "Microsoft Edge", "Microsoft Edge.app"),
    ("Vivaldi", Engine::Chromium, "Vivaldi", "Vivaldi.app"),
];

pub fn places() -> Vec<Place> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let support = home.join("Library/Application Support");
    let folders = [PathBuf::from("/Applications"), home.join("Applications")];
    KNOWN
        .iter()
        .map(|(name, engine, profiles, bundle)| Place {
            name,
            engine: *engine,
            profiles: vec![support.join(profiles)],
            program: folders.iter().map(|folder| folder.join(bundle)).find(|app| app.is_dir()),
            apart: None,
        })
        .collect()
}

pub fn connect() {
    super::browsers::connect();
}

pub fn shipped() -> Option<PathBuf> {
    Some(env::current_exe().ok()?.parent()?.parent()?.join("Resources"))
}

pub fn open(program: &Path, file: &Path) -> io::Result<()> {
    match Command::new("/usr/bin/open").arg("-a").arg(program).arg(file).status()? {
        status if status.success() => Ok(()),
        status => Err(io::Error::other(status.to_string())),
    }
}
