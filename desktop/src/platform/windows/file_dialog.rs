use std::ptr;

use tessera_core::windows::wide;
use windows_sys::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

const LONGEST: usize = 32 * 1024;

pub fn choose(kind: &str, title: &str, suggested: &str, parent: u64) -> Result<Option<String>, String> {
    let saving = kind == "save";
    let mut file = vec![0u16; LONGEST];
    if saving {
        let name = wide(suggested);
        file[..name.len()].copy_from_slice(&name);
    }
    let title = wide(title);
    let filter: Vec<u16> = "Tessera (*.tessera)\0*.tessera\0\0".encode_utf16().collect();
    let extension = wide("tessera");
    let folder = std::env::var_os("USERPROFILE").map(wide);
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: ptr::with_exposed_provenance_mut(parent as usize),
        lpstrFilter: if saving { filter.as_ptr() } else { ptr::null() },
        lpstrFile: file.as_mut_ptr(),
        nMaxFile: LONGEST as u32,
        lpstrInitialDir: folder.as_ref().map_or(ptr::null(), |folder| folder.as_ptr()),
        lpstrTitle: title.as_ptr(),
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | if saving { 0 } else { OFN_FILEMUSTEXIST },
        lpstrDefExt: if saving { extension.as_ptr() } else { ptr::null() },
        ..Default::default()
    };
    if unsafe { if saving { GetSaveFileNameW(&mut dialog) } else { GetOpenFileNameW(&mut dialog) } } != 0 {
        let length = file.iter().position(|&unit| unit == 0).unwrap_or(file.len());
        return Ok(Some(String::from_utf16_lossy(&file[..length])));
    }
    match unsafe { CommDlgExtendedError() } {
        0 => Ok(None),
        code => Err(format!("the file dialog failed with code {code}")),
    }
}
