use crate::db::{get_music_path, now_str};
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Local, NaiveDateTime, TimeZone};
use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs;
use std::path::{Path as StdPath, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::io::ReaderStream;
use walkdir::WalkDir;

pub const KEY_BACKUP_AUTO: &str = "backup_auto_enabled";
pub const KEY_BACKUP_KEEP: &str = "backup_keep_count";
pub const KEY_TRASH_DAYS: &str = "trash_retention_days";

const DEFAULT_KEEP_COUNT: usize = 7;
const DEFAULT_TRASH_DAYS: u64 = 30;

#[derive(Debug, Clone, Serialize)]
pub struct BackupFileInfo {
    pub filename: String,
    pub size: u64,
    pub created_at: String,
    #[serde(skip_serializing)]
    pub modified_secs: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MaintenanceConfig {
    pub auto_enabled: bool,
    pub keep_count: usize,
    pub trash_retention_days: u64,
}

fn read_cfg_str(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM scanner_systemconfig WHERE key = ?1",
        params![key],
        |r| r.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

fn write_cfg_str(conn: &Connection, key: &str, value: &str, desc: &str) {
    let _ = conn.execute(
        "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, desc, now_str()],
    );
}

pub fn load_maintenance_config(conn: &Connection) -> MaintenanceConfig {
    let auto_enabled = read_cfg_str(conn, KEY_BACKUP_AUTO)
        .map(|v| v.trim() != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(true);
    let keep_count = read_cfg_str(conn, KEY_BACKUP_KEEP)
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(DEFAULT_KEEP_COUNT)
        .clamp(1, 60);
    let trash_retention_days = read_cfg_str(conn, KEY_TRASH_DAYS)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(DEFAULT_TRASH_DAYS)
        .min(365);

    MaintenanceConfig {
        auto_enabled,
        keep_count,
        trash_retention_days,
    }
}

pub fn backup_dir(state: &AppState) -> PathBuf {
    state.config.media_dir.join("backups")
}

fn is_safe_backup_filename(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.ends_with(".sqlite3")
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub fn list_backup_files(dir: &StdPath) -> Vec<BackupFileInfo> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    let mut items = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !is_safe_backup_filename(fname) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let modified_secs = modified
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let dt: DateTime<Local> = modified.into();
        items.push(BackupFileInfo {
            filename: fname.to_string(),
            size: meta.len(),
            created_at: dt.format("%Y-%m-%dT%H:%M:%S").to_string(),
            modified_secs,
        });
    }
    items.sort_by(|a, b| b.modified_secs.cmp(&a.modified_secs).then_with(|| b.filename.cmp(&a.filename)));
    items
}

pub fn prune_old_backups(dir: &StdPath, keep_count: usize) -> usize {
    let keep = keep_count.max(1);
    let list = list_backup_files(dir);
    let mut deleted = 0;
    if list.len() > keep {
        for item in &list[keep..] {
            if fs::remove_file(dir.join(&item.filename)).is_ok() {
                deleted += 1;
            }
        }
    }
    deleted
}

/// 使用 SQLite 原生 VACUUM INTO 在 WAL 模式下执行原子热备份（不阻塞读写、自动整理碎片）
pub fn perform_hot_backup_sync(state: &AppState) -> Result<BackupFileInfo, String> {
    let dir = backup_dir(state);
    fs::create_dir_all(&dir).map_err(|e| format!("创建备份目录失败: {}", e))?;

    let ts = Local::now().format("%Y%m%d_%H%M%S");
    let mut filename = format!("nasmusic_{}.sqlite3", ts);
    if dir.join(&filename).exists() {
        let uid = &uuid::Uuid::new_v4().simple().to_string()[..4];
        filename = format!("nasmusic_{}_{}.sqlite3", ts, uid);
    }

    let tmp_path = dir.join(format!("{}.tmp", filename));
    let final_path = dir.join(&filename);
    if tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }

    let conn = state.db.get().map_err(|e| format!("获取数据库连接失败: {}", e))?;
    let cfg = load_maintenance_config(&conn);
    let tmp_str = tmp_path.to_string_lossy().to_string();

    if let Err(e) = conn.execute("VACUUM INTO ?1", params![tmp_str]) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("SQLite 热备失败: {}", e));
    }

    if let Err(e) = fs::rename(&tmp_path, &final_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("落盘备份文件失败: {}", e));
    }

    let size = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
    let now_secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let pruned = prune_old_backups(&dir, cfg.keep_count);
    if pruned > 0 {
        tracing::info!("[Backup] 已清理 {} 份过期旧备份（保留最近 {} 份）", pruned, cfg.keep_count);
    }

    Ok(BackupFileInfo {
        filename,
        size,
        created_at: Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
        modified_secs: now_secs,
    })
}

fn trash_file_deleted_time(path: &StdPath, meta: &fs::Metadata) -> SystemTime {
    static TS_RE: OnceLock<Regex> = OnceLock::new();
    let ts_re = TS_RE.get_or_init(|| Regex::new(r"_(\d{8}_\d{6})(?:_[0-9a-fA-F]{6})?$").unwrap());

    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        if let Some(dt) = ts_re
            .captures(stem)
            .and_then(|c| c.get(1))
            .and_then(|m| NaiveDateTime::parse_from_str(m.as_str(), "%Y%m%d_%H%M%S").ok())
            .and_then(|naive| Local.from_local_datetime(&naive).single())
        {
            return SystemTime::from(dt);
        }
    }

    let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let ctime_secs = meta.ctime();
        if ctime_secs > 0 {
            let ctime = UNIX_EPOCH + Duration::from_secs(ctime_secs as u64);
            return if ctime > mtime { ctime } else { mtime };
        }
    }
    mtime
}

/// 清理回收站中超过保留天数的过期文件（兼容根目录 .trash 及子目录 .trash）
pub fn cleanup_expired_trash_sync(state: &AppState) -> usize {
    let Ok(conn) = state.db.get() else {
        return 0;
    };
    let cfg = load_maintenance_config(&conn);
    if cfg.trash_retention_days == 0 {
        return 0;
    }
    let Some(music_path) = get_music_path(&conn) else {
        return 0;
    };
    let root = PathBuf::from(&music_path);
    if !root.is_dir() {
        return 0;
    }

    let cutoff = SystemTime::now()
        .checked_sub(Duration::from_secs(cfg.trash_retention_days * 86400))
        .unwrap_or(UNIX_EPOCH);

    let mut removed_files = 0usize;
    let mut subdirs: Vec<PathBuf> = Vec::new();

    for entry in WalkDir::new(&root).into_iter().flatten() {
        let p = entry.path();
        if !p.components().any(|c| c.as_os_str() == ".trash") {
            continue;
        }
        if entry.file_type().is_file() {
            if let Ok(meta) = entry.metadata() {
                let deleted_at = trash_file_deleted_time(p, &meta);
                if deleted_at < cutoff && fs::remove_file(p).is_ok() {
                    removed_files += 1;
                }
            }
        } else if entry.file_type().is_dir()
            && p.file_name().and_then(|s| s.to_str()) != Some(".trash")
        {
            subdirs.push(p.to_path_buf());
        }
    }

    // 自底向上清理 .trash 内空子目录（保留 .trash 自身）
    subdirs.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    for d in subdirs {
        let _ = fs::remove_dir(&d);
    }

    if removed_files > 0 {
        tracing::info!(
            "[Trash] 已自动清理 {} 个超过 {} 天的回收站文件",
            removed_files,
            cfg.trash_retention_days
        );
    }
    removed_files
}

fn maybe_run_scheduled_maintenance(state: &AppState, min_interval_secs: u64) {
    let cfg = match state.db.get() {
        Ok(conn) => load_maintenance_config(&conn),
        Err(_) => return,
    };

    if cfg.auto_enabled {
        let dir = backup_dir(state);
        let existing = list_backup_files(&dir);
        let now_secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let need_backup = existing
            .first()
            .map(|latest| now_secs.saturating_sub(latest.modified_secs) >= min_interval_secs)
            .unwrap_or(true);

        if need_backup {
            match perform_hot_backup_sync(state) {
                Ok(info) => {
                    tracing::info!(
                        "[Backup] 自动热备完成: {} ({:.1} KB)",
                        info.filename,
                        info.size as f64 / 1024.0
                    );
                }
                Err(e) => {
                    tracing::warn!("[Backup] 自动热备失败: {}", e);
                }
            }
        }
    }

    let _ = cleanup_expired_trash_sync(state);
}

/// 后台维护定时任务：启动 30s 后检查首日热备与回收站清理，随后每 6 小时轮询一次
pub fn spawn_maintenance_task(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let st = state.clone();
        let _ = tokio::task::spawn_blocking(move || {
            maybe_run_scheduled_maintenance(&st, 20 * 3600);
        })
        .await;

        let mut interval = tokio::time::interval(Duration::from_secs(6 * 3600));
        interval.tick().await; // 跳过首次立即触发
        loop {
            interval.tick().await;
            let st = state.clone();
            let _ = tokio::task::spawn_blocking(move || {
                maybe_run_scheduled_maintenance(&st, 23 * 3600);
            })
            .await;
        }
    });
}

/// GET /api/system/backups/ （需要令牌）
pub async fn list_backups(State(state): State<AppState>) -> Response {
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "数据库连接失败" })),
        )
            .into_response();
    };
    let cfg = load_maintenance_config(&conn);
    let dir = backup_dir(&state);
    let backups = list_backup_files(&dir);

    Json(json!({
        "auto_enabled": cfg.auto_enabled,
        "keep_count": cfg.keep_count,
        "trash_retention_days": cfg.trash_retention_days,
        "backup_dir": dir.to_string_lossy(),
        "backups": backups,
    }))
    .into_response()
}

/// POST /api/system/backups/ （立即执行一次热备份，需要令牌）
pub async fn create_backup(State(state): State<AppState>) -> Response {
    let st = state.clone();
    let res = tokio::task::spawn_blocking(move || perform_hot_backup_sync(&st)).await;
    match res {
        Ok(Ok(info)) => {
            let backups = list_backup_files(&backup_dir(&state));
            Json(json!({
                "success": true,
                "message": "数据库热备份完成",
                "backup": info,
                "backups": backups,
            }))
            .into_response()
        }
        Ok(Err(msg)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "detail": msg })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "success": false, "detail": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UpdateBackupConfigBody {
    pub auto_enabled: Option<bool>,
    pub keep_count: Option<usize>,
    pub trash_retention_days: Option<u64>,
}

/// PUT /api/system/backups/config/ （更新自动备份与回收站保留策略，需要令牌）
pub async fn update_backup_config(
    State(state): State<AppState>,
    Json(body): Json<UpdateBackupConfigBody>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "数据库连接失败" })),
        )
            .into_response();
    };

    if let Some(enabled) = body.auto_enabled {
        write_cfg_str(
            &conn,
            KEY_BACKUP_AUTO,
            if enabled { "1" } else { "0" },
            "每日自动热备数据库",
        );
    }
    if let Some(keep) = body.keep_count {
        let clamped = keep.clamp(1, 60);
        write_cfg_str(
            &conn,
            KEY_BACKUP_KEEP,
            &clamped.to_string(),
            "数据库备份保留份数",
        );
        let _ = prune_old_backups(&backup_dir(&state), clamped);
    }
    if let Some(days) = body.trash_retention_days {
        let clamped = days.min(365);
        write_cfg_str(
            &conn,
            KEY_TRASH_DAYS,
            &clamped.to_string(),
            "回收站自动清理天数（0为不自动清理）",
        );
        if clamped > 0 {
            let st = state.clone();
            tokio::task::spawn_blocking(move || {
                let _ = cleanup_expired_trash_sync(&st);
            });
        }
    }

    let cfg = load_maintenance_config(&conn);
    let backups = list_backup_files(&backup_dir(&state));
    Json(json!({
        "success": true,
        "auto_enabled": cfg.auto_enabled,
        "keep_count": cfg.keep_count,
        "trash_retention_days": cfg.trash_retention_days,
        "backups": backups,
    }))
    .into_response()
}

/// GET /api/system/backups/{filename}/download/ （需要令牌）
pub async fn download_backup(
    State(state): State<AppState>,
    Path(filename): Path<String>,
) -> Response {
    if !is_safe_backup_filename(&filename) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "非法备份文件名" })),
        )
            .into_response();
    }
    let path = backup_dir(&state).join(&filename);
    let Ok(meta) = fs::metadata(&path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "备份文件不存在" })),
        )
            .into_response();
    };
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "无法打开备份文件" })),
        )
            .into_response();
    };

    let stream = ReaderStream::new(file);
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    if let Ok(v) = HeaderValue::from_str(&meta.len().to_string()) {
        h.insert(header::CONTENT_LENGTH, v);
    }
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{}\"", filename)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    resp
}

/// DELETE /api/system/backups/{filename}/ （需要令牌）
pub async fn delete_backup(
    State(state): State<AppState>,
    Path(filename): Path<String>,
) -> Response {
    if !is_safe_backup_filename(&filename) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "非法备份文件名" })),
        )
            .into_response();
    }
    let path = backup_dir(&state).join(&filename);
    if !path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "备份文件不存在" })),
        )
            .into_response();
    }
    if let Err(e) = fs::remove_file(&path) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("删除备份失败: {}", e) })),
        )
            .into_response();
    }
    Json(json!({ "success": true })).into_response()
}
