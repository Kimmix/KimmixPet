//! "Start with Windows". The registry is the only record of the choice.
use super::*;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::{Foundation::*, System::Registry::*};
use windows_sys::w;

pub const NAME: &str = "Kimmix Desktop Pet";
const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Task Manager records here which startup entries the user turned off.
const APPROVED: *const u16 =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");

/// The quoted path of this program, as stored in the Run value.
fn command() -> Option<Vec<u16>> {
    let exe = std::env::current_exe().ok()?;
    let quote = u16::from(b'"');
    Some(
        [quote]
            .into_iter()
            .chain(exe.as_os_str().encode_wide())
            .chain([quote, 0])
            .collect(),
    )
}

fn read(key: *const u16, name: &str, kind: u32) -> Option<Vec<u8>> {
    let name = native::wide(name);
    // Room for the longest path Windows accepts.
    let mut data = vec![0u8; 0x1_0010];
    let mut size = data.len() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name.as_ptr(),
            kind,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then(|| {
        data.truncate(size as usize);
        data
    })
}

fn write(key: *const u16, name: &str, kind: u32, data: &[u8]) -> bool {
    let name = native::wide(name);
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            name.as_ptr(),
            kind,
            data.as_ptr().cast(),
            data.len() as u32,
        ) == ERROR_SUCCESS
    }
}

fn delete(key: *const u16, name: &str) -> bool {
    let name = native::wide(name);
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name.as_ptr()) };
    let removed = matches!(status, ERROR_SUCCESS | ERROR_FILE_NOT_FOUND);
    #[cfg(test)]
    if !removed {
        eprintln!(
            "Startup registry delete failed: {}",
            std::io::Error::from_raw_os_error(status as i32)
        );
    }
    removed
}

fn bytes(text: &[u16]) -> Vec<u8> {
    text.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

pub fn enabled(name: &str) -> bool {
    let (Some(command), Some(saved)) = (command(), read(RUN, name, RRF_RT_REG_SZ)) else {
        return false;
    };
    // An odd first byte means Task Manager has disabled the entry.
    saved.eq_ignore_ascii_case(&bytes(&command))
        && read(APPROVED, name, RRF_RT_REG_BINARY)
            .is_none_or(|state| state.first().is_none_or(|first| first & 1 == 0))
}

/// Returns false if Windows refused the change.
pub fn set(name: &str, on: bool) -> bool {
    if on {
        command().is_some_and(|command| write(RUN, name, REG_SZ, &bytes(&command)))
            && delete(APPROVED, name)
    } else {
        delete(RUN, name) & delete(APPROVED, name)
    }
}

#[test]
fn round_trip() {
    struct Entry(String);
    impl Drop for Entry {
        fn drop(&mut self) {
            set(&self.0, false);
        }
    }
    let entry = Entry(format!("Kimmix startup test {}", std::process::id()));
    let name = entry.0.as_str();
    assert!(!enabled(name));
    assert!(set(name, false), "missing values are not an error");
    assert!(set(name, true) && enabled(name));
    for (first, expected) in [(3, false), (2, true), (1, false)] {
        assert!(write(APPROVED, name, REG_BINARY, &[first, 0, 0, 0]));
        assert_eq!(enabled(name), expected);
    }
    assert!(set(name, true) && enabled(name));
    assert!(read(APPROVED, name, RRF_RT_REG_BINARY).is_none());
    let other = bytes(&native::wide("\"C:\\elsewhere.exe\""));
    assert!(write(RUN, name, REG_SZ, &other) && !enabled(name));
    assert!(write(APPROVED, name, REG_BINARY, &[3]));
    assert!(set(name, false) && !enabled(name));
    assert!(read(RUN, name, RRF_RT_REG_SZ).is_none());
    assert!(read(APPROVED, name, RRF_RT_REG_BINARY).is_none());
}
