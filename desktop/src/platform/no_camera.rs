use crate::camera::{Trouble, Viewer};

pub fn present() -> bool {
    false
}

pub fn watch(_chosen: &str, _viewer: &dyn Viewer) -> Result<(), Trouble> {
    Err(Trouble::Missing)
}
