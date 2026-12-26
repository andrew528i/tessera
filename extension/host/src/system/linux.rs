use std::path::Path;

const DESKTOP: &str = "dev.panzer.tessera.Desktop";
const DESKTOP_PATH: &str = "/Desktop";

pub fn started_by(browser: impl Fn(&Path) -> bool) -> bool {
    let parent = std::os::unix::process::parent_id();
    std::fs::read_link(format!("/proc/{parent}/exe")).is_ok_and(|path| browser(&path))
}

pub fn let_desktop_come_forward() {}

pub fn show_quick() -> Result<(), String> {
    zbus::block_on(async { zbus::Connection::session().await?.call_method(Some(DESKTOP), DESKTOP_PATH, Some(DESKTOP), "quick", &()).await })
        .map(drop)
        .map_err(|error| error.to_string())
}
