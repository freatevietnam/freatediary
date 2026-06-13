use crate::auth::AuthManager;
use crate::crypto;
use crate::db::Database;
use crate::errors::{AppError, AppResult};
use crate::events::EventBus;
use crate::models::FileMetadata;
use crate::vault;
use actix_web::{web, HttpRequest, HttpResponse};
use actix_multipart::Multipart;
use futures_util::StreamExt;
use rand::Rng;
use std::path::Path;
use uuid::Uuid;

fn random_stored_name(original_name: &str) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::rng();
    let random_part: String = (0..32)
        .map(|_| {
            let idx = rng.random_range(0..CHARSET.len());
            CHARSET[idx] as char
        })
        .collect();
    let ext = Path::new(original_name)
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty());
    match ext {
        Some(e) => format!("{}.{}", random_part, e),
        None => random_part,
    }
}

pub async fn upload_file(
    _req: HttpRequest,
    db: web::Data<Database>,
    auth: web::Data<AuthManager>,
    events: web::Data<EventBus>,
    payload: Multipart,
) -> AppResult<HttpResponse> {
    std::fs::create_dir_all("raw")?;
    std::fs::create_dir_all("mnt")?;

    let encryption_key = auth.get_encryption_key().ok_or_else(|| {
        AppError::AuthError("Not authenticated".to_string())
    })?;

    let mut uploaded_files = Vec::new();
    let mut stream = payload;

    while let Some(item) = stream.next().await {
        let mut field = item.map_err(|e| AppError::FileError(e.to_string()))?;
        let content_disposition = field.content_disposition().clone();
        let original_name = content_disposition
            .as_ref()
            .and_then(|cd| cd.get_filename())
            .unwrap_or("file")
            .to_string();

        let file_id = Uuid::new_v4().to_string();
        let stored_name = random_stored_name(&original_name);
        let raw_name = format!("{}.enc", stored_name);

        let mut file_data = Vec::new();
        while let Some(chunk) = field.next().await {
            let data = chunk.map_err(|e| AppError::FileError(e.to_string()))?;
            file_data.extend_from_slice(&data);
        }

        let encrypted = crypto::encrypt_file(&file_data, &encryption_key)?;
        std::fs::write(vault::file_in_raw(&raw_name), &encrypted)?;
        std::fs::write(vault::file_in_mnt(&stored_name), &file_data)?;

        let mime_type = mime_guess::from_path(&original_name)
            .first_or_octet_stream()
            .to_string();

        let metadata = FileMetadata {
            id: file_id.clone(),
            filename: stored_name,
            original_name,
            mime_type,
            size: file_data.len() as i64,
            entry_id: None,
            created_at: chrono::Utc::now()
                .format("%Y-%m-%dT%H:%M:%S%.fZ")
                .to_string(),
        };

        db.create_file_metadata(&metadata)?;
        uploaded_files.push(metadata);
    }

    crate::events::notify(&events, "file_uploaded");
    Ok(HttpResponse::Ok().json(uploaded_files))
}

pub async fn get_file(
    req: HttpRequest,
    db: web::Data<Database>,
    auth: web::Data<AuthManager>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let file_id = path.into_inner();

    // Validate file token from query string
    let stored_token = auth.get_file_token().ok_or_else(|| {
        AppError::AuthError("No file token available".to_string())
    })?;
    let query_token = req.query_string()
        .split('&')
        .find_map(|s| s.strip_prefix("token="))
        .map(|s| s.to_string())
        .ok_or_else(|| AppError::AuthError("Missing file token".to_string()))?;
    if query_token != stored_token {
        return Err(AppError::AuthError("Invalid file token".to_string()));
    }

    let metadata = db.get_file_metadata(&file_id)?.ok_or_else(|| {
        AppError::NotFound("File not found".to_string())
    })?;

    let encryption_key = auth.get_encryption_key().ok_or_else(|| {
        AppError::AuthError("Not authenticated".to_string())
    })?;

    // Fast path: serve from mnt/
    let decrypted_path = vault::file_in_mnt(&metadata.filename);
    if decrypted_path.exists() {
        let data = std::fs::read(&decrypted_path)?;
        return Ok(HttpResponse::Ok()
            .insert_header(("Content-Type", metadata.mime_type.as_str()))
            .insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", metadata.original_name)))
            .body(data));
    }

    // Fallback: on-the-fly decryption
    let raw_name = format!("{}.enc", metadata.filename);
    let encrypted_path = vault::file_in_raw(&raw_name);
    let encrypted = std::fs::read(&encrypted_path)?;
    let decrypted = crypto::decrypt_file(&encrypted, &encryption_key)?;
    Ok(HttpResponse::Ok()
        .insert_header(("Content-Type", metadata.mime_type.as_str()))
        .insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", metadata.original_name)))
        .body(decrypted))
}

pub async fn list_files(
    db: web::Data<Database>,
) -> AppResult<HttpResponse> {
    let files = db.list_all_file_metadata()?;
    Ok(HttpResponse::Ok().json(files))
}

pub async fn get_file_metadata(
    db: web::Data<Database>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let file_id = path.into_inner();
    match db.get_file_metadata(&file_id)? {
        Some(meta) => Ok(HttpResponse::Ok().json(meta)),
        None => Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "File not found"
        }))),
    }
}

pub async fn delete_file(
    db: web::Data<Database>,
    events: web::Data<EventBus>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let file_id = path.into_inner();
    let metadata = db.get_file_metadata(&file_id)?.ok_or_else(|| {
        AppError::NotFound("File not found".to_string())
    })?;

    let raw_name = format!("{}.enc", metadata.filename);
    let raw_path = vault::file_in_raw(&raw_name);
    if raw_path.exists() {
        std::fs::remove_file(&raw_path)?;
    }
    let mnt_path = vault::file_in_mnt(&metadata.filename);
    if mnt_path.exists() {
        std::fs::remove_file(&mnt_path)?;
    }

    db.delete_file_metadata(&file_id)?;
    crate::events::notify(&events, "file_deleted");
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "deleted"})))
}
