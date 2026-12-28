//! Chunked AES-256-GCM stream format.
//!
//! Layout: MAGIC (5) | nonce prefix (8), then per chunk: last flag (1) | u32 BE
//! plaintext length | ciphertext + tag. Nonce = prefix || u32 BE chunk counter, so
//! every chunk gets a unique nonce. The last flag is bound as AAD, which makes a
//! truncated stream fail to decrypt.
use std::io::{Read, Write};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use rand::RngCore;

pub const MAGIC: &[u8; 5] = b"FWBK1";
pub const CHUNK_SIZE: usize = 1024 * 1024;
const TAG_LEN: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("backup key must be 32 bytes as 64 hex chars or base64")]
    BadKey,
    #[error("not a fw-backup file")]
    BadMagic,
    #[error("authentication failed (wrong key or corrupted data)")]
    Auth,
    #[error("backup is truncated")]
    Truncated,
}

/// Accepts a 64-char hex key or a base64 key that decodes to 32 bytes.
pub fn parse_key(raw: &str) -> Result<[u8; 32], CryptoError> {
    let raw = raw.trim();
    let bytes = if raw.len() == 64 && raw.bytes().all(|b| b.is_ascii_hexdigit()) {
        hex::decode(raw).map_err(|_| CryptoError::BadKey)?
    } else {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(raw)
            .map_err(|_| CryptoError::BadKey)?
    };
    bytes.try_into().map_err(|_| CryptoError::BadKey)
}

fn nonce(prefix: &[u8; 8], counter: u32) -> Nonce<aes_gcm::aead::consts::U12> {
    let mut n = [0u8; 12];
    n[..8].copy_from_slice(prefix);
    n[8..].copy_from_slice(&counter.to_be_bytes());
    *Nonce::from_slice(&n)
}

pub fn encrypt<R: Read, W: Write>(key: &[u8; 32], input: &mut R, output: &mut W) -> Result<u64, CryptoError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut prefix = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut prefix);
    output.write_all(MAGIC)?;
    output.write_all(&prefix)?;
    let mut total = (MAGIC.len() + prefix.len()) as u64;
    let mut counter: u32 = 0;
    let mut buf = vec![0u8; CHUNK_SIZE];
    loop {
        let filled = read_full(input, &mut buf)?;
        let last = filled < CHUNK_SIZE;
        let aad = [u8::from(last)];
        let ct = cipher
            .encrypt(
                &nonce(&prefix, counter),
                Payload {
                    msg: &buf[..filled],
                    aad: &aad,
                },
            )
            .map_err(|_| CryptoError::Auth)?;
        output.write_all(&[u8::from(last)])?;
        output.write_all(&(filled as u32).to_be_bytes())?;
        output.write_all(&ct)?;
        total += (1 + 4 + ct.len()) as u64;
        counter = counter.checked_add(1).ok_or(CryptoError::Truncated)?;
        if last {
            return Ok(total);
        }
    }
}

pub fn decrypt<R: Read, W: Write>(key: &[u8; 32], input: &mut R, output: &mut W) -> Result<(), CryptoError> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut magic = [0u8; 5];
    input.read_exact(&mut magic).map_err(|_| CryptoError::BadMagic)?;
    if &magic != MAGIC {
        return Err(CryptoError::BadMagic);
    }
    let mut prefix = [0u8; 8];
    input.read_exact(&mut prefix)?;
    let mut counter: u32 = 0;
    loop {
        let mut head = [0u8; 5];
        input.read_exact(&mut head).map_err(|_| CryptoError::Truncated)?;
        let last = head[0] == 1;
        let len = u32::from_be_bytes([head[1], head[2], head[3], head[4]]) as usize;
        if len > CHUNK_SIZE {
            return Err(CryptoError::Auth);
        }
        let mut ct = vec![0u8; len + TAG_LEN];
        input.read_exact(&mut ct).map_err(|_| CryptoError::Truncated)?;
        let aad = [u8::from(last)];
        let pt = cipher
            .decrypt(&nonce(&prefix, counter), Payload { msg: &ct, aad: &aad })
            .map_err(|_| CryptoError::Auth)?;
        output.write_all(&pt)?;
        counter = counter.checked_add(1).ok_or(CryptoError::Truncated)?;
        if last {
            return Ok(());
        }
    }
}

fn read_full<R: Read>(input: &mut R, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        match input.read(&mut buf[filled..])? {
            0 => break,
            n => filled += n,
        }
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_truncation() {
        let key = [7u8; 32];
        let data = vec![42u8; CHUNK_SIZE + 10];
        let mut enc = Vec::new();
        encrypt(&key, &mut data.as_slice(), &mut enc).unwrap();
        let mut dec = Vec::new();
        decrypt(&key, &mut enc.as_slice(), &mut dec).unwrap();
        assert_eq!(dec, data);
        let cut = &enc[..enc.len() - 1];
        assert!(decrypt(&key, &mut &cut[..], &mut Vec::new()).is_err());
    }
}
