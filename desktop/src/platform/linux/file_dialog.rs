use std::path::PathBuf;

use ashpd::WindowIdentifier;
use ashpd::desktop::file_chooser::{FileFilter, SelectedFiles};

pub fn choose(kind: &str, title: &str, suggested: &str, parent: u64) -> Result<Option<String>, String> {
    futures_lite::future::block_on(choose_async(kind, title, suggested, parent))
}

fn parent_window(xid: u64) -> Option<WindowIdentifier> {
    (xid != 0).then(|| WindowIdentifier::from_xid(xid))
}

async fn choose_async(kind: &str, title: &str, suggested: &str, parent: u64) -> Result<Option<String>, String> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let request = if kind == "save" {
        let mut builder = SelectedFiles::save_file().identifier(parent_window(parent)).title(title).modal(true).current_name(suggested);
        if let Some(home) = &home {
            builder = builder.current_folder(home.as_path()).map_err(|error| error.to_string())?;
        }
        builder.filter(FileFilter::new("Tessera (*.tessera)").glob("*.tessera")).send().await
    } else {
        let mut builder = SelectedFiles::open_file().identifier(parent_window(parent)).title(title).modal(true);
        if let Some(folder) = Some(crate::native::downloads_folder()).filter(|folder| folder.is_dir()).or(home) {
            builder = builder.current_folder(folder).map_err(|error| error.to_string())?;
        }
        if kind == "backup" {
            builder = builder
                .filter(FileFilter::new(&format!("{} (*.tessera)", crate::native::tr("Tessera backup"))).glob("*.tessera"))
                .filter(FileFilter::new(&crate::native::tr("All files")).glob("*"));
        }
        builder.send().await
    };
    let selected = match request {
        Ok(request) => request.response(),
        Err(error) => return Err(error.to_string()),
    };
    match selected {
        Ok(files) => match files.uris().first() {
            Some(uri) => uri_to_path(uri.as_str()).map(Some).ok_or_else(|| format!("{uri} is not a local file")),
            None => Ok(None),
        },
        Err(ashpd::Error::Response(ashpd::desktop::ResponseError::Cancelled)) => Ok(None),
        Err(ashpd::Error::Portal(ashpd::PortalError::Cancelled(_))) => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn uri_to_path(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok().map(|path| path.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_become_local_paths() {
        assert_eq!(uri_to_path("file:///home/tester/My%20vault.tessera").as_deref(), Some("/home/tester/My vault.tessera"));
        assert_eq!(uri_to_path("file:///tmp/in.xml").as_deref(), Some("/tmp/in.xml"));
        assert_eq!(uri_to_path("https://example.com/a"), None);
        assert_eq!(uri_to_path("not a uri"), None);
    }

    #[test]
    fn the_dialog_belongs_to_the_x11_window_that_asked_for_it() {
        assert_eq!(parent_window(0x3600013).map(|parent| parent.to_string()).as_deref(), Some("x11:3600013"));
        assert!(parent_window(0).is_none(), "Wayland and an unknown window give no parent");
    }
}
