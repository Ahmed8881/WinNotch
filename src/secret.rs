//! Keeps access keys encrypted so only this Windows user can read them.

use std::io;

use windows::Win32::{
    Foundation::{LocalFree, HLOCAL},
    Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB},
};

use crate::store;

pub fn save(file: &str, text: &str) -> io::Result<()> {
    let sealed = change(text.as_bytes(), true)?;
    store::save(file, &sealed.iter().map(|byte| format!("{byte:02x}")).collect::<String>())
}

/// `None` when there is nothing, or it was saved by someone else.
pub fn load(file: &str) -> Option<String> {
    let sealed = store::load(file);
    let bytes: Option<Vec<u8>> =
        (0..sealed.len() / 2).map(|at| u8::from_str_radix(sealed.get(at * 2..at * 2 + 2)?, 16).ok()).collect();
    let bytes = bytes.filter(|bytes| !bytes.is_empty())?;
    String::from_utf8(change(&bytes, false).ok()?).ok()
}

fn change(bytes: &[u8], seal: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if seal {
            CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        }
        let changed = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sealed_text_opens_again_and_hides_the_original() {
        let sealed = change(b"key-123", true).unwrap();
        assert!(!sealed.windows(7).any(|part| part == b"key-123"));
        assert_eq!(change(&sealed, false).unwrap(), b"key-123");
        assert!(change(b"nonsense", false).is_err());
    }
}
