use actix_web::{HttpResponse, ResponseError};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ErrorResponse {
    pub error: String,
}

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("Authentication failed: {0}")]
    AuthError(String),

    #[error("Encryption error: {0}")]
    CryptoError(String),

    #[error("Database error: {0}")]
    DatabaseError(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("File error: {0}")]
    FileError(String),

    #[error("Internal error: {0}")]
    InternalError(String),

    #[error("Rate limited. Try again later")]
    RateLimited,
}

impl ResponseError for AppError {
    fn error_response(&self) -> HttpResponse {
        let status = self.status_code();
        HttpResponse::build(status).json(ErrorResponse {
            error: self.to_string(),
        })
    }

    fn status_code(&self) -> actix_web::http::StatusCode {
        match self {
            AppError::AuthError(_) => actix_web::http::StatusCode::UNAUTHORIZED,
            AppError::CryptoError(_) => actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            AppError::DatabaseError(_) => actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            AppError::NotFound(_) => actix_web::http::StatusCode::NOT_FOUND,
            AppError::FileError(_) => actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            AppError::InternalError(_) => actix_web::http::StatusCode::INTERNAL_SERVER_ERROR,
            AppError::RateLimited => actix_web::http::StatusCode::TOO_MANY_REQUESTS,
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        AppError::DatabaseError(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::InternalError(e.to_string())
    }
}

impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        AppError::FileError(e.to_string())
    }
}

impl From<age::DecryptError> for AppError {
    fn from(e: age::DecryptError) -> Self {
        AppError::CryptoError(e.to_string())
    }
}

impl From<age::EncryptError> for AppError {
    fn from(e: age::EncryptError) -> Self {
        AppError::CryptoError(e.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
