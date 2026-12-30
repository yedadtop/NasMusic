use anyhow::Result;
use chrono::Local;
use r2d2::Pool;
use r2d2_sqlite::SqliteConnectionManager;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::time::Duration;

pub type DbPool = Pool<SqliteConnectionManager>;

/// 初始化 SQLite 连接池，并确保兼容原 Django 版本的表结构存在
pub fn init_db(db_path: &Path) -> Result<DbPool> {
    if let Some(parent) = db_path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let manager = SqliteConnectionManager::file(db_path).with_init(|conn| {
        conn.busy_timeout(Duration::from_secs(20))?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA synchronous = NORMAL;",
        )?;
        Ok(())
    });

    let pool = Pool::builder().max_size(16).build(manager)?;

    {
        let conn = pool.get()?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS "library_artist" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "name" varchar(255) NOT NULL UNIQUE
            );
            CREATE TABLE IF NOT EXISTS "library_album" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "title" varchar(255) NOT NULL,
                "artist_id" bigint NOT NULL REFERENCES "library_artist" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
            );
            CREATE TABLE IF NOT EXISTS "library_track" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "title" varchar(255) NOT NULL,
                "file_path" varchar(1024) NOT NULL UNIQUE,
                "lyrics" text NULL,
                "cover_thumbnail" varchar(100) NULL,
                "duration" real NOT NULL,
                "format" varchar(10) NOT NULL,
                "added_at" datetime NOT NULL,
                "album_id" bigint NOT NULL REFERENCES "library_album" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
                "artist_id" bigint NOT NULL REFERENCES "library_artist" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
                "search_text" varchar(2048) NOT NULL DEFAULT ''
            );
            CREATE TABLE IF NOT EXISTS "library_track_artists" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "track_id" bigint NOT NULL REFERENCES "library_track" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
                "artist_id" bigint NOT NULL REFERENCES "library_artist" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED
            );
            CREATE INDEX IF NOT EXISTS "idx_track_search_text" ON "library_track" ("search_text");
            CREATE INDEX IF NOT EXISTS "idx_track_added_at" ON "library_track" ("added_at");
            CREATE INDEX IF NOT EXISTS "idx_track_artists_track" ON "library_track_artists" ("track_id");
            CREATE INDEX IF NOT EXISTS "idx_track_artists_artist" ON "library_track_artists" ("artist_id");

            CREATE TABLE IF NOT EXISTS "library_playlist" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "name" varchar(255) NOT NULL COLLATE NOCASE UNIQUE,
                "description" text NOT NULL DEFAULT '',
                "created_at" datetime NOT NULL,
                "updated_at" datetime NOT NULL
            );
            CREATE TABLE IF NOT EXISTS "library_playlist_tracks" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "playlist_id" bigint NOT NULL REFERENCES "library_playlist" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
                "track_id" bigint NOT NULL REFERENCES "library_track" ("id") ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
                "position" integer NOT NULL DEFAULT 0,
                "added_at" datetime NOT NULL,
                UNIQUE ("playlist_id", "track_id")
            );
            CREATE INDEX IF NOT EXISTS "idx_playlist_tracks_playlist" ON "library_playlist_tracks" ("playlist_id", "position", "id");
            CREATE INDEX IF NOT EXISTS "idx_playlist_tracks_track" ON "library_playlist_tracks" ("track_id");

            CREATE TABLE IF NOT EXISTS "scanner_scantask" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "status" varchar(20) NOT NULL,
                "target_path" varchar(1024) NOT NULL,
                "total_files" integer NOT NULL,
                "processed_files" integer NOT NULL,
                "added_count" integer NOT NULL,
                "updated_count" integer NOT NULL,
                "current_file" varchar(1024) NULL,
                "error_message" text NULL,
                "created_at" datetime NOT NULL,
                "updated_at" datetime NOT NULL,
                "deleted_count" integer NOT NULL,
                "result_summary" text NULL
            );
            CREATE TABLE IF NOT EXISTS "scanner_systemconfig" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "key" varchar(100) NOT NULL UNIQUE,
                "value" varchar(1024) NOT NULL,
                "description" varchar(255) NULL,
                "updated_at" datetime NOT NULL
            );
            CREATE TABLE IF NOT EXISTS "scraper_scraperapi" (
                "id" integer NOT NULL PRIMARY KEY AUTOINCREMENT,
                "name" varchar(100) NOT NULL,
                "url" varchar(500) NOT NULL,
                "is_active" bool NOT NULL,
                "priority" integer NOT NULL,
                "created_at" datetime NOT NULL,
                "updated_at" datetime NOT NULL
            );
            "#,
        )?;
    }

    Ok(pool)
}

pub fn now_str() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

pub fn now_iso() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
}

pub fn get_music_path(conn: &Connection) -> Option<String> {
    conn.query_row(
        "SELECT value FROM scanner_systemconfig WHERE key = 'music_path'",
        [],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
    .filter(|s| !s.trim().is_empty())
}

pub fn get_or_create_artist(conn: &Connection, name: &str) -> Result<i64> {
    let name = if name.trim().is_empty() {
        "Unknown Artist"
    } else {
        name.trim()
    };
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM library_artist WHERE name = ?1",
            params![name],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    conn.execute("INSERT INTO library_artist (name) VALUES (?1)", params![name])?;
    Ok(conn.last_insert_rowid())
}

pub fn get_or_create_album(conn: &Connection, title: &str, primary_artist_id: i64) -> Result<i64> {
    let title = if title.trim().is_empty() {
        "Unknown Album"
    } else {
        title.trim()
    };
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM library_album WHERE title = ?1 LIMIT 1",
            params![title],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let artist_id = if title == "Unknown Album" {
        get_or_create_artist(conn, "Unknown Artist")?
    } else {
        primary_artist_id
    };
    conn.execute(
        "INSERT INTO library_album (title, artist_id) VALUES (?1, ?2)",
        params![title, artist_id],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn set_track_artists(conn: &Connection, track_id: i64, artist_ids: &[i64]) -> Result<()> {
    conn.execute(
        "DELETE FROM library_track_artists WHERE track_id = ?1",
        params![track_id],
    )?;
    let mut seen = std::collections::HashSet::new();
    for &aid in artist_ids {
        if seen.insert(aid) {
            conn.execute(
                "INSERT INTO library_track_artists (track_id, artist_id) VALUES (?1, ?2)",
                params![track_id, aid],
            )?;
        }
    }
    Ok(())
}

pub fn build_search_text(conn: &Connection, track_id: i64) -> Result<String> {
    let (title, artist_name, album_title): (String, String, String) = conn.query_row(
        "SELECT t.title, a.name, al.title
         FROM library_track t
         JOIN library_artist a ON t.artist_id = a.id
         JOIN library_album al ON t.album_id = al.id
         WHERE t.id = ?1",
        params![track_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;

    let mut artist_names = std::collections::BTreeSet::new();
    if !artist_name.is_empty() {
        artist_names.insert(artist_name);
    }
    let mut stmt = conn.prepare(
        "SELECT a.name FROM library_artist a
         JOIN library_track_artists ta ON ta.artist_id = a.id
         WHERE ta.track_id = ?1",
    )?;
    let rows = stmt.query_map(params![track_id], |r| r.get::<_, String>(0))?;
    for n in rows.flatten() {
        if !n.is_empty() {
            artist_names.insert(n);
        }
    }

    let mut parts = Vec::new();
    if !title.is_empty() {
        parts.push(title);
    }
    if !album_title.is_empty() {
        parts.push(album_title);
    }
    parts.extend(artist_names);
    let search_text = parts.join(" ");
    conn.execute(
        "UPDATE library_track SET search_text = ?1 WHERE id = ?2",
        params![search_text, track_id],
    )?;
    Ok(search_text)
}

/// 清理孤立专辑与歌手
pub fn cleanup_orphans(conn: &Connection, album_ids: &[i64], artist_ids: &[i64]) {
    for &aid in album_ids {
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_track WHERE album_id = ?1",
                params![aid],
                |r| r.get(0),
            )
            .unwrap_or(1);
        if count == 0 {
            let _ = conn.execute("DELETE FROM library_album WHERE id = ?1", params![aid]);
        }
    }
    for &art_id in artist_ids {
        let c1: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_track WHERE artist_id = ?1",
                params![art_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        let c2: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_track_artists WHERE artist_id = ?1",
                params![art_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        let c3: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_album WHERE artist_id = ?1",
                params![art_id],
                |r| r.get(0),
            )
            .unwrap_or(1);
        if c1 == 0 && c2 == 0 && c3 == 0 {
            let _ = conn.execute("DELETE FROM library_artist WHERE id = ?1", params![art_id]);
        }
    }
}
