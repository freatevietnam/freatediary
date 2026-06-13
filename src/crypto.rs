use crate::errors::{AppError, AppResult};
use aes_gcm::{Aes256Gcm, Key, Nonce};
use aes_gcm::aead::{Aead, KeyInit};
use age::secrecy::SecretString;
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use base64::Engine;
use base64::engine::general_purpose;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::io::Read;
use zeroize::Zeroize;

const KEY_LENGTH: usize = 32;
const NONCE_SIZE: usize = 12;

pub struct MasterKey {
    key: Vec<u8>,
}

impl MasterKey {
    #[allow(dead_code)]
    pub fn new(key: Vec<u8>) -> Self {
        MasterKey { key }
    }

    pub fn derive(encryption_key: &[u8], context: &[u8]) -> Vec<u8> {
        let mut hasher = Sha256::new();
        hasher.update(encryption_key);
        hasher.update(context);
        let result = hasher.finalize();
        result.to_vec()
    }

    #[allow(dead_code)]
    pub fn as_bytes(&self) -> &[u8] {
        &self.key
    }
}

impl Drop for MasterKey {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

pub fn derive_key_from_password(password: &str, salt: &[u8]) -> AppResult<Vec<u8>> {
    let argon2 = Argon2::default();
    let mut output_key = vec![0u8; KEY_LENGTH];
    argon2
        .hash_password_into(password.as_bytes(), salt, &mut output_key)
        .map_err(|e| AppError::CryptoError(format!("Key derivation failed: {}", e)))?;
    Ok(output_key)
}

pub fn hash_password(password: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AppError::CryptoError(format!("Password hashing failed: {}", e)))?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> AppResult<bool> {
    let parsed_hash = PasswordHash::new(hash)
        .map_err(|e| AppError::CryptoError(format!("Invalid password hash: {}", e)))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok())
}

fn passphrase_from_key(key: &[u8]) -> String {
    general_purpose::STANDARD.encode(key)
}

fn is_legacy_age_format(data: &[u8]) -> bool {
    data.len() > 3 && data[0] == 0x2D && data[1] == 0x3E && data[2] == 0x20
}

pub fn encrypt_file(data: &[u8], key: &[u8]) -> AppResult<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let mut nonce_bytes = [0u8; NONCE_SIZE];
    rand::rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);
    let ciphertext = cipher
        .encrypt(nonce, data)
        .map_err(|e| AppError::CryptoError(format!("Encryption failed: {}", e)))?;
    let mut result = Vec::with_capacity(NONCE_SIZE + ciphertext.len());
    result.extend_from_slice(&nonce_bytes);
    result.extend_from_slice(&ciphertext);
    Ok(result)
}

pub fn decrypt_file(encrypted: &[u8], key: &[u8]) -> AppResult<Vec<u8>> {
    if is_legacy_age_format(encrypted) {
        return decrypt_data_with_key(encrypted, key);
    }
    if encrypted.len() < NONCE_SIZE {
        return Err(AppError::CryptoError("Invalid encrypted data".to_string()));
    }
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let (nonce_bytes, ciphertext) = encrypted.split_at(NONCE_SIZE);
    let nonce = Nonce::from_slice(nonce_bytes);
    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| AppError::CryptoError(format!("Decryption failed: {}", e)))
}

pub fn decrypt_data(encrypted: &[u8], passphrase: &str) -> AppResult<Vec<u8>> {
    let decryptor = age::Decryptor::new(encrypted)
        .map_err(|e| AppError::CryptoError(format!("Failed to create decryptor: {}", e)))?;

    let scrypt_id = age::scrypt::Identity::new(
        SecretString::new(passphrase.to_string().into()),
    );

    let mut decrypted = Vec::new();
    let identities = vec![&scrypt_id as &dyn age::Identity];
    let mut reader = decryptor
        .decrypt(identities.into_iter())
        .map_err(|e| AppError::CryptoError(format!("Failed to start decryption: {}", e)))?;
    reader
        .read_to_end(&mut decrypted)
        .map_err(|e| AppError::CryptoError(format!("Failed to read decrypted data: {}", e)))?;
    Ok(decrypted)
}

fn decrypt_data_with_key(encrypted: &[u8], key: &[u8]) -> AppResult<Vec<u8>> {
    decrypt_data(encrypted, &passphrase_from_key(key))
}

pub fn encrypt_string(data: &str, key: &[u8]) -> AppResult<String> {
    let encrypted = encrypt_file(data.as_bytes(), key)?;
    Ok(general_purpose::STANDARD.encode(&encrypted))
}

pub fn generate_session_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(&bytes)
}

mod hex {
    const HEX_CHARS: &[u8] = b"0123456789abcdef";

    pub fn encode(bytes: &[u8]) -> String {
        let mut result = String::with_capacity(bytes.len() * 2);
        for &byte in bytes {
            result.push(HEX_CHARS[(byte >> 4) as usize] as char);
            result.push(HEX_CHARS[(byte & 0x0f) as usize] as char);
        }
        result
    }
}
