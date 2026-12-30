#![allow(unsafe_code)]

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
}

type DigestFn = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    *const c_void,
    usize,
    *mut u8,
    *mut usize,
) -> c_int;

struct Library(std::ptr::NonNull<c_void>);

impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.0.as_ptr());
        }
    }
}

pub fn sha256(bytes: &[u8]) -> Option<[u8; 32]> {
    digest(bytes, c"libcrypto.so.3", c"SHA256")
}

fn input_length(length: usize) -> Option<usize> {
    u32::try_from(length).ok().map(|n| n as usize)
}

fn digest(bytes: &[u8], library: &CStr, algorithm: &CStr) -> Option<[u8; 32]> {
    let input_length = input_length(bytes.len())?;
    const RTLD_NOW: c_int = 2;
    let handle = Library(std::ptr::NonNull::new(unsafe {
        dlopen(library.as_ptr(), RTLD_NOW)
    })?);
    let symbol =
        std::ptr::NonNull::new(unsafe { dlsym(handle.0.as_ptr(), c"EVP_Q_digest".as_ptr()) })?;
    let run = unsafe { std::mem::transmute::<*mut c_void, DigestFn>(symbol.as_ptr()) };
    let mut md = [0u8; 64];
    let mut len = 0;
    let status = unsafe {
        run(
            ptr::null_mut(),
            algorithm.as_ptr(),
            ptr::null(),
            bytes.as_ptr().cast(),
            input_length,
            md.as_mut_ptr(),
            &mut len,
        )
    };
    if status == 1 && len == 32 {
        md[..32].try_into().ok()
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_length_enforces_the_existing_provider_limit_without_allocation() {
        assert_eq!(input_length(u32::MAX as usize), Some(u32::MAX as usize));
        if let Some(over) = (u32::MAX as usize).checked_add(1) {
            assert_eq!(input_length(over), None);
        }
    }

    #[test]
    fn unavailable_library_returns_no_fingerprint() {
        assert_eq!(digest(b"abc", c"/dev/null", c"SHA256"), None);
        assert_eq!(digest(b"abc", c"libc.so.6", c"SHA256"), None);
    }

    #[test]
    fn provider_failure_or_wrong_output_size_returns_no_fingerprint() {
        assert_eq!(digest(b"abc", c"libcrypto.so.3", c"NCK-NOT-A-DIGEST"), None);
        assert_eq!(digest(b"abc", c"libcrypto.so.3", c"SHA512"), None);
    }
}
