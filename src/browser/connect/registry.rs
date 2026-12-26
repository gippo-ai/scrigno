//! The registry value, of the current user alone, that tells a browser which file names its local program.
#![allow(unsafe_code, reason = "calls the Windows registry API")]

use super::HOST;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyW, RegGetValueW, RegSetKeyValueW,
};

/// Longer than any path a browser accepts here.
const MAX_CHARS: usize = 4096;

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn name(browser: &str) -> Vec<u16> {
    wide(format!(r"{browser}\NativeMessagingHosts\{HOST}").as_ref())
}

fn result(code: u32) -> io::Result<()> {
    match code {
        ERROR_SUCCESS => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

pub(super) fn read(browser: &str) -> Option<PathBuf> {
    let key = name(browser);
    let mut text = vec![0u16; MAX_CHARS];
    let mut bytes = (text.len() * 2) as u32;
    // SAFETY: the key is NUL-terminated, a null value name means the default value, and `bytes` is the size in bytes of
    // the buffer, which the call does not write past.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            null_mut(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    result(code).ok()?;
    let end = text.iter().position(|c| *c == 0)?;
    String::from_utf16(&text[..end]).ok().map(PathBuf::from)
}

pub(super) fn write(browser: &str, file: &Path) -> io::Result<()> {
    let (key, value) = (name(browser), wide(file.as_os_str()));
    // SAFETY: both strings are NUL-terminated and the size is that of `value` in bytes, its terminator included.
    result(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            null_mut(),
            REG_SZ,
            value.as_ptr().cast(),
            (value.len() * 2) as u32,
        )
    })
}

pub(super) fn remove(browser: &str) -> io::Result<()> {
    let key = name(browser);
    // SAFETY: the key is NUL-terminated. It holds one value and no keys, and the call refuses one that does.
    match unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        code => result(code),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_written_read_and_removed() {
        let browser = format!(r"Software\Scrigno test {}", std::process::id());
        assert_eq!(read(&browser), None);
        let file = Path::new(r"C:\Users\Anna Però\AppData\browser-host.json");
        write(&browser, file).unwrap();
        assert_eq!(read(&browser).as_deref(), Some(file));
        remove(&browser).unwrap();
        remove(&browser).unwrap();
        assert_eq!(read(&browser), None);
        // the two keys above it, which are empty now
        for key in [format!(r"{browser}\NativeMessagingHosts"), browser] {
            // SAFETY: the key is NUL-terminated.
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(key.as_ref()).as_ptr()) };
        }
    }
}
