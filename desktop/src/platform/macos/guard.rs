use std::path::Path;

fn verdict(guarded: bool, variable: Option<&str>, home: Option<&str>) -> bool {
    !guarded || (variable == Some("1") && home.is_some_and(|home| Path::new(home).is_absolute() && !home.contains("Library/Application Support")))
}

pub fn isolated() -> bool {
    verdict(cfg!(any(debug_assertions, test)), std::env::var("TESSERA_ISOLATED").ok().as_deref(), std::env::var("TESSERA_HOME").ok().as_deref())
}

pub fn check(part: &'static str) -> Result<(), String> {
    if isolated() {
        return Ok(());
    }
    Err(format!("{part} is refused: run Desktop through make -C desktop test (TESSERA_ISOLATED=1 and a private TESSERA_HOME)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_development_build_never_touches_the_users_own_vault() {
        assert!(verdict(true, Some("1"), Some("/tmp/tessera-home")));
        assert!(verdict(false, None, None), "release builds behave as installed");
        assert!(!verdict(true, None, Some("/tmp/tessera-home")));
        assert!(!verdict(true, Some("1"), None));
        assert!(!verdict(true, Some("1"), Some("relative")));
        assert!(!verdict(true, Some("1"), Some("/Users/ann/Library/Application Support/Tessera")));
    }
}
