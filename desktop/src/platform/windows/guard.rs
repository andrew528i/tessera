const VARIABLE: &str = "TESSERA_ISOLATED";

fn verdict(guarded: bool, variable: Option<&str>) -> bool {
    !guarded || variable == Some("1")
}

pub fn check(part: &'static str) -> Result<(), String> {
    if verdict(cfg!(any(debug_assertions, test)), std::env::var(VARIABLE).ok().as_deref()) {
        return Ok(());
    }
    Err(format!("{part} is refused: a debug build runs only with TESSERA_ISOLATED=1, on a machine without a real vault"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_marked_debug_build_and_every_release_build_run() {
        assert!(verdict(false, None));
        assert!(verdict(true, Some("1")));
        assert!(!verdict(true, None));
        assert!(!verdict(true, Some("0")));
    }
}
