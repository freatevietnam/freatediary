mod auth;
mod crypto;
mod db;
mod errors;
mod events;
mod handlers;
mod middleware;
mod models;
mod vault;

use actix_cors::Cors;
use actix_files as fs;
use actix_web::{web, App, HttpServer, middleware as actix_mw};
use auth::AuthManager;
use db::Database;
use std::path::PathBuf;

const APP_NAME: &str = "Freate Diary";
const APP_VERSION: &str = "1.0.0";

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    env_logger::init_from_env(env_logger::Env::default().default_filter_or("info"));

    let config = load_config();
    let data_dir = get_data_dir();
    std::fs::create_dir_all(&data_dir).ok();
    std::fs::create_dir_all(data_dir.join("raw")).ok();
    std::fs::create_dir_all("raw").ok();
    std::fs::create_dir_all("mnt").ok();

    let db_path = data_dir.join("freate_diary.db");
    let server_host = config.server.host.clone();
    let server_port = config.server.port;

    let is_first_run = !db_path.exists();

    log::info!("{} v{}", APP_NAME, APP_VERSION);
    log::info!("Data directory: {:?}", data_dir);
    log::info!("First run: {}", if is_first_run { "yes" } else { "no" });

    let database = Database::open(&db_path)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;

    let auth_manager = AuthManager::new(
        config.auth.session_timeout_minutes as i64,
        config.auth.max_login_attempts,
        config.auth.rate_limit_window_seconds,
    );

    if !is_first_run {
        if let Ok(password_hash) = database.get_password_hash() {
            if let Some(hash) = password_hash {
                auth_manager.set_password_hash(hash);
                log::info!("Loaded password hash from database");
            }
        }
    }

    let event_bus = events::create_event_bus();
    let event_bus_data = web::Data::new(event_bus.clone());

    let auth_data = web::Data::new(auth_manager);
    let auth_for_shutdown = auth_data.clone();
    let db_data = web::Data::new(database);

    let url = format!("http://{}:{}", server_host, server_port);
    log::info!("{} is running at {}", APP_NAME, url);

    let dns_ok = setup_local_dns();

    let open_url = if dns_ok {
        "http://diary.freate/".to_string()
    } else {
        let fallback = if cfg!(windows) { "127.0.0.1" } else { "localhost" };
        format!("http://{}:{}", fallback, server_port)
    };

    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        if let Err(e) = webbrowser::open(&open_url) {
            log::warn!("Failed to open browser: {}", e);
        }
    });

    let server = HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin()
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        let static_dir = find_static_dir();

        App::new()
            .wrap(cors)
            .wrap(actix_mw::Logger::default())
            .wrap(middleware::AuthMiddleware)
            .app_data(auth_data.clone())
            .app_data(db_data.clone())
            .app_data(event_bus_data.clone())
            .app_data(web::PayloadConfig::new(50 * 1024 * 1024))
            .service(
                web::scope("/api")
                    .route("/status", web::get().to(handlers::auth_handler::get_status))
                    .route("/setup", web::post().to(handlers::auth_handler::setup))
                    .route("/login", web::post().to(handlers::auth_handler::login))
                    .route("/logout", web::post().to(handlers::auth_handler::logout))
                    .route("/refresh", web::post().to(handlers::auth_handler::refresh))
                    .route("/shutdown", web::post().to(handlers::auth_handler::shutdown))
                    .route("/events", web::get().to(events::sse_handler))
                    .route("/entries", web::get().to(handlers::entries_handler::list_entries))
                    .route("/entries", web::post().to(handlers::entries_handler::create_entry))
                    .route("/entries/{id}", web::get().to(handlers::entries_handler::get_entry))
                    .route("/entries/{id}", web::put().to(handlers::entries_handler::update_entry))
                    .route("/entries/{id}", web::delete().to(handlers::entries_handler::delete_entry))
                    .route("/mood", web::post().to(handlers::entries_handler::set_mood))
                    .route("/mood/{date}", web::get().to(handlers::entries_handler::get_mood))
                    .route("/moods/range", web::get().to(handlers::entries_handler::get_moods_range))
                    .route("/moods/stats", web::get().to(handlers::entries_handler::get_mood_stats))
                    .route("/milestones", web::post().to(handlers::entries_handler::create_milestone))
                    .route("/milestones", web::get().to(handlers::entries_handler::get_milestones))
                    .route("/milestones/{id}", web::delete().to(handlers::entries_handler::delete_milestone))
                    .route("/export", web::get().to(handlers::entries_handler::export_data))
                    .route("/files/upload", web::post().to(handlers::files_handler::upload_file))
                    .route("/files", web::get().to(handlers::files_handler::list_files))
                    .route("/files/{id}/meta", web::get().to(handlers::files_handler::get_file_metadata))
                    .route("/files/{id}", web::delete().to(handlers::files_handler::delete_file)),
            )
            .route("/files/{id}", web::get().to(handlers::files_handler::get_file))
            .service(fs::Files::new("/static", static_dir.clone()).show_files_listing())
            .route("/", web::get().to(index_handler))
    })
    .bind(format!("{}:{}", server_host, server_port))?
    .run();

    tokio::spawn(async move {
        tokio::signal::ctrl_c().await.ok();
        log::info!("Received Ctrl+C, unmounting vault...");
        if let Some(key) = auth_for_shutdown.get_encryption_key() {
            let _ = vault::unmount(&key);
        }
        log::info!("Vault unmounted. Goodbye.");
        std::process::exit(0);
    });

    server.await
}

async fn index_handler() -> actix_web::HttpResponse {
    let static_dir = find_static_dir();
    let index_path = static_dir.join("index.html");
    match std::fs::read_to_string(&index_path) {
        Ok(content) => actix_web::HttpResponse::Ok()
            .insert_header(("Content-Type", "text/html; charset=utf-8"))
            .body(content),
        Err(_) => actix_web::HttpResponse::NotFound().body("Index file not found"),
    }
}

fn find_static_dir() -> PathBuf {
    let candidates = vec![
        PathBuf::from("static"),
        PathBuf::from("../static"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static"),
    ];
    for candidate in &candidates {
        if candidate.join("index.html").exists() {
            return candidate.clone();
        }
    }
    PathBuf::from("static")
}

fn get_data_dir() -> PathBuf {
    if let Some(proj_dirs) = directories::ProjectDirs::from("com", "freatevietnam", "freate-diary")
    {
        proj_dirs.data_dir().to_path_buf()
    } else {
        PathBuf::from(".")
    }
}

fn setup_local_dns() -> bool {
    let hosts_path: PathBuf = if cfg!(windows) {
        PathBuf::from(r"C:\Windows\System32\drivers\etc\hosts")
    } else {
        PathBuf::from("/etc/hosts")
    };

    let entry = "127.0.0.1\tdiary.freate";

    let has_entry = std::fs::read_to_string(&hosts_path)
        .ok()
        .map_or(false, |c| c.contains("diary.freate"));

    if !has_entry {
        match std::fs::OpenOptions::new().append(true).open(&hosts_path) {
            Ok(mut file) => {
                use std::io::Write;
                if writeln!(file, "{}", entry).is_ok() {
                    log::info!("Added local DNS entry: diary.freate -> 127.0.0.1");
                } else {
                    log::warn!("Could not write hosts entry.");
                    return false;
                }
            }
            Err(e) => {
                log::warn!("Could not write to hosts file ({}). Try running as administrator.", e);
                return false;
            }
        }
    }

    let resolves = std::net::ToSocketAddrs::to_socket_addrs(&("diary.freate", 0))
        .ok()
        .map_or(false, |mut addrs| {
            addrs.any(|a| a.ip().is_loopback())
        });

    if resolves {
        log::info!("Local DNS verified: diary.freate -> 127.0.0.1");
        true
    } else {
        log::warn!("diary.freate does not resolve to localhost. Check your hosts file.");
        false
    }
}

fn load_config() -> Config {
    let config_paths = vec![
        PathBuf::from("config.toml"),
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("config.toml"),
    ];

    for path in &config_paths {
        if path.exists() {
            if let Ok(content) = std::fs::read_to_string(path) {
                if let Ok(config) = toml::from_str::<Config>(&content) {
                    log::info!("Loaded configuration from {:?}", path);
                    return config;
                }
            }
        }
    }

    log::info!("Using default configuration");
    Config::default()
}

#[derive(serde::Deserialize, Clone)]
struct Config {
    server: ServerConfig,
    auth: AuthConfig,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            server: ServerConfig {
                host: "127.0.0.1".to_string(),
                port: 7376,
            },
            auth: AuthConfig {
                session_timeout_minutes: 60,
                max_login_attempts: 5,
                rate_limit_window_seconds: 300,
            },
        }
    }
}

#[derive(serde::Deserialize, Clone)]
struct ServerConfig {
    host: String,
    port: u16,
}

#[derive(serde::Deserialize, Clone)]
struct AuthConfig {
    session_timeout_minutes: u64,
    max_login_attempts: i32,
    rate_limit_window_seconds: i64,
}
