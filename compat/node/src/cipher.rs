//! Node's AES-256-ECB scheme, kept only so the existing Flutter client can talk to us. Weak by design.
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyInit};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde_json::Value;

/// Cut to 32 bytes or padded with '0', exactly as the client does.
fn key(text: &str) -> [u8; 32] {
    let mut key = [b'0'; 32];
    let len = text.len().min(32);
    key[..len].copy_from_slice(&text.as_bytes()[..len]);
    key
}

pub fn seal(value: &Value, secret: &str) -> String {
    let cipher = ecb::Encryptor::<aes::Aes256>::new(&key(secret).into());
    B64.encode(cipher.encrypt_padded_vec_mut::<Pkcs7>(value.to_string().as_bytes()))
}

pub fn open(sealed: &str, secret: &str) -> Option<Value> {
    let bytes = B64.decode(sealed).ok()?;
    let cipher = ecb::Decryptor::<aes::Aes256>::new(&key(secret).into());
    serde_json::from_slice(&cipher.decrypt_padded_vec_mut::<Pkcs7>(&bytes).ok()?).ok()
}
