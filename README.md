# Freate Diary

A secure, encrypted, local-first diary application built with Rust. Features military-grade AES-256-GCM encryption, mood tracking, milestones, full-text search, a rich Markdown editor, and an encrypted file vault with mount/unmount lifecycle.

## Architecture

- **Backend**: Rust with Actix-web framework
- **Storage**: SQLite database
- **Encryption**: AES-256-GCM with AES-NI hardware acceleration (file contents); Argon2id (password hashing & key derivation)
- **Vault**: Files stored encrypted at rest in `raw/`, decrypted to `mnt/` on login, re-encrypted on lock/shutdown/Ctrl+C
- **Frontend**: Single-page application, pure CSS (warm paper/diary aesthetic), Marked.js, Highlight.js, MathJax
- **Live Updates**: Server-Sent Events (SSE) for auto-refresh across all views

## Features

### Core
- Encrypted diary entries with Markdown editing and live preview
- Mood tracking with 5-level scale (Sad → Happy)
- Milestone marking with calendar display and recurrence
- Full-text search across all entries
- Calendar view with mood color indicators and milestone markers
- MathJax support for mathematical notation
- Code syntax highlighting via Highlight.js

### File Management
- Encrypted file vault with mount/unmount lifecycle
- File upload (no extension filtering — any file type accepted)
- Floating upload panel with per-file status (pending/uploading/success/failed)
- Copy link button for each file (dynamic path: `/files/{id}`)
- File manager grid view with download, copy link, and delete
- Duplicate filename detection (shows date alongside name)
- Files renamed to random 32-char alphanumeric + original extension

### Security
- AES-256-GCM encryption (hardware-accelerated via AES-NI) — ~100,000× faster than scrypt-based age
- **Zero-knowledge**: Server cannot access unencrypted data without the master password
- **Encrypted vault**: All files encrypted at rest in `raw/`; decrypted to `mnt/` only after successful login
- **Safe shutdown**: Vault re-encrypts on lock, shutdown API, or Ctrl+C
- **Token persistence**: Auth token stored in localStorage; auto-validated on page load
- **Session tokens**: Stored in memory, invalidated on logout or shutdown
- **Rate-limited login**: Throttled brute-force prevention
- **Memory safety**: Decrypted content handled in memory only
- **No password recovery**: Master password cannot be recovered; store it safely

### UI/UX
- Warm paper/diary aesthetic with amber accent
- Playfair Display serif headings, Inter body, JetBrains Mono code
- Dark mode toggle
- Floating Action Button (FAB) for quick file upload
- SSE live auto-refresh — no manual reload needed
- Responsive layout

## Prerequisites

- Rust 1.74+ (install via [rustup](https://rustup.rs/))

## Build

```bash
cargo build --release
```

## Run

```bash
cargo run --release
```

Or directly:

```bash
./target/release/freate-diary
```

The application will:
1. **First launch**: Prompt you to create a master password to initialize the encrypted vault
2. **Subsequent launches**: Ask for your master password to unlock
3. Open your browser to `http://127.0.0.1:7376` (or `http://diary.freate/` if DNS resolves)
4. Data is stored in the platform-appropriate application data directory:
   - Linux: `~/.local/share/freate-diary/`
   - macOS: `~/Library/Application Support/com.freatevietnam.freate-diary/`
   - Windows: `C:\Users\<User>\AppData\Roaming\com.freatevietnam.freate-diary\`

## Configuration

Create a `config.toml` file in the working directory or alongside the binary:

```toml
[server]
host = "127.0.0.1"
port = 7376

[auth]
session_timeout_minutes = 60
max_login_attempts = 5
rate_limit_window_seconds = 300
```

## Local DNS

The application automatically attempts to register `diary.freate` → `127.0.0.1` in your system hosts file. If successful, you can access the app at `http://diary.freate/`. Requires administrator/root privileges.

## Vault Lifecycle

```
┌──────────┐    Login     ┌──────────┐
│  raw/    │ ──────────→  │  mnt/    │
│ (encrypt)│   Decrypt    │(decrypted)│
└──────────┘              └──────────┘
     ↑                         │
     │    Lock / Shutdown       │
     │    / Ctrl+C              │
     └─────────────────────────┘
            Re-encrypt
```

- **`raw/`**: Encrypted files at rest (persistent, committable)
- **`mnt/`**: Decrypted files during active session (ephemeral, gitignored)

## API Endpoints

| Method | Path | Description |
|--------|------|-------------|
| GET | `/api/status` | Check initialization status (with token validation) |
| POST | `/api/setup` | Create master password (first launch) |
| POST | `/api/login` | Authenticate with master password |
| POST | `/api/logout` | Invalidate session + unmount vault |
| POST | `/api/shutdown` | Stop the server + unmount vault |
| GET | `/api/events` | SSE event stream for live updates |
| GET | `/api/entries` | List entries (paginated, searchable) |
| POST | `/api/entries` | Create new entry |
| GET | `/api/entries/{id}` | Get entry by ID |
| PUT | `/api/entries/{id}` | Update entry |
| DELETE | `/api/entries/{id}` | Delete entry |
| POST | `/api/mood` | Set daily mood |
| GET | `/api/mood/{date}` | Get mood for date |
| GET | `/api/moods/range` | Get moods in date range |
| GET | `/api/moods/stats` | Get mood statistics |
| POST | `/api/milestones` | Create milestone |
| GET | `/api/milestones` | List milestones |
| DELETE | `/api/milestones/{id}` | Delete milestone |
| POST | `/api/files/upload` | Upload file |
| GET | `/api/files` | List all file metadata |
| GET | `/api/files/{id}/meta` | Get file metadata |
| DELETE | `/api/files/{id}` | Delete file |
| GET | `/files/{id}` | Download/serve file (public) |
| GET | `/api/export` | Export all data as JSON |

## Development

```bash
# Build with optimizations (zero warnings)
cargo build --release

# Run tests
cargo test

# Check for issues
cargo clippy

# Format code
cargo fmt
```

## Project Structure

```
src/
├── auth.rs              # Session management, token validation
├── crypto.rs            # AES-256-GCM encryption, Argon2id KDF
├── db.rs                # SQLite database layer
├── errors.rs            # Error types
├── events.rs            # SSE event bus
├── handlers/
│   ├── auth_handler.rs  # Auth endpoints (setup, login, logout, shutdown)
│   ├── entries_handler.rs # Diary entries CRUD
│   └── files_handler.rs # File upload/download/delete/list
├── main.rs              # Server setup, routes, Ctrl+C handler
├── middleware.rs         # Auth middleware
├── models.rs            # Data models
└── vault.rs             # Mount/unmount lifecycle
static/
├── css/style.css        # Pure CSS (warm paper aesthetic)
├── js/app.js            # SPA frontend
└── index.html           # Entry point
```

## License

MIT
