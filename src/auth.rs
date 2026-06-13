use crate::crypto;
use crate::errors::{AppError, AppResult};
use chrono::Utc;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Clone)]
pub struct Session {
    #[allow(dead_code)]
    pub token: String,
    #[allow(dead_code)]
    pub created_at: i64,
    pub last_activity: i64,
}

pub struct AuthManager {
    password_hash: Mutex<Option<String>>,
    master_key: Mutex<Option<Vec<u8>>>,
    sessions: Mutex<HashMap<String, Session>>,
    session_timeout_minutes: i64,
    encryption_key: Mutex<Option<Vec<u8>>>,
    login_attempts: Mutex<HashMap<String, (i32, i64)>>,
    max_login_attempts: i32,
    rate_limit_window: i64,
    file_token: Mutex<Option<String>>,
}

impl AuthManager {
    pub fn new(
        session_timeout_minutes: i64,
        max_login_attempts: i32,
        rate_limit_window_seconds: i64,
    ) -> Self {
        AuthManager {
            password_hash: Mutex::new(None),
            master_key: Mutex::new(None),
            sessions: Mutex::new(HashMap::new()),
            session_timeout_minutes,
            encryption_key: Mutex::new(None),
            login_attempts: Mutex::new(HashMap::new()),
            max_login_attempts,
            rate_limit_window: rate_limit_window_seconds,
            file_token: Mutex::new(None),
        }
    }

    pub fn is_initialized(&self) -> bool {
        self.password_hash.lock().unwrap().is_some()
    }

    pub fn set_password_hash(&self, hash: String) {
        let mut ph = self.password_hash.lock().unwrap();
        *ph = Some(hash);
    }

    pub fn get_password_hash(&self) -> Option<String> {
        self.password_hash.lock().unwrap().clone()
    }

    pub fn set_master_key(&self, key: Vec<u8>) {
        let mut mk = self.master_key.lock().unwrap();
        *mk = Some(key);
    }

    #[allow(dead_code)]
    pub fn get_master_key(&self) -> Option<Vec<u8>> {
        self.master_key.lock().unwrap().clone()
    }

    pub fn set_encryption_key(&self, key: Vec<u8>) {
        let mut ek = self.encryption_key.lock().unwrap();
        *ek = Some(key);
    }

    pub fn get_encryption_key(&self) -> Option<Vec<u8>> {
        self.encryption_key.lock().unwrap().clone()
    }

    pub fn set_file_token(&self, token: String) {
        *self.file_token.lock().unwrap() = Some(token);
    }

    pub fn get_file_token(&self) -> Option<String> {
        self.file_token.lock().unwrap().clone()
    }

    pub fn clear_file_token(&self) {
        self.file_token.lock().unwrap().take();
    }

    pub fn derive_encryption_key(password: &str, stored_key: &[u8]) -> Vec<u8> {
        let mut hasher = Sha256::new();
        hasher.update(password.as_bytes());
        hasher.update(stored_key);
        hasher.update(b"freate-diary-encryption-key");
        hasher.finalize().to_vec()
    }

    pub fn setup(&self, password: &str) -> AppResult<(String, Vec<u8>)> {
        let hash = crypto::hash_password(password)?;

        let mut salt = vec![0u8; 16];
        rand::rng().fill_bytes(&mut salt);
        let master_key = crypto::derive_key_from_password(password, &salt)?;

        let encryption_key = crypto::MasterKey::derive(&master_key, b"encryption");

        self.set_password_hash(hash);
        self.set_master_key(master_key.clone());
        self.set_encryption_key(encryption_key.clone());

        let token = crypto::generate_session_token();
        self.create_session(token.clone());

        Ok((token, master_key))
    }

    pub fn login(&self, password: &str) -> AppResult<String> {
        let ip = "127.0.0.1";

        {
            let mut attempts = self.login_attempts.lock().unwrap();
            let now = Utc::now().timestamp();
            let entry = attempts.get(ip).copied();
            if let Some((count, window_start)) = entry {
                if count >= self.max_login_attempts
                    && (now - window_start) < self.rate_limit_window
                {
                    return Err(AppError::RateLimited);
                }
                if (now - window_start) >= self.rate_limit_window {
                    attempts.insert(ip.to_string(), (1, now));
                } else {
                    attempts.insert(ip.to_string(), (count + 1, window_start));
                }
            } else {
                attempts.insert(ip.to_string(), (1, now));
            }
        }

        let hash = self.get_password_hash().ok_or_else(|| {
            AppError::AuthError("Application not initialized".to_string())
        })?;

        if !crypto::verify_password(password, &hash)? {
            return Err(AppError::AuthError("Invalid master password".to_string()));
        }

        {
            let mut attempts = self.login_attempts.lock().unwrap();
            attempts.remove(ip);
        }

        let encryption_key =
            AuthManager::derive_encryption_key(password, hash.as_bytes());
        self.set_encryption_key(encryption_key);

        let token = crypto::generate_session_token();
        self.create_session(token.clone());

        Ok(token)
    }

    fn create_session(&self, token: String) {
        let now = Utc::now().timestamp();
        let session = Session {
            token: token.clone(),
            created_at: now,
            last_activity: now,
        };
        let mut sessions = self.sessions.lock().unwrap();
        sessions.insert(token, session);
    }

    pub fn validate_session(&self, token: &str) -> bool {
        let mut sessions = self.sessions.lock().unwrap();
        if let Some(session) = sessions.get(token) {
            let now = Utc::now().timestamp();
            let timeout_seconds = self.session_timeout_minutes * 60;
            if (now - session.last_activity) > timeout_seconds {
                sessions.remove(token);
                return false;
            }
            let mut session = session.clone();
            session.last_activity = now;
            sessions.insert(token.to_string(), session);
            true
        } else {
            false
        }
    }

    pub fn invalidate_session(&self, token: &str) {
        let mut sessions = self.sessions.lock().unwrap();
        sessions.remove(token);
    }

    pub fn invalidate_all_sessions(&self) {
        let mut sessions = self.sessions.lock().unwrap();
        sessions.clear();
    }

    #[allow(dead_code)]
    pub fn cleanup_expired_sessions(&self) {
        let mut sessions = self.sessions.lock().unwrap();
        let now = Utc::now().timestamp();
        let timeout_seconds = self.session_timeout_minutes * 60;
        sessions.retain(|_, session| (now - session.last_activity) <= timeout_seconds);
    }
}
