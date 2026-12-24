use super::cocoa;

pub fn choose(kind: &str, title: &str, suggested: &str, _parent: u64) -> Result<Option<String>, String> {
    super::guard::check("the file dialog")?;
    Ok(cocoa::choose_file(kind == "save", title, suggested))
}
