use super::cocoa;

pub const ICON: &str = "";

pub fn program() -> String {
    std::env::current_exe().map(|path| path.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn set(enabled: bool, _exec: &str, _icon: &str) -> std::io::Result<()> {
    super::guard::check("the login item").map_err(std::io::Error::other)?;
    cocoa::login_item(enabled).map_err(std::io::Error::other)
}
