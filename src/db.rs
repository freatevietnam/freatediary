use crate::errors::{AppError, AppResult};
use crate::models::*;
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
}

impl Database {
    pub fn open(path: &Path) -> AppResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;

        let db = Database {
            conn: Mutex::new(conn),
        };

        db.run_migrations()?;
        Ok(db)
    }

    fn run_migrations(&self) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();

        conn.execute_batch(
            "
            CREATE TABLE IF NOT EXISTS diary_entries (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                content TEXT NOT NULL DEFAULT '',
                mood_level INTEGER,
                is_milestone INTEGER NOT NULL DEFAULT 0,
                milestone_label TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS daily_moods (
                id TEXT PRIMARY KEY,
                date TEXT NOT NULL UNIQUE,
                mood_level INTEGER NOT NULL,
                note TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS milestones (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                date TEXT NOT NULL,
                mood_level INTEGER,
                reminder_enabled INTEGER NOT NULL DEFAULT 0,
                reminder_date TEXT,
                recurrence TEXT,
                created_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS file_metadata (
                id TEXT PRIMARY KEY,
                filename TEXT NOT NULL,
                original_name TEXT NOT NULL,
                mime_type TEXT NOT NULL,
                size INTEGER NOT NULL,
                entry_id TEXT,
                created_at TEXT NOT NULL,
                FOREIGN KEY (entry_id) REFERENCES diary_entries(id) ON DELETE SET NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_entries_created_at ON diary_entries(created_at);
            CREATE INDEX IF NOT EXISTS idx_entries_mood ON diary_entries(mood_level);
            CREATE INDEX IF NOT EXISTS idx_entries_milestone ON diary_entries(is_milestone);
            CREATE INDEX IF NOT EXISTS idx_moods_date ON daily_moods(date);
            CREATE INDEX IF NOT EXISTS idx_milestones_date ON milestones(date);
            CREATE INDEX IF NOT EXISTS idx_files_entry ON file_metadata(entry_id);
            ",
        )?;

        conn.execute_batch(
            "ALTER TABLE milestones ADD COLUMN mood_level INTEGER;",
        ).ok();

        conn.execute(
            "CREATE VIRTUAL TABLE IF NOT EXISTS entries_fts USING fts5(title, content, content=diary_entries, content_rowid=rowid)",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS entries_ai AFTER INSERT ON diary_entries BEGIN
                INSERT INTO entries_fts(rowid, title, content) VALUES (new.rowid, new.title, new.content);
            END;",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS entries_ad AFTER DELETE ON diary_entries BEGIN
                INSERT INTO entries_fts(entries_fts, rowid, title, content) VALUES('delete', old.rowid, old.title, old.content);
            END;",
            [],
        )?;

        conn.execute(
            "CREATE TRIGGER IF NOT EXISTS entries_au AFTER UPDATE ON diary_entries BEGIN
                INSERT INTO entries_fts(entries_fts, rowid, title, content) VALUES('delete', old.rowid, old.title, old.content);
                INSERT INTO entries_fts(rowid, title, content) VALUES (new.rowid, new.title, new.content);
            END;",
            [],
        )?;

        Ok(())
    }

    pub fn get_setting(&self, key: &str) -> AppResult<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT value FROM settings WHERE key = ?1")?;
        let result = stmt
            .query_row(params![key], |row| row.get::<_, String>(0))
            .ok();
        Ok(result)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn store_master_key(&self, encrypted_key: &str) -> AppResult<()> {
        self.set_setting("master_key", encrypted_key)
    }

    pub fn store_password_hash(&self, hash: &str) -> AppResult<()> {
        self.set_setting("password_hash", hash)
    }

    pub fn get_password_hash(&self) -> AppResult<Option<String>> {
        self.get_setting("password_hash")
    }

    pub fn create_entry(&self, entry: &DiaryEntry) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO diary_entries (id, title, content, mood_level, is_milestone, milestone_label, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                entry.id,
                entry.title,
                entry.content,
                entry.mood_level,
                entry.is_milestone as i32,
                entry.milestone_label,
                entry.created_at,
                entry.updated_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_entry(&self, id: &str) -> AppResult<Option<DiaryEntry>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, content, mood_level, is_milestone, milestone_label, created_at, updated_at
             FROM diary_entries WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(DiaryEntry {
                id: row.get(0)?,
                title: row.get(1)?,
                content: row.get(2)?,
                mood_level: row.get(3)?,
                is_milestone: row.get::<_, i32>(4)? != 0,
                milestone_label: row.get(5)?,
                created_at: row.get(6)?,
                updated_at: row.get(7)?,
            })
        })?;
        match rows.next() {
            Some(Ok(entry)) => Ok(Some(entry)),
            Some(Err(e)) => Err(AppError::DatabaseError(e.to_string())),
            None => Ok(None),
        }
    }

    pub fn update_entry(&self, id: &str, req: &UpdateEntryRequest) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.fZ").to_string();

        let mut query = String::from("UPDATE diary_entries SET updated_at = ?1");
        let mut param_values: Vec<Box<dyn rusqlite::types::ToSql>> =
            vec![Box::new(now.clone())];

        if let Some(ref title) = req.title {
            query.push_str(", title = ?");
            param_values.push(Box::new(title.clone()));
        }
        if let Some(ref content) = req.content {
            query.push_str(", content = ?");
            param_values.push(Box::new(content.clone()));
        }
        if let Some(mood) = req.mood_level {
            query.push_str(", mood_level = ?");
            param_values.push(Box::new(mood));
        }
        if let Some(is_milestone) = req.is_milestone {
            query.push_str(", is_milestone = ?");
            param_values.push(Box::new(is_milestone as i32));
        }
        if let Some(ref label) = req.milestone_label {
            query.push_str(", milestone_label = ?");
            param_values.push(Box::new(label.clone()));
        }

        query.push_str(" WHERE id = ?");
        let id_param: Box<dyn rusqlite::types::ToSql> = Box::new(id.to_string());
        param_values.push(id_param);

        let params_ref: Vec<&dyn rusqlite::types::ToSql> =
            param_values.iter().map(|p| p.as_ref()).collect();

        conn.execute(&query, params_ref.as_slice())?;
        Ok(())
    }

    pub fn delete_entry(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM diary_entries WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn list_entries(
        &self,
        page: i64,
        page_size: i64,
        search: Option<&str>,
    ) -> AppResult<PaginatedResponse<DiaryEntry>> {
        let conn = self.conn.lock().unwrap();
        let offset = (page - 1) * page_size;

        let (count_query, items_query, query_params): (
            String,
            String,
            Vec<Box<dyn rusqlite::types::ToSql>>,
        ) = if let Some(query_str) = search {
            if query_str.is_empty() {
                (
                    "SELECT COUNT(*) FROM diary_entries".to_string(),
                    "SELECT id, title, content, mood_level, is_milestone, milestone_label, created_at, updated_at
                     FROM diary_entries ORDER BY created_at DESC LIMIT ?1 OFFSET ?2"
                        .to_string(),
                    vec![Box::new(page_size), Box::new(offset)],
                )
            } else {
                (
                    "SELECT COUNT(*) FROM entries_fts WHERE entries_fts MATCH ?1".to_string(),
                    "SELECT e.id, e.title, e.content, e.mood_level, e.is_milestone, e.milestone_label, e.created_at, e.updated_at
                     FROM diary_entries e
                     JOIN entries_fts fts ON e.rowid = fts.rowid
                     WHERE entries_fts MATCH ?1
                     ORDER BY rank
                     LIMIT ?2 OFFSET ?3"
                        .to_string(),
                    vec![
                        Box::new(query_str.to_string()),
                        Box::new(page_size),
                        Box::new(offset),
                    ],
                )
            }
        } else {
            (
                "SELECT COUNT(*) FROM diary_entries".to_string(),
                "SELECT id, title, content, mood_level, is_milestone, milestone_label, created_at, updated_at
                 FROM diary_entries ORDER BY created_at DESC LIMIT ?1 OFFSET ?2"
                    .to_string(),
                vec![Box::new(page_size), Box::new(offset)],
            )
        };

        let total: i64 = {
            let params_ref: Vec<&dyn rusqlite::types::ToSql> =
                query_params.iter().take(if search.is_some() && search.unwrap_or("").len() > 0 { 1 } else { 0 }).map(|p| p.as_ref()).collect();
            if params_ref.is_empty() {
                conn.query_row(&count_query, [], |row| row.get(0))?
            } else {
                conn.query_row(&count_query, params_ref.as_slice(), |row| row.get(0))?
            }
        };

        let params_ref: Vec<&dyn rusqlite::types::ToSql> =
            query_params.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&items_query)?;
        let entries = stmt
            .query_map(params_ref.as_slice(), |row| {
                Ok(DiaryEntry {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    content: row.get(2)?,
                    mood_level: row.get(3)?,
                    is_milestone: row.get::<_, i32>(4)? != 0,
                    milestone_label: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        Ok(PaginatedResponse {
            items: entries,
            total,
            page,
            page_size,
        })
    }

    pub fn set_mood(&self, req: &SetMoodRequest) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.fZ").to_string();
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO daily_moods (id, date, mood_level, note, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(date) DO UPDATE SET mood_level = ?3, note = ?4",
            params![id, req.date, req.mood_level, req.note, now],
        )?;
        Ok(())
    }

    pub fn get_mood(&self, date: &str) -> AppResult<Option<DailyMood>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, date, mood_level, note, created_at FROM daily_moods WHERE date = ?1",
        )?;
        let mut rows = stmt.query_map(params![date], |row| {
            Ok(DailyMood {
                id: row.get(0)?,
                date: row.get(1)?,
                mood_level: row.get(2)?,
                note: row.get(3)?,
                created_at: row.get(4)?,
            })
        })?;
        match rows.next() {
            Some(Ok(mood)) => Ok(Some(mood)),
            Some(Err(e)) => Err(AppError::DatabaseError(e.to_string())),
            None => Ok(None),
        }
    }

    pub fn get_moods_in_range(
        &self,
        start_date: &str,
        end_date: &str,
    ) -> AppResult<Vec<DailyMood>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, date, mood_level, note, created_at FROM daily_moods
             WHERE date >= ?1 AND date <= ?2 ORDER BY date",
        )?;
        let moods = stmt
            .query_map(params![start_date, end_date], |row| {
                Ok(DailyMood {
                    id: row.get(0)?,
                    date: row.get(1)?,
                    mood_level: row.get(2)?,
                    note: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;
        Ok(moods)
    }

    pub fn get_mood_stats(&self) -> AppResult<MoodStats> {
        let conn = self.conn.lock().unwrap();

        let avg_mood: f64 = conn
            .query_row(
                "SELECT COALESCE(AVG(mood_level), 0.0) FROM (
                    SELECT mood_level FROM daily_moods WHERE mood_level IS NOT NULL
                    UNION ALL
                    SELECT mood_level FROM milestones WHERE mood_level IS NOT NULL
                )",
                [],
                |row| row.get(0),
            )?;

        let mut stmt = conn.prepare(
            "SELECT mood_level, COUNT(*) as count FROM (
                SELECT mood_level FROM daily_moods WHERE mood_level IS NOT NULL
                UNION ALL
                SELECT mood_level FROM milestones WHERE mood_level IS NOT NULL
            ) GROUP BY mood_level ORDER BY mood_level",
        )?;
        let distribution = stmt
            .query_map([], |row| {
                Ok(MoodCount {
                    level: row.get(0)?,
                    label: mood_label(row.get::<_, i32>(0)?),
                    count: row.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        let current_mood: Option<i32> = conn
            .query_row(
                "SELECT mood_level FROM daily_moods WHERE date = date('now')
                 UNION
                 SELECT mood_level FROM milestones WHERE date = date('now') AND mood_level IS NOT NULL
                 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .ok();

        let streak = self.calculate_mood_streak(&conn)?;

        Ok(MoodStats {
            average_mood: avg_mood,
            mood_distribution: distribution,
            streak,
            current_mood,
        })
    }

    fn calculate_mood_streak(&self, conn: &Connection) -> AppResult<i64> {
        let mut stmt = conn.prepare(
            "SELECT date FROM daily_moods ORDER BY date DESC LIMIT 365",
        )?;
        let dates: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        if dates.is_empty() {
            return Ok(0);
        }

        let mut streak: i64 = 0;
        let today = chrono::Utc::now().date_naive();

        for (i, date_str) in dates.iter().enumerate() {
            if let Ok(date) =
                chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
            {
                let expected = today - chrono::Duration::days(i as i64);
                if date == expected {
                    streak += 1;
                } else {
                    break;
                }
            } else {
                break;
            }
        }

        Ok(streak)
    }

    pub fn create_milestone(&self, milestone: &Milestone) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO milestones (id, title, date, mood_level, reminder_enabled, reminder_date, recurrence, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                milestone.id,
                milestone.title,
                milestone.date,
                milestone.mood_level,
                milestone.reminder_enabled as i32,
                milestone.reminder_date,
                milestone.recurrence,
                milestone.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_milestones(&self, date: Option<&str>) -> AppResult<Vec<Milestone>> {
        let conn = self.conn.lock().unwrap();
        let (query, params_vec): (String, Vec<Box<dyn rusqlite::types::ToSql>>) =
            if let Some(d) = date {
                (
                    "SELECT id, title, date, mood_level, reminder_enabled, reminder_date, recurrence, created_at
                     FROM milestones WHERE date = ?1 ORDER BY created_at DESC"
                        .to_string(),
                    vec![Box::new(d.to_string())],
                )
            } else {
                (
                    "SELECT id, title, date, mood_level, reminder_enabled, reminder_date, recurrence, created_at
                     FROM milestones ORDER BY date DESC"
                        .to_string(),
                    vec![],
                )
            };

        let params_ref: Vec<&dyn rusqlite::types::ToSql> =
            params_vec.iter().map(|p| p.as_ref()).collect();

        let mut stmt = conn.prepare(&query)?;
        let milestones = stmt
            .query_map(params_ref.as_slice(), |row| {
                Ok(Milestone {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    date: row.get(2)?,
                    mood_level: row.get(3)?,
                    reminder_enabled: row.get::<_, i32>(4)? != 0,
                    reminder_date: row.get(5)?,
                    recurrence: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;
        Ok(milestones)
    }

    pub fn delete_milestone(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM milestones WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn create_file_metadata(&self, metadata: &FileMetadata) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO file_metadata (id, filename, original_name, mime_type, size, entry_id, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                metadata.id,
                metadata.filename,
                metadata.original_name,
                metadata.mime_type,
                metadata.size,
                metadata.entry_id,
                metadata.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_file_metadata(&self, id: &str) -> AppResult<Option<FileMetadata>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, filename, original_name, mime_type, size, entry_id, created_at
             FROM file_metadata WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| {
            Ok(FileMetadata {
                id: row.get(0)?,
                filename: row.get(1)?,
                original_name: row.get(2)?,
                mime_type: row.get(3)?,
                size: row.get(4)?,
                entry_id: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        match rows.next() {
            Some(Ok(meta)) => Ok(Some(meta)),
            Some(Err(e)) => Err(AppError::DatabaseError(e.to_string())),
            None => Ok(None),
        }
    }

    pub fn list_all_file_metadata(&self) -> AppResult<Vec<FileMetadata>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, filename, original_name, mime_type, size, entry_id, created_at
             FROM file_metadata ORDER BY created_at DESC",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(FileMetadata {
                    id: row.get(0)?,
                    filename: row.get(1)?,
                    original_name: row.get(2)?,
                    mime_type: row.get(3)?,
                    size: row.get(4)?,
                    entry_id: row.get(5)?,
                    created_at: row.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;
        Ok(rows)
    }

    pub fn delete_file_metadata(&self, id: &str) -> AppResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM file_metadata WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    pub fn export_all(&self) -> AppResult<ExportData> {
        let conn = self.conn.lock().unwrap();

        let mut stmt = conn.prepare(
            "SELECT id, title, content, mood_level, is_milestone, milestone_label, created_at, updated_at
             FROM diary_entries ORDER BY created_at DESC",
        )?;
        let entries = stmt
            .query_map([], |row| {
                Ok(DiaryEntry {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    content: row.get(2)?,
                    mood_level: row.get(3)?,
                    is_milestone: row.get::<_, i32>(4)? != 0,
                    milestone_label: row.get(5)?,
                    created_at: row.get(6)?,
                    updated_at: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        let mut stmt = conn.prepare(
            "SELECT id, date, mood_level, note, created_at FROM daily_moods ORDER BY date DESC",
        )?;
        let moods = stmt
            .query_map([], |row| {
                Ok(DailyMood {
                    id: row.get(0)?,
                    date: row.get(1)?,
                    mood_level: row.get(2)?,
                    note: row.get(3)?,
                    created_at: row.get(4)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        let mut stmt = conn.prepare(
            "SELECT id, title, date, mood_level, reminder_enabled, reminder_date, recurrence, created_at
             FROM milestones ORDER BY date DESC",
        )?;
        let milestones = stmt
            .query_map([], |row| {
                Ok(Milestone {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    date: row.get(2)?,
                    mood_level: row.get(3)?,
                    reminder_enabled: row.get::<_, i32>(4)? != 0,
                    reminder_date: row.get(5)?,
                    recurrence: row.get(6)?,
                    created_at: row.get(7)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| AppError::DatabaseError(e.to_string()))?;

        Ok(ExportData {
            entries,
            moods,
            milestones,
        })
    }
}

fn mood_label(level: i32) -> String {
    match level {
        1 => "Sad".to_string(),
        2 => "Melancholic".to_string(),
        3 => "Neutral".to_string(),
        4 => "Good".to_string(),
        5 => "Happy".to_string(),
        _ => "Unknown".to_string(),
    }
}
