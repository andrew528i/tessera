use std::path::PathBuf;

const DESKTOP: &str = "dev.panzer.tessera.Desktop";
const DESKTOP_PATH: &str = "/Desktop";

pub fn parent_program() -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{}/exe", std::os::unix::process::parent_id())).ok()
}

pub fn show_desktop_unlock() -> Result<(), &'static str> {
    zbus::block_on(async { zbus::Connection::session().await?.call_method(Some(DESKTOP), DESKTOP_PATH, Some(DESKTOP), "quick", &()).await })
        .map(drop)
        .map_err(|error| {
            eprintln!("tessera-browser-host: Tessera Desktop did not open: {error}");
            "no_desktop"
        })
}
