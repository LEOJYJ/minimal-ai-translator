//! Windows DPAPI (current-user scope) protection for the API key.

/// Encrypt `plain` with `CryptProtectData` for the current user.
#[cfg(windows)]
pub fn protect(plain: &[u8]) -> std::io::Result<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        CryptProtectData(
            &input,
            PCWSTR::null(),
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    result.map_err(std::io::Error::other)?;
    let protected = blob_to_vec(&output);
    unsafe {
        LocalFree(Some(HLOCAL(output.pbData.cast())));
    }
    Ok(protected)
}

/// Decrypt `protected` with `CryptUnprotectData` for the current user.
#[cfg(windows)]
pub fn unprotect(protected: &[u8]) -> Option<Vec<u8>> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let input = CRYPT_INTEGER_BLOB {
        cbData: protected.len() as u32,
        pbData: protected.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let result = unsafe {
        CryptUnprotectData(
            &input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if result.is_err() {
        return None;
    }
    let plain = blob_to_vec(&output);
    unsafe {
        LocalFree(Some(HLOCAL(output.pbData.cast())));
    }
    Some(plain)
}

/// Copy the bytes referenced by a DPAPI output blob.
#[cfg(windows)]
fn blob_to_vec(blob: &windows::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB) -> Vec<u8> {
    if blob.pbData.is_null() || blob.cbData == 0 {
        return Vec::new();
    }
    unsafe { std::slice::from_raw_parts(blob.pbData, blob.cbData as usize).to_vec() }
}

/// Encryption is unavailable on non-Windows targets.
#[cfg(not(windows))]
pub fn protect(_plain: &[u8]) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "DPAPI requires Windows",
    ))
}

/// Decryption is unavailable on non-Windows targets.
#[cfg(not(windows))]
pub fn unprotect(_protected: &[u8]) -> Option<Vec<u8>> {
    None
}
