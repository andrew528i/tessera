use std::env;
use std::os::unix::fs::MetadataExt;

const VARIABLE: &str = "TESSERA_ISOLATED";

fn real_uid() -> u32 {
    std::fs::metadata("/proc/self").map(|metadata| metadata.uid()).unwrap_or(u32::MAX)
}

fn isolated_with(variable: Option<&str>, runtime: Option<&str>, bus: Option<&str>, uid: u32) -> bool {
    if variable != Some("1") {
        return false;
    }
    let Some(bus) = bus.filter(|value| !value.is_empty()) else {
        return false;
    };
    let bus = bus.split(',').next().unwrap_or_default().trim();
    if !bus.starts_with("unix:") {
        return false;
    }
    if bus == format!("unix:path=/run/user/{uid}/bus") {
        return false;
    }
    if let Some(runtime) = runtime.filter(|value| !value.is_empty())
        && bus == format!("unix:path={runtime}/bus")
    {
        return false;
    }
    true
}

fn verdict(guarded: bool, variable: Option<&str>, runtime: Option<&str>, bus: Option<&str>, uid: u32) -> bool {
    !guarded || isolated_with(variable, runtime, bus, uid)
}

pub fn isolated() -> bool {
    verdict(
        cfg!(any(debug_assertions, test)),
        env::var(VARIABLE).ok().as_deref(),
        env::var("XDG_RUNTIME_DIR").ok().as_deref(),
        env::var("DBUS_SESSION_BUS_ADDRESS").ok().as_deref(),
        real_uid(),
    )
}

pub fn check(part: &'static str) -> Result<(), String> {
    if isolated() {
        return Ok(());
    }
    Err(refusal(part))
}

fn refusal(part: &str) -> String {
    format!("{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private session bus)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wrapper_with_a_private_session_bus_passes_the_guard() {
        let uid = 1000;
        let private = Some("/tmp/tessera-run");
        let bus = Some("unix:path=/tmp/dbus-abc,guid=deadbeef");
        assert!(verdict(true, Some("1"), private, bus, uid));
        assert!(verdict(true, Some("1"), None, bus, uid), "a sandbox without XDG_RUNTIME_DIR still passes with a private bus");
        assert!(verdict(false, None, None, None, uid), "release builds behave as before");
        assert!(!verdict(true, None, private, bus, uid), "the wrapper must set TESSERA_ISOLATED=1");
        assert!(!verdict(true, Some("0"), private, bus, uid));
        assert!(!verdict(true, Some("yes"), private, bus, uid));
    }

    #[test]
    fn the_users_default_session_bus_is_always_refused() {
        let uid = 1000;
        let address = "unix:path=/run/user/1000/bus";
        assert!(!verdict(true, Some("1"), Some("/run/user/1000"), Some(address), uid));
        assert!(!verdict(true, Some("1"), Some("/tmp/other"), Some(address), uid));
        assert!(!verdict(true, Some("1"), Some("/run/user/1000"), Some(&format!("{address},guid=01")), uid));
        assert!(!verdict(true, Some("1"), Some("/run/user/1000"), None, uid), "an unset bus falls back to the default one");
        assert!(!verdict(true, Some("1"), Some("/run/user/1000"), Some(""), uid));
        assert!(!verdict(true, Some("1"), Some("/run/user/1000"), Some("tcp:host=localhost,port=1"), uid));
    }

    #[test]
    fn a_refusal_says_how_to_run_desktop_safely() {
        let message = refusal("the desktop portal");
        assert!(message.contains("the desktop portal"));
        assert!(message.contains("make -C desktop test"));
        assert!(message.contains("TESSERA_ISOLATED=1"));
    }
}
