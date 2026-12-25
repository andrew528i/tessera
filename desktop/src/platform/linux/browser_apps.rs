use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, io, thread};

use crate::extension::{Engine, Place};

const KNOWN: [(&str, Engine, &[&str], &[&str]); 7] = [
    ("Firefox", Engine::Firefox, &[".mozilla/firefox", ".config/mozilla/firefox"], &["firefox", "firefox-esr"]),
    ("LibreWolf", Engine::Firefox, &[".librewolf"], &["librewolf"]),
    ("Brave", Engine::Chromium, &[".config/BraveSoftware/Brave-Browser"], &["brave", "brave-browser"]),
    ("Chrome", Engine::Chromium, &[".config/google-chrome"], &["google-chrome-stable", "google-chrome"]),
    ("Chromium", Engine::Chromium, &[".config/chromium"], &["chromium", "chromium-browser"]),
    ("Edge", Engine::Chromium, &[".config/microsoft-edge"], &["microsoft-edge-stable", "microsoft-edge"]),
    ("Vivaldi", Engine::Chromium, &[".config/vivaldi"], &["vivaldi-stable", "vivaldi"]),
];

pub fn places() -> Vec<Place> {
    let Some(home) = env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let folders: Vec<PathBuf> = env::var_os("PATH").map(|path| env::split_paths(&path).collect()).unwrap_or_default();
    KNOWN
        .iter()
        .map(|(name, engine, profiles, programs)| Place {
            name,
            engine: *engine,
            profiles: profiles.iter().map(|folder| home.join(folder)).collect(),
            program: programs.iter().find_map(|program| folders.iter().map(|folder| folder.join(program)).find(|file| file.is_file())),
        })
        .collect()
}

pub fn shipped() -> Option<PathBuf> {
    Some(env::current_exe().ok()?.parent()?.parent()?.join("share/tessera-desktop"))
}

pub fn open(program: &Path, file: &Path) -> io::Result<()> {
    let mut started = Command::new(program).arg(file).spawn()?;
    thread::spawn(move || started.wait());
    Ok(())
}
