use crate::audio_tags::{
    encode_cover_jpeg, mp4_needs_remux, parse_artists, read_audio_metadata, remux_audio_file,
    SUPPORTED_EXTENSIONS,
};
use crate::db::{
    build_search_text, cleanup_orphans, get_music_path, get_or_create_album, get_or_create_artist,
    now_iso, now_str, set_track_artists,
};
use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use chrono::{Local, NaiveDateTime};
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use walkdir::WalkDir;

#[derive(Deserialize, Default)]
pub struct RunScanBody {
    pub force_reextract_cover: Option<bool>,
}

/// POST /api/scanner/run/ （兼容空 body / 无 Content-Type 头）
pub async fn run_scan(
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Response {
    let parsed: RunScanBody = if body.is_empty() {
        RunScanBody::default()
    } else {
        serde_json::from_slice(&body).unwrap_or_default()
    };
    let force = parsed.force_reextract_cover.unwrap_or(false);

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };

    // 检查是否已有进行中的任务
    let active: Option<i64> = conn
        .query_row(
            "SELECT id FROM scanner_scantask WHERE status IN ('pending', 'running') LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    if let Some(tid) = active {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "message": "当前已有扫描任务正在进行中，请勿重复点击！",
                "task_id": tid
            })),
        )
            .into_response();
    }

    let Some(music_path) = get_music_path(&conn) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "请先在系统配置中设置音乐文件路径" })),
        )
            .into_response();
    };

    let now = now_str();
    if let Err(e) = conn.execute(
        "INSERT INTO scanner_scantask (status, target_path, total_files, processed_files, added_count, updated_count, deleted_count, current_file, error_message, result_summary, created_at, updated_at)
         VALUES ('pending', ?1, 0, 0, 0, 0, 0, '', '', NULL, ?2, ?2)",
        params![music_path, now],
    ) {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": e.to_string()}))).into_response();
    }
    let task_id = conn.last_insert_rowid();

    spawn_scan_task(state.clone(), music_path, task_id, force);

    (
        StatusCode::ACCEPTED,
        Json(json!({
            "message": "扫描任务已在后台启动",
            "task_id": task_id,
            "force_reextract_cover": force
        })),
    )
        .into_response()
}

pub fn spawn_scan_task(state: AppState, directory_path: String, task_id: i64, force_reextract_cover: bool) {
    tokio::task::spawn_blocking(move || {
        scan_local_directory(&state, &directory_path, task_id, force_reextract_cover);
    });
}

fn normalize_path_str(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    #[cfg(windows)]
    {
        s.replace('/', "\\").trim_end_matches('\\').to_string()
    }
    #[cfg(not(windows))]
    {
        let trimmed = s.trim_end_matches('/');
        if trimmed.is_empty() { "/".to_string() } else { trimmed.to_string() }
    }
}

fn scan_local_directory(
    state: &AppState,
    directory_path: &str,
    task_id: i64,
    force_reextract_cover: bool,
) {
    let Ok(conn) = state.db.get() else {
        return;
    };

    let root_path = PathBuf::from(directory_path);
    if !root_path.exists() {
        let _ = conn.execute(
            "UPDATE scanner_scantask SET status = 'error', error_message = ?1, updated_at = ?2 WHERE id = ?3",
            params![format!("目录 {} 不存在", directory_path), now_str(), task_id],
        );
        return;
    }

    let _ = conn.execute(
        "UPDATE scanner_scantask SET status = 'running', updated_at = ?1 WHERE id = ?2",
        params![now_str(), task_id],
    );

    let norm_root = normalize_path_str(&root_path);

    // 1. 收集所有合法音频文件（跳过以 '.' 开头的隐藏目录如 .trash / .upload_temp）
    let mut valid_files: Vec<String> = Vec::new();
    for entry in WalkDir::new(&root_path)
        .into_iter()
        .filter_entry(|e| {
            if e.depth() == 0 {
                return true;
            }
            if e.file_type().is_dir() {
                if let Some(name) = e.file_name().to_str() {
                    return !name.starts_with('.');
                }
            }
            true
        })
        .flatten()
    {
        if entry.file_type().is_file() {
            let ext = entry
                .path()
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();
            if SUPPORTED_EXTENSIONS.contains(&ext.as_str()) {
                valid_files.push(normalize_path_str(entry.path()));
            }
        }
    }

    // 2. 判断增量扫描还是全量扫描
    let config_path = get_music_path(&conn).map(|p| normalize_path_str(Path::new(&p)));
    let first_track_path: Option<String> = conn
        .query_row("SELECT file_path FROM library_track LIMIT 1", [], |r| r.get(0))
        .optional()
        .ok()
        .flatten();
    let has_tracks = first_track_path.is_some();
    let db_track_in_dir = first_track_path
        .as_deref()
        .map(|p| normalize_path_str(Path::new(p)).starts_with(&norm_root))
        .unwrap_or(false);

    let is_path_changed = config_path.as_deref() != Some(norm_root.as_str()) || (has_tracks && !db_track_in_dir);
    let deleted_count: i64;

    if is_path_changed || force_reextract_cover {
        // 全量扫描：清理旧封面与旧记录
        if let Ok(mut stmt) = conn.prepare("SELECT cover_thumbnail FROM library_track WHERE cover_thumbnail IS NOT NULL AND cover_thumbnail != ''") {
            if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
                for rel in rows.flatten() {
                    let _ = fs::remove_file(state.config.media_dir.join(rel));
                }
            }
        }
        let trash_covers = state.config.media_dir.join("covers").join("tracks").join(".trash");
        if trash_covers.exists() {
            let _ = fs::remove_dir_all(&trash_covers);
        }

        deleted_count = conn
            .query_row("SELECT COUNT(*) FROM library_track", [], |r| r.get(0))
            .unwrap_or(0);
        let _ = conn.execute("DELETE FROM library_playlist_tracks", []);
        let _ = conn.execute("DELETE FROM library_track_artists", []);
        let _ = conn.execute("DELETE FROM library_track", []);
        let _ = conn.execute("DELETE FROM library_album", []);
        let _ = conn.execute("DELETE FROM library_artist", []);

        let _ = conn.execute(
            "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
             VALUES ('music_path', ?1, '音乐文件路径', ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![directory_path, now_str()],
        );
    } else {
        // 增量扫描：清理磁盘已不存在的幽灵歌曲
        let valid_set: HashSet<&str> = valid_files.iter().map(|s| s.as_str()).collect();
        let mut ghosts: Vec<(i64, Option<String>, i64, i64)> = Vec::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, file_path, cover_thumbnail, artist_id, album_id FROM library_track") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            }) {
                for (id, fp, cov, aid, alid) in rows.flatten() {
                    let norm_fp = normalize_path_str(Path::new(&fp));
                    if !valid_set.contains(norm_fp.as_str()) {
                        ghosts.push((id, cov, aid, alid));
                    }
                }
            }
        }
        deleted_count = ghosts.len() as i64;
        for (gid, cov, aid, alid) in ghosts {
            let mut collab: Vec<i64> = conn
                .prepare("SELECT artist_id FROM library_track_artists WHERE track_id = ?1")
                .ok()
                .and_then(|mut s| s.query_map(params![gid], |r| r.get::<_, i64>(0)).ok().map(|rs| rs.flatten().collect()))
                .unwrap_or_default();
            collab.push(aid);
            let _ = conn.execute("DELETE FROM library_track_artists WHERE track_id = ?1", params![gid]);
            let _ = conn.execute("DELETE FROM library_track WHERE id = ?1", params![gid]);
            if let Some(c) = cov {
                if !c.is_empty() {
                    let _ = fs::remove_file(state.config.media_dir.join(c));
                }
            }
            cleanup_orphans(&conn, &[alid], &collab);
        }
    }

    let total_files = valid_files.len() as i64;
    let _ = conn.execute(
        "UPDATE scanner_scantask SET total_files = ?1, deleted_count = ?2, updated_at = ?3 WHERE id = ?4",
        params![total_files, deleted_count, now_str(), task_id],
    );

    let existing_paths: HashSet<String> = if !is_path_changed && !force_reextract_cover {
        conn.prepare("SELECT file_path FROM library_track")
            .ok()
            .and_then(|mut s| {
                s.query_map([], |r| r.get::<_, String>(0))
                    .ok()
                    .map(|rows| rows.flatten().map(|p| normalize_path_str(Path::new(&p))).collect())
            })
            .unwrap_or_default()
    } else {
        HashSet::new()
    };

    let mut added_count: i64 = 0;
    let mut updated_count: i64 = 0;

    for (idx, file_path) in valid_files.iter().enumerate() {
        if idx % 5 == 0 || idx + 1 == valid_files.len() {
            let _ = conn.execute(
                "UPDATE scanner_scantask SET processed_files = ?1, current_file = ?2, updated_at = ?3 WHERE id = ?4",
                params![(idx + 1) as i64, file_path, now_str(), task_id],
            );
        }

        if !is_path_changed && !force_reextract_cover && existing_paths.contains(file_path) {
            continue;
        }

        let p = Path::new(file_path);
        // 检测 moov 在尾部 / fragmented MP4 并自动 remux
        if mp4_needs_remux(p) {
            remux_audio_file(p, &state.config.ffmpeg_bin);
        }

        let Ok(meta) = read_audio_metadata(p) else {
            tracing::warn!("[scanner] 解析失败: {}", file_path);
            continue;
        };

        let Ok(primary_artist_id) = get_or_create_artist(&conn, &meta.artist) else {
            continue;
        };
        let Ok(album_id) = get_or_create_album(&conn, &meta.album, primary_artist_id) else {
            continue;
        };

        let existing_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM library_track WHERE file_path = ?1",
                params![file_path],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();

        let track_id = if let Some(tid) = existing_id {
            let _ = conn.execute(
                "UPDATE library_track SET title = ?1, artist_id = ?2, album_id = ?3, lyrics = ?4, duration = ?5, format = ?6 WHERE id = ?7",
                params![meta.title, primary_artist_id, album_id, meta.lyrics, meta.duration, meta.format, tid],
            );
            updated_count += 1;
            tid
        } else {
            if conn
                .execute(
                    "INSERT INTO library_track (title, file_path, lyrics, cover_thumbnail, duration, format, added_at, album_id, artist_id, search_text)
                     VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7, ?8, '')",
                    params![meta.title, file_path, meta.lyrics, meta.duration, meta.format, now_iso(), album_id, primary_artist_id],
                )
                .is_err()
            {
                continue;
            }
            added_count += 1;
            conn.last_insert_rowid()
        };

        let artist_names = parse_artists(&meta.artist);
        let artist_ids: Vec<i64> = artist_names
            .iter()
            .filter_map(|n| get_or_create_artist(&conn, n).ok())
            .collect();
        let _ = set_track_artists(&conn, track_id, &artist_ids);
        let _ = build_search_text(&conn, track_id);

        // 提取内嵌封面
        if let Some(raw_cover) = meta.cover_bytes {
            if let Ok(jpeg) = encode_cover_jpeg(&raw_cover, None, false) {
                let covers_dir = state.config.media_dir.join("covers").join("tracks");
                let _ = fs::create_dir_all(&covers_dir);
                let rel = format!("covers/tracks/track_{}_thumb.jpg", track_id);
                if fs::write(state.config.media_dir.join(&rel), &jpeg).is_ok() {
                    let _ = conn.execute(
                        "UPDATE library_track SET cover_thumbnail = ?1 WHERE id = ?2",
                        params![rel, track_id],
                    );
                }
            }
        }
    }

    let _ = conn.execute(
        "UPDATE scanner_scantask
         SET status = 'completed', processed_files = ?1, added_count = ?2, updated_count = ?3, current_file = '扫描完成', updated_at = ?4
         WHERE id = ?5",
        params![total_files, added_count, updated_count, now_str(), task_id],
    );
}

#[derive(Deserialize)]
pub struct TaskQuery {
    pub task_id: Option<i64>,
}

/// GET /api/scanner/status/
pub async fn scan_status(
    State(state): State<AppState>,
    Query(q): Query<TaskQuery>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };

    let row = if let Some(tid) = q.task_id {
        conn.query_row(
            "SELECT id, status, total_files, processed_files, current_file, added_count, updated_count, deleted_count, error_message, result_summary
             FROM scanner_scantask WHERE id = ?1",
            params![tid],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        )
        .optional()
    } else {
        conn.query_row(
            "SELECT id, status, total_files, processed_files, current_file, added_count, updated_count, deleted_count, error_message, result_summary
             FROM scanner_scantask ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, Option<String>>(8)?,
                    r.get::<_, Option<String>>(9)?,
                ))
            },
        )
        .optional()
    };

    let Ok(Some((id, status, total, processed, cur_file, added, updated, deleted, err_msg, summary))) = row else {
        return (StatusCode::NOT_FOUND, Json(json!({ "message": "暂无扫描任务记录" }))).into_response();
    };

    let progress = if total > 0 {
        ((processed * 100) / total).min(100)
    } else {
        0
    };
    let parsed_summary: Value = summary
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or(Value::Null);

    Json(json!({
        "task_id": id,
        "status": status,
        "progress": progress,
        "total_files": total,
        "processed_files": processed,
        "current_file": cur_file.unwrap_or_default(),
        "added_count": added,
        "updated_count": updated,
        "deleted_count": deleted,
        "error_message": err_msg.unwrap_or_default(),
        "result_summary": parsed_summary
    }))
    .into_response()
}

/// GET /api/scanner/config/
pub async fn get_config(State(state): State<AppState>) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let mut map = serde_json::Map::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT key, value, description, updated_at FROM scanner_systemconfig
         WHERE key NOT IN ('api_token', 'netease_cookie', 'setup_completed')",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) {
            for (k, v, d, u) in rows.flatten() {
                map.insert(
                    k,
                    json!({
                        "value": v,
                        "description": d.unwrap_or_default(),
                        "updated_at": u.replacen(' ', "T", 1)
                    }),
                );
            }
        }
    }
    Json(Value::Object(map)).into_response()
}

#[derive(Deserialize)]
pub struct PutConfigBody {
    pub key: Option<String>,
    pub value: Option<String>,
    pub description: Option<String>,
}

/// PUT /api/scanner/config/
pub async fn put_config(
    State(state): State<AppState>,
    Json(body): Json<PutConfigBody>,
) -> Response {
    let Some(key) = body.key.filter(|k| !k.trim().is_empty()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "message": "key 和 value 不能为空" }))).into_response();
    };
    if matches!(key.as_str(), "api_token" | "setup_completed") {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "该系统配置项不支持通过此接口修改" })),
        )
            .into_response();
    }
    let Some(value) = body.value else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "message": "key 和 value 不能为空" }))).into_response();
    };
    let description = body.description.unwrap_or_default();

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };

    let existed: bool = conn
        .query_row(
            "SELECT 1 FROM scanner_systemconfig WHERE key = ?1",
            params![key],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false);

    let _ = conn.execute(
        "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, description = excluded.description, updated_at = excluded.updated_at",
        params![key, value, description, now_str()],
    );

    Json(json!({
        "message": if existed { "配置更新成功" } else { "配置创建成功" },
        "key": key,
        "value": value,
        "description": description
    }))
    .into_response()
}

fn is_trash_path(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == ".trash")
}

fn collect_trash_files(music_path: &str) -> Vec<Value> {
    static TS_RE: OnceLock<Regex> = OnceLock::new();
    let ts_re = TS_RE.get_or_init(|| Regex::new(r"_(\d{8}_\d{6})(?:_[0-9a-fA-F]{6})?$").unwrap());

    let mut files = Vec::new();
    for entry in WalkDir::new(music_path).into_iter().flatten() {
        if !entry.file_type().is_file() {
            continue;
        }
        let p = entry.path();
        if !is_trash_path(p) {
            continue;
        }
        let filename = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_string();
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        let deleted_time = ts_re
            .captures(stem)
            .and_then(|c| c.get(1))
            .and_then(|m| NaiveDateTime::parse_from_str(m.as_str(), "%Y%m%d_%H%M%S").ok())
            .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string());

        let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let parent = p.parent().unwrap_or(Path::new(""));
        let original_dir = if parent.file_name().and_then(|s| s.to_str()) == Some(".trash") {
            parent.parent().unwrap_or(parent)
        } else {
            parent
        };

        files.push(json!({
            "filename": filename,
            "trash_path": normalize_path_str(p),
            "original_dir": normalize_path_str(original_dir),
            "file_size": file_size,
            "deleted_time": deleted_time
        }));
    }
    files
}

/// GET /api/scanner/trash/
pub async fn get_trash(State(state): State<AppState>) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let files = get_music_path(&conn)
        .map(|mp| collect_trash_files(&mp))
        .unwrap_or_default();
    let maintenance = crate::routes::backup::load_maintenance_config(&conn);
    Json(json!({
        "count": files.len(),
        "files": files,
        "retention_days": maintenance.trash_retention_days,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct RestoreTrashBody {
    pub paths: Option<Vec<String>>,
    pub restore_all: Option<bool>,
}

/// POST /api/scanner/trash/
pub async fn restore_trash(
    State(state): State<AppState>,
    Json(body): Json<RestoreTrashBody>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let restore_all = body.restore_all.unwrap_or(false);
    let mut paths = body.paths.unwrap_or_default();
    if paths.is_empty() && !restore_all {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "请提供 paths 列表或设置 restore_all 为 true" })),
        )
            .into_response();
    }
    if restore_all {
        if let Some(mp) = get_music_path(&conn) {
            paths = collect_trash_files(&mp)
                .into_iter()
                .filter_map(|v| v.get("trash_path").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .collect();
        }
    }

    static CLEAN_RE: OnceLock<Regex> = OnceLock::new();
    let clean_re = CLEAN_RE.get_or_init(|| Regex::new(r"_\d{8}_\d{6}(?:_[0-9a-fA-F]{6})?$").unwrap());

    let mut restored = 0usize;
    let mut failed = Vec::new();
    let mut dirs_to_check = HashSet::new();

    for tp in &paths {
        let p = Path::new(tp);
        if !is_trash_path(p) {
            failed.push(json!({"path": tp, "reason": "Invalid trash path"}));
            continue;
        }
        if !p.is_file() {
            failed.push(json!({"path": tp, "reason": "File not found"}));
            continue;
        }
        let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let ext = p.extension().and_then(|s| s.to_str()).map(|s| format!(".{}", s)).unwrap_or_default();
        let clean_stem = clean_re.replace(stem, "");
        let trash_dir = p.parent().unwrap_or(Path::new(""));
        let orig_dir = if trash_dir.file_name().and_then(|s| s.to_str()) == Some(".trash") {
            trash_dir.parent().unwrap_or(trash_dir)
        } else {
            trash_dir
        };
        let mut dest = orig_dir.join(format!("{}{}", clean_stem, ext));
        if dest.exists() {
            let ts = Local::now().format("%Y%m%d_%H%M%S");
            dest = orig_dir.join(format!("{}_{}{}", clean_stem, ts, ext));
        }

        match fs::rename(p, &dest) {
            Ok(_) => {
                restored += 1;
                dirs_to_check.insert(trash_dir.to_path_buf());
            }
            Err(e) => failed.push(json!({"path": tp, "reason": e.to_string()})),
        }
    }

    for d in dirs_to_check {
        if fs::read_dir(&d).map(|mut r| r.next().is_none()).unwrap_or(false) {
            let _ = fs::remove_dir(&d);
        }
    }

    if restored > 0 {
        let mut scan_triggered = false;
        let mut scan_task_id: Option<i64> = None;
        if let Some(mp) = get_music_path(&conn) {
            let active: Option<i64> = conn
                .query_row(
                    "SELECT id FROM scanner_scantask WHERE status IN ('pending', 'running') LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()
                .ok()
                .flatten();
            if let Some(aid) = active {
                scan_task_id = Some(aid);
            } else {
                let now = now_str();
                if conn
                    .execute(
                        "INSERT INTO scanner_scantask (status, target_path, total_files, processed_files, added_count, updated_count, deleted_count, current_file, error_message, result_summary, created_at, updated_at)
                         VALUES ('pending', ?1, 0, 0, 0, 0, 0, '', '', NULL, ?2, ?2)",
                        params![mp, now],
                    )
                    .is_ok()
                {
                    let tid = conn.last_insert_rowid();
                    spawn_scan_task(state.clone(), mp, tid, false);
                    scan_task_id = Some(tid);
                    scan_triggered = true;
                }
            }
        }
        return Json(json!({
            "message": format!("成功恢复 {} 个文件，扫描任务已自动触发", restored),
            "restored": restored,
            "failed": failed,
            "scan_triggered": scan_triggered,
            "scan_task_id": scan_task_id
        }))
        .into_response();
    }

    Json(json!({
        "message": format!("成功恢复 {} 个文件", restored),
        "restored": restored,
        "failed": failed
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct DeleteTrashBody {
    pub paths: Option<Vec<String>>,
    pub delete_all: Option<bool>,
}

/// DELETE /api/scanner/trash/
pub async fn delete_trash(
    State(state): State<AppState>,
    Json(body): Json<DeleteTrashBody>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let delete_all = body.delete_all.unwrap_or(false);
    let mut paths = body.paths.unwrap_or_default();
    if paths.is_empty() && !delete_all {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "请提供 paths 列表或设置 delete_all 为 true" })),
        )
            .into_response();
    }
    if delete_all {
        if let Some(mp) = get_music_path(&conn) {
            paths = collect_trash_files(&mp)
                .into_iter()
                .filter_map(|v| v.get("trash_path").and_then(|x| x.as_str()).map(|s| s.to_string()))
                .collect();
        }
    }

    let mut deleted = 0usize;
    let mut failed = Vec::new();
    let mut dirs_to_check = HashSet::new();

    for tp in &paths {
        let p = Path::new(tp);
        if !is_trash_path(p) {
            failed.push(json!({"path": tp, "reason": "Invalid trash path"}));
            continue;
        }
        if !p.is_file() {
            failed.push(json!({"path": tp, "reason": "File not found"}));
            continue;
        }
        match fs::remove_file(p) {
            Ok(_) => {
                deleted += 1;
                if let Some(parent) = p.parent() {
                    dirs_to_check.insert(parent.to_path_buf());
                }
            }
            Err(e) => failed.push(json!({"path": tp, "reason": e.to_string()})),
        }
    }

    for d in dirs_to_check {
        if fs::read_dir(&d).map(|mut r| r.next().is_none()).unwrap_or(false) {
            let _ = fs::remove_dir(&d);
        }
    }

    Json(json!({
        "message": format!("成功删除 {} 个文件", deleted),
        "deleted": deleted,
        "failed": failed
    }))
    .into_response()
}
