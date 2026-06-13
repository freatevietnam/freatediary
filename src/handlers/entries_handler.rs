use crate::db::Database;
use crate::errors::AppResult;
use crate::events;
use crate::models::*;
use actix_web::{web, HttpResponse};

pub async fn create_entry(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    body: web::Json<CreateEntryRequest>,
) -> AppResult<HttpResponse> {
    let entry = DiaryEntry::new(
        body.title.clone(),
        body.content.clone(),
        body.mood_level,
        body.is_milestone.unwrap_or(false),
        body.milestone_label.clone(),
        body.date.clone(),
    );

    db.create_entry(&entry)?;
    events::notify(&events, "entry_created");

    Ok(HttpResponse::Created().json(entry))
}

pub async fn get_entry(
    db: web::Data<Database>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    match db.get_entry(&id)? {
        Some(entry) => Ok(HttpResponse::Ok().json(entry)),
        None => Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "Entry not found"
        }))),
    }
}

pub async fn update_entry(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    path: web::Path<String>,
    body: web::Json<UpdateEntryRequest>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    db.update_entry(&id, &body)?;
    events::notify(&events, "entry_updated");
    match db.get_entry(&id)? {
        Some(entry) => Ok(HttpResponse::Ok().json(entry)),
        None => Ok(HttpResponse::NotFound().json(serde_json::json!({
            "error": "Entry not found"
        }))),
    }
}

pub async fn delete_entry(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    db.delete_entry(&id)?;
    events::notify(&events, "entry_deleted");
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "deleted"})))
}

pub async fn list_entries(
    db: web::Data<Database>,
    query: web::Query<PaginationParams>,
) -> AppResult<HttpResponse> {
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20);
    let search = query.search.as_deref();

    let result = db.list_entries(page, page_size, search)?;
    Ok(HttpResponse::Ok().json(result))
}

pub async fn set_mood(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    body: web::Json<SetMoodRequest>,
) -> AppResult<HttpResponse> {
    if body.mood_level < 1 || body.mood_level > 5 {
        return Ok(HttpResponse::BadRequest().json(serde_json::json!({
            "error": "Mood level must be between 1 and 5"
        })));
    }
    db.set_mood(&body)?;
    events::notify(&events, "mood_set");
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "ok"})))
}

pub async fn get_mood(
    db: web::Data<Database>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let date = path.into_inner();
    match db.get_mood(&date)? {
        Some(mood) => Ok(HttpResponse::Ok().json(mood)),
        None => Ok(HttpResponse::Ok().json(serde_json::json!(null))),
    }
}

pub async fn get_moods_range(
    db: web::Data<Database>,
    query: web::Query<RangeParams>,
) -> AppResult<HttpResponse> {
    let moods = db.get_moods_in_range(&query.start, &query.end)?;
    Ok(HttpResponse::Ok().json(moods))
}

pub async fn get_mood_stats(
    db: web::Data<Database>,
) -> AppResult<HttpResponse> {
    let stats = db.get_mood_stats()?;
    Ok(HttpResponse::Ok().json(stats))
}

pub async fn create_milestone(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    body: web::Json<CreateMilestoneRequest>,
) -> AppResult<HttpResponse> {
    let milestone = Milestone::new(
        body.title.clone(),
        body.date.clone(),
        body.mood_level,
        body.reminder_enabled.unwrap_or(false),
        body.reminder_date.clone(),
        body.recurrence.clone(),
    );
    db.create_milestone(&milestone)?;
    events::notify(&events, "milestone_created");
    Ok(HttpResponse::Created().json(milestone))
}

pub async fn get_milestones(
    db: web::Data<Database>,
    query: web::Query<MilestoneParams>,
) -> AppResult<HttpResponse> {
    let milestones = db.get_milestones(query.date.as_deref())?;
    Ok(HttpResponse::Ok().json(milestones))
}

pub async fn delete_milestone(
    db: web::Data<Database>,
    events: web::Data<events::EventBus>,
    path: web::Path<String>,
) -> AppResult<HttpResponse> {
    let id = path.into_inner();
    db.delete_milestone(&id)?;
    events::notify(&events, "milestone_deleted");
    Ok(HttpResponse::Ok().json(serde_json::json!({"status": "deleted"})))
}

pub async fn export_data(
    db: web::Data<Database>,
) -> AppResult<HttpResponse> {
    let data = db.export_all()?;
    Ok(HttpResponse::Ok().json(data))
}

use serde::Deserialize;

#[derive(Deserialize)]
pub struct RangeParams {
    pub start: String,
    pub end: String,
}

#[derive(Deserialize)]
pub struct MilestoneParams {
    pub date: Option<String>,
}
