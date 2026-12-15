//! How much of a file is its own on APFS.
//!
//! A copy made with Finder's Duplicate, `cp -c` or an app that clones files shares its blocks
//! with the original until one of them changes. Both report their full size, but removing one
//! frees nothing. `getattrlist` with `ATTR_CMNEXT_PRIVATESIZE` says how many bytes only this
//! file holds, which is exactly what removing it gives back. Read-only, no rights needed.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// `struct attrlist` from `<sys/attr.h>`.
#[repr(C)]
struct AttrList {
    bitmap_count: u16,
    reserved: u16,
    common: u32,
    volume: u32,
    directory: u32,
    file: u32,
    fork: u32,
}

extern "C" {
    fn getattrlist(
        path: *const std::os::raw::c_char,
        list: *mut AttrList,
        buffer: *mut std::ffi::c_void,
        size: usize,
        options: u32,
    ) -> i32;
}

const ATTR_BIT_MAP_COUNT: u16 = 5;
const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
const ATTR_CMNEXT_PRIVATESIZE: u32 = 0x0000_0008;
const FSOPT_NOFOLLOW: u32 = 0x0000_0001;
const FSOPT_ATTR_CMN_EXTENDED: u32 = 0x0000_0020;

/// Bytes only this file holds, or `None` when the volume does not say (not APFS, or an error).
pub fn private_bytes(path: &Path) -> Option<u64> {
    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut list = AttrList {
        bitmap_count: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        common: ATTR_CMN_RETURNED_ATTRS,
        volume: 0,
        directory: 0,
        file: 0,
        fork: ATTR_CMNEXT_PRIVATESIZE,
    };
    // u32 length, attribute_set_t (five u32), then the requested u64.
    let mut buffer = [0u8; 4 + 20 + 8];
    // SAFETY: a NUL-terminated path, a correctly laid out attrlist and a buffer whose size is
    // passed alongside it; the kernel writes at most that many bytes.
    let status = unsafe {
        getattrlist(
            c_path.as_ptr(),
            &mut list,
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            FSOPT_NOFOLLOW | FSOPT_ATTR_CMN_EXTENDED,
        )
    };
    if status != 0 {
        return None;
    }
    parse(&buffer)
}

/// Reads the reply, trusting the value only when the volume says it returned it.
fn parse(buffer: &[u8]) -> Option<u64> {
    let length = u32::from_ne_bytes(buffer.get(0..4)?.try_into().ok()?) as usize;
    let returned_fork = u32::from_ne_bytes(buffer.get(20..24)?.try_into().ok()?);
    if length < 32 || returned_fork & ATTR_CMNEXT_PRIVATESIZE == 0 {
        return None;
    }
    Some(u64::from_ne_bytes(buffer.get(24..32)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_holds_nothing_of_its_own_and_a_copy_holds_everything() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original");
        std::fs::write(&original, vec![7u8; 1 << 20]).unwrap();
        let copy = dir.path().join("copy");
        std::fs::copy(&original, &copy).unwrap();
        let clone = dir.path().join("clone");
        let cloned = std::process::Command::new("/bin/cp")
            .args(["-c"])
            .arg(&original)
            .arg(&clone)
            .status()
            .is_ok_and(|s| s.success());

        // Temporary folders on a non-APFS volume say nothing, which must read as "unknown".
        let Some(own) = private_bytes(&original) else {
            return;
        };
        // `std::fs::copy` clones on APFS too, so only a byte-for-byte rewrite is a true copy.
        let written = dir.path().join("written");
        std::fs::write(&written, std::fs::read(&original).unwrap()).unwrap();
        assert!(private_bytes(&written).unwrap() >= 1 << 20);
        if cloned {
            assert_eq!(private_bytes(&clone), Some(0));
        }
        assert!(own <= 1 << 21);
    }

    #[test]
    fn a_reply_without_the_value_is_unknown() {
        let mut buffer = [0u8; 32];
        buffer[0..4].copy_from_slice(&32u32.to_ne_bytes());
        assert_eq!(parse(&buffer), None);
        buffer[20..24].copy_from_slice(&ATTR_CMNEXT_PRIVATESIZE.to_ne_bytes());
        buffer[24..32].copy_from_slice(&4096u64.to_ne_bytes());
        assert_eq!(parse(&buffer), Some(4096));
        assert_eq!(parse(&buffer[..8]), None);
    }

    #[test]
    fn a_missing_file_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(private_bytes(&dir.path().join("never-created")), None);
    }
}
