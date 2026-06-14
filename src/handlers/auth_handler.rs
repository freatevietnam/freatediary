use crate::auth::AuthManager;
use crate::crypto;
use crate::db::Database;
use crate::errors::{AppError, AppResult};
use crate::events::{self, EventBus};
use crate::models::*;
use crate::vault;
use actix_web::{web, HttpRequest, HttpResponse};
use base64::Engine;
use base64::engine::general_purpose;

pub async fn get_status(
    req: HttpRequest,
    auth: web::Data<AuthManager>,
) -> AppResult<HttpResponse> {
    let initialized = auth.is_initialized();
    let authenticated = req
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|token| auth.validate_session(token))
        .unwrap_or(false);
    Ok(HttpResponse::Ok().json(StatusResponse {
        initialized,
        authenticated,
    }))
}

pub async fn setup(
    auth: web::Data<AuthManager>,
    db: web::Data<Database>,
    body: web::Json<SetupRequest>,
) -> AppResult<HttpResponse> {
    if auth.is_initialized() {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Application already initialized"
        })));
    }

    let password = body.password.clone();
    if password.len() < 8 {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Password must be at least 8 characters"
        })));
    }

    let (token, master_key) = auth.setup(&password)?;

    let encryption_key = auth.get_encryption_key().unwrap_or_default();
    let encrypted_master_key = crypto::encrypt_string(
        &general_purpose::STANDARD.encode(&master_key),
        &encryption_key,
    )?;

    let password_hash = auth.get_password_hash().unwrap_or_default();

    db.store_password_hash(&password_hash)?;
    db.store_master_key(&encrypted_master_key)?;

    vault::mount(&encryption_key)?;

    Ok(HttpResponse::Ok().json(AuthResponse {
        token,
        initialized: true,
    }))
}

pub async fn login(
    auth: web::Data<AuthManager>,
    db: web::Data<Database>,
    events: web::Data<EventBus>,
    body: web::Json<LoginRequest>,
) -> AppResult<HttpResponse> {
    if !auth.is_initialized() {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Application not initialized"
        })));
    }

    let token = auth.login(&body.password)?;
    events::notify(&events, "session_invalidated");

    let password_hash = db.get_password_hash()?.unwrap_or_default();

    let encryption_key =
        AuthManager::derive_encryption_key(&body.password, password_hash.as_bytes());

    auth.set_encryption_key(encryption_key.clone());

    vault::mount(&encryption_key)?;

    Ok(HttpResponse::Ok().json(AuthResponse {
        token,
        initialized: true,
    }))
}

pub async fn refresh(
    req: HttpRequest,
    auth: web::Data<AuthManager>,
    events: web::Data<EventBus>,
) -> AppResult<HttpResponse> {
    let token = req
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    let old_token = token.ok_or_else(|| AppError::AuthError("No token provided".to_string()))?;

    if !auth.validate_session(&old_token) {
        return Ok(HttpResponse::Unauthorized().json(serde_json::json!({
            "error": "Invalid session"
        })));
    }

    let new_token = crypto::generate_session_token();
    auth.create_session(new_token.clone());
    events::notify(&events, "session_invalidated");

    Ok(HttpResponse::Ok().json(AuthResponse {
        token: new_token,
        initialized: true,
    }))
}

pub async fn logout(
    req: HttpRequest,
    auth: web::Data<AuthManager>,
) -> AppResult<HttpResponse> {
    let token = req
        .headers()
        .get("Authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|s| s.to_string());

    if let Some(t) = token {
        auth.invalidate_session(&t);
    }

    if let Some(key) = auth.get_encryption_key() {
        let _ = vault::unmount(&key);
    }

    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "logged_out"})))
}

pub async fn shutdown(
    auth: web::Data<AuthManager>,
) -> AppResult<HttpResponse> {
    auth.invalidate_all_sessions();

    let enc_key = auth.get_encryption_key();
    tokio::spawn(async move {
        if let Some(key) = enc_key {
            let _ = vault::unmount(&key);
        }
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        std::process::exit(0);
    });
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "shutting_down"})))
}
