//! Windows DPAPI: encrypts data so only the current Windows user can decrypt it.

use std::ffi::c_void;

use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::core::PCWSTR;
use zeroize::Zeroizing;

use crate::Error;

const ENTROPY: &[u8] = b"wallenv.dpapi.v1";

fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 }
}

/// Copies a DPAPI output blob into owned memory and frees the original.
unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe { LocalFree(Some(HLOCAL(out.pbData as *mut c_void))) };
    bytes
}

pub fn protect(data: &[u8]) -> Result<Vec<u8>, Error> {
    let input = blob(data);
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| Error::Dpapi(e.to_string()))?;
        Ok(take(out))
    }
}

pub fn unprotect(data: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
    let input = blob(data);
    let entropy = blob(ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &input,
            None,
            Some(&entropy),
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| Error::Dpapi(e.to_string()))?;
        Ok(Zeroizing::new(take(out)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let sealed = protect(b"secret key material").unwrap();
        assert_ne!(sealed.as_slice(), b"secret key material");
        assert_eq!(unprotect(&sealed).unwrap().as_slice(), b"secret key material");
    }

    #[test]
    fn garbage_fails() {
        assert!(unprotect(b"not a dpapi blob").is_err());
    }
}
