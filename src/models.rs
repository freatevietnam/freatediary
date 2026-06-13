use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DiaryEntry {
    pub id: String,
    pub title: String,
    pub content: String,
    pub mood_level: Option<i32>,
    pub is_milestone: bool,
    pub milestone_label: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateEntryRequest {
    pub title: String,
    pub content: String,
    pub mood_level: Option<i32>,
    pub is_milestone: Option<bool>,
    pub milestone_label: Option<String>,
    pub date: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateEntryRequest {
    pub title: Option<String>,
    pub content: Option<String>,
    pub mood_level: Option<i32>,
    pub is_milestone: Option<bool>,
    pub milestone_label: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct DailyMood {
    pub id: String,
    pub date: String,
    pub mood_level: i32,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct SetMoodRequest {
    pub date: String,
    pub mood_level: i32,
    pub note: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub date: String,
    pub mood_level: Option<i32>,
    pub reminder_enabled: bool,
    pub reminder_date: Option<String>,
    pub recurrence: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateMilestoneRequest {
    pub title: String,
    pub date: String,
    pub mood_level: Option<i32>,
    pub reminder_enabled: Option<bool>,
    pub reminder_date: Option<String>,
    pub recurrence: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FileMetadata {
    pub id: String,
    pub filename: String,
    pub original_name: String,
    pub mime_type: String,
    pub size: i64,
    pub entry_id: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub password: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SetupRequest {
    pub password: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct AuthResponse {
    pub token: String,
    pub initialized: bool,
    pub file_token: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatusResponse {
    pub initialized: bool,
    pub authenticated: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PaginatedResponse<T> {
    pub items: Vec<T>,
    pub total: i64,
    pub page: i64,
    pub page_size: i64,
}

#[derive(Debug, Deserialize)]
pub struct PaginationParams {
    pub page: Option<i64>,
    pub page_size: Option<i64>,
    pub search: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct MoodStats {
    pub average_mood: f64,
    pub mood_distribution: Vec<MoodCount>,
    pub streak: i64,
    pub current_mood: Option<i32>,
}

#[derive(Debug, Serialize)]
pub struct MoodCount {
    pub level: i32,
    pub label: String,
    pub count: i64,
}

#[derive(Debug, Serialize)]
pub struct ExportData {
    pub entries: Vec<DiaryEntry>,
    pub moods: Vec<DailyMood>,
    pub milestones: Vec<Milestone>,
}

impl DiaryEntry {
    pub fn new(title: String, content: String, mood_level: Option<i32>, is_milestone: bool, milestone_label: Option<String>, _date: Option<String>) -> Self {
        let now = Utc::now().format("%Y-%m-%dT%H:%M:%S%.fZ").to_string();
        let id = Uuid::new_v4().to_string();
        DiaryEntry {
            id,
            title,
            content,
            mood_level,
            is_milestone,
            milestone_label,
            created_at: now.clone(),
            updated_at: now,
        }
    }
}

impl Milestone {
    pub fn new(title: String, date: String, mood_level: Option<i32>, reminder_enabled: bool, reminder_date: Option<String>, recurrence: Option<String>) -> Self {
        let now = Utc::now().format("%Y-%m-%dT%H:%M:%S%.fZ").to_string();
        let id = Uuid::new_v4().to_string();
        Milestone {
            id,
            title,
            date,
            mood_level,
            reminder_enabled,
            reminder_date,
            recurrence,
            created_at: now,
        }
    }
}
