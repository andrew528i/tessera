use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT};
use windows_sys::Win32::Security::{GetTokenInformation, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, CreateDirectoryW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_CREATION_DISPOSITION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, TRUNCATE_EXISTING,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn succeeded(result: i32) -> io::Result<()> {
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

unsafe fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = ptr::null_mut();
    succeeded(unsafe { ConvertSidToStringSidW(sid, &mut text) })?;
    let length = (0..).take_while(|&index| unsafe { *text.add(index) } != 0).count();
    let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    unsafe { LocalFree(text.cast()) };
    Ok(sid)
}

pub fn user_sid() -> io::Result<String> {
    let mut token = ptr::null_mut();
    succeeded(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    token_user(&unsafe { OwnedHandle::from_raw_handle(token) })
}

pub fn token_user(token: &impl AsRawHandle) -> io::Result<String> {
    let mut length = 0;
    unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, ptr::null_mut(), 0, &mut length) };
    let mut buffer = vec![0u64; (length as usize).div_ceil(size_of::<u64>())];
    succeeded(unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, buffer.as_mut_ptr().cast(), length, &mut length) })?;
    unsafe { sid_text((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid) }
}

pub fn owner(handle: &impl AsRawHandle) -> io::Result<String> {
    let (mut sid, mut descriptor) = (ptr::null_mut(), ptr::null_mut());
    let status = unsafe {
        GetSecurityInfo(handle.as_raw_handle(), SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, &mut sid, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), &mut descriptor)
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let owner = unsafe { sid_text(sid) };
    unsafe { LocalFree(descriptor) };
    owner
}

pub struct Access {
    descriptor: PSECURITY_DESCRIPTOR,
}

unsafe impl Send for Access {}
unsafe impl Sync for Access {}

impl Access {
    pub fn file() -> io::Result<Self> {
        let user = user_sid()?;
        Self::parse(&format!("O:{user}D:P(A;;FA;;;{user})"))
    }

    pub fn directory() -> io::Result<Self> {
        let user = user_sid()?;
        Self::parse(&format!("O:{user}D:P(A;OICI;FA;;;{user})"))
    }

    pub fn pipe() -> io::Result<Self> {
        let user = user_sid()?;
        Self::parse(&format!("O:{user}D:P(D;;GA;;;NU)(A;;GA;;;{user})"))
    }

    pub fn parse(definition: &str) -> io::Result<Self> {
        let mut descriptor = ptr::null_mut();
        succeeded(unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(definition).as_ptr(), SDDL_REVISION_1, &mut descriptor, ptr::null_mut())
        })?;
        Ok(Self { descriptor })
    }

    pub fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: self.descriptor, bInheritHandle: 0 }
    }
}

impl Drop for Access {
    fn drop(&mut self) {
        unsafe { LocalFree(self.descriptor) };
    }
}

pub fn create_private(path: &Path, new: bool) -> io::Result<File> {
    if !new {
        match open(path, TRUNCATE_EXISTING, None) {
            Err(error) if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) => {}
            opened => return opened,
        }
    }
    open(path, CREATE_NEW, Some(&Access::file()?))
}

pub fn create_private_directory(path: &Path) -> io::Result<()> {
    let access = Access::directory()?;
    succeeded(unsafe { CreateDirectoryW(wide(path).as_ptr(), &access.attributes()) })
}

#[cfg(test)]
pub fn allowed(path: &Path) -> io::Result<Vec<String>> {
    use windows_sys::Win32::Security::Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT};
    use windows_sys::Win32::Security::{ACCESS_ALLOWED_ACE, DACL_SECURITY_INFORMATION, GetAce};
    let (mut list, mut descriptor) = (ptr::null_mut(), ptr::null_mut());
    let status = unsafe {
        GetNamedSecurityInfoW(wide(path).as_ptr(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, ptr::null_mut(), ptr::null_mut(), &mut list, ptr::null_mut(), &mut descriptor)
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let entries = (0..u32::from(unsafe { (*list).AceCount }))
        .map(|index| {
            let mut entry = ptr::null_mut();
            succeeded(unsafe { GetAce(list, index, &mut entry) })?;
            unsafe { sid_text(ptr::from_mut(&mut (*entry.cast::<ACCESS_ALLOWED_ACE>()).SidStart).cast()) }
        })
        .collect();
    unsafe { LocalFree(descriptor) };
    entries
}

fn open(path: &Path, disposition: FILE_CREATION_DISPOSITION, access: Option<&Access>) -> io::Result<File> {
    let attributes = access.map(Access::attributes);
    let handle = unsafe {
        CreateFileW(
            wide(path).as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            attributes.as_ref().map_or(ptr::null(), ptr::from_ref),
            disposition,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_handle(handle) })
}
