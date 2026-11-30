use crate::audio_tags::{
    encode_cover_jpeg, mp4_needs_remux, parse_artists, read_audio_metadata, remux_audio_file,
};
use crate::db::{
    build_search_text, get_music_path, get_or_create_album, get_or_create_artist, now_iso,
    set_track_artists,
};
use crate::state::AppState;
use axum::{
    extract::{Multipart, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const CHUNK_SIZE: usize = 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct UploadMeta {
    filename: String,
    total_chunks: usize,
    file_size: u64,
    file_hash: String,
}

fn get_upload_temp_dir(state: &AppState) -> PathBuf {
    let mp = state
        .db
        .get()
        .ok()
        .and_then(|c| get_music_path(&c));
    let dir = if let Some(p) = mp {
        PathBuf::from(p).join(".upload_temp")
    } else {
        state.config.media_dir.join(".upload_temp")
    };
    let _ = fs::create_dir_all(&dir);
    dir
}

fn sanitize_filename(name: &str) -> String {
    let base = Path::new(name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("upload.bin");
    let cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "upload.bin".to_string()
    } else {
        trimmed.to_string()
    }
}

/// POST /api/upload/init/
pub async fn upload_init(
    State(state): State<AppState>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let mut filename = String::new();
    let mut total_chunks: usize = 1;
    let mut file_size: u64 = 0;
    let mut file_hash = String::new();

    if ct.starts_with("multipart/form-data") {
        let Ok(mut mp) = <Multipart as axum::extract::FromRequest<_>>::from_request(req, &state).await else {
            return (StatusCode::BAD_REQUEST, Json(json!({"error": "invalid multipart"}))).into_response();
        };
        while let Ok(Some(field)) = mp.next_field().await {
            let name = field.name().unwrap_or("").to_string();
            if let Ok(txt) = field.text().await {
                match name.as_str() {
                    "filename" => filename = txt,
                    "total_chunks" => total_chunks = txt.parse().unwrap_or(1),
                    "file_size" => file_size = txt.parse().unwrap_or(0),
                    "file_hash" => file_hash = txt,
                    _ => {}
                }
            }
        }
    } else if let Ok(Json(v)) = <Json<Value> as axum::extract::FromRequest<_>>::from_request(req, &state).await {
        filename = v.get("filename").and_then(|x| x.as_str()).unwrap_or("").to_string();
        total_chunks = v.get("total_chunks").and_then(|x| x.as_u64()).unwrap_or(1) as usize;
        file_size = v.get("file_size").and_then(|x| x.as_u64()).unwrap_or(0);
        file_hash = v.get("file_hash").and_then(|x| x.as_str()).unwrap_or("").to_string();
    }

    if filename.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "filename is required" })),
        )
            .into_response();
    }

    let temp_dir = get_upload_temp_dir(&state);
    // 清理超过 24 小时的过期临时目录
    if let Ok(entries) = fs::read_dir(&temp_dir) {
        let now = SystemTime::now();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                if let Ok(meta) = p.metadata() {
                    if let Ok(mtime) = meta.modified() {
                        if now.duration_since(mtime).unwrap_or(Duration::ZERO) > Duration::from_secs(86400) {
                            let _ = fs::remove_dir_all(&p);
                        }
                    }
                }
            }
        }
    }

    let upload_id = uuid::Uuid::new_v4().to_string();
    let upload_dir = temp_dir.join(&upload_id);
    if let Err(e) = fs::create_dir_all(&upload_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }

    let meta = UploadMeta {
        filename,
        total_chunks,
        file_size,
        file_hash,
    };
    let meta_bytes = serde_json::to_vec(&meta).unwrap_or_default();
    if let Err(e) = fs::write(upload_dir.join("metadata.json"), meta_bytes) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }

    Json(json!({
        "upload_id": upload_id,
        "chunk_size": CHUNK_SIZE
    }))
    .into_response()
}

/// POST /api/upload/upload_chunk/
pub async fn upload_chunk(
    State(state): State<AppState>,
    mut mp: Multipart,
) -> Response {
    let mut upload_id = String::new();
    let mut chunk_index: Option<usize> = None;
    let mut chunk_data: Option<Vec<u8>> = None;

    while let Ok(Some(field)) = mp.next_field().await {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "upload_id" => upload_id = field.text().await.unwrap_or_default(),
            "chunk_index" => chunk_index = field.text().await.ok().and_then(|s| s.parse().ok()),
            "chunk" => {
                if let Ok(b) = field.bytes().await {
                    chunk_data = Some(b.to_vec());
                }
            }
            _ => {}
        }
    }

    let (Some(idx), Some(data)) = (chunk_index, chunk_data) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "upload_id, chunk_index and chunk are required" })),
        )
            .into_response();
    };
    if upload_id.is_empty() || upload_id.contains("..") || upload_id.contains('/') || upload_id.contains('\\') {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "upload_id, chunk_index and chunk are required" })),
        )
            .into_response();
    }

    let upload_dir = get_upload_temp_dir(&state).join(&upload_id);
    if !upload_dir.join("metadata.json").is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "upload not found or expired" })),
        )
            .into_response();
    }

    let chunk_path = upload_dir.join(format!("chunk_{:06}", idx));
    if let Err(e) = tokio::fs::write(&chunk_path, &data).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response();
    }

    let uploaded_chunks = fs::read_dir(&upload_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| {
                    e.file_name()
                        .to_str()
                        .map(|n| n.starts_with("chunk_"))
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);

    Json(json!({
        "upload_id": upload_id,
        "chunk_index": idx,
        "uploaded_chunks": uploaded_chunks
    }))
    .into_response()
}

/// POST /api/upload/complete/
pub async fn upload_complete(
    State(state): State<AppState>,
    headers: HeaderMap,
    req: Request,
) -> Response {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let mut upload_id = String::new();
    if ct.starts_with("multipart/form-data") {
        if let Ok(mut mp) = <Multipart as axum::extract::FromRequest<_>>::from_request(req, &state).await {
            while let Ok(Some(field)) = mp.next_field().await {
                if field.name() == Some("upload_id") {
                    upload_id = field.text().await.unwrap_or_default();
                }
            }
        }
    } else if let Ok(Json(v)) = <Json<Value> as axum::extract::FromRequest<_>>::from_request(req, &state).await {
        upload_id = v.get("upload_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
    }

    if upload_id.is_empty() || upload_id.contains("..") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "upload_id is required" })),
        )
            .into_response();
    }

    let temp_dir = get_upload_temp_dir(&state);
    let upload_dir = temp_dir.join(&upload_id);
    let meta_path = upload_dir.join("metadata.json");
    if !meta_path.is_file() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "upload not found or expired" })),
        )
            .into_response();
    }

    let state_clone = state.clone();
    let res = tokio::task::spawn_blocking(move || -> Result<Value, (StatusCode, Value)> {
        let meta_str = fs::read_to_string(&meta_path)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;
        let meta: UploadMeta = serde_json::from_str(&meta_str)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;

        let uploaded_chunks = fs::read_dir(&upload_dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_name().to_str().map(|n| n.starts_with("chunk_")).unwrap_or(false))
                    .count()
            })
            .unwrap_or(0);

        if uploaded_chunks != meta.total_chunks {
            return Err((
                StatusCode::BAD_REQUEST,
                json!({
                    "error": format!("missing chunks, expected {}, got {}", meta.total_chunks, uploaded_chunks),
                    "uploaded_chunks": uploaded_chunks
                }),
            ));
        }

        let conn = state_clone
            .db
            .get()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;
        let music_dir = get_music_path(&conn)
            .map(PathBuf::from)
            .unwrap_or_else(|| state_clone.config.media_dir.clone());
        let _ = fs::create_dir_all(&music_dir);

        let mut safe_name = sanitize_filename(&meta.filename);
        let mut dest_path = music_dir.join(&safe_name);
        let mut counter = 1usize;
        let orig_stem = Path::new(&safe_name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("file")
            .to_string();
        let orig_ext = Path::new(&safe_name)
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| format!(".{}", s))
            .unwrap_or_default();
        while dest_path.exists() {
            safe_name = format!("{}_{}{}", orig_stem, counter, orig_ext);
            dest_path = music_dir.join(&safe_name);
            counter += 1;
        }

        // 合并分片
        {
            let mut out = File::create(&dest_path)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": format!("failed to merge chunks: {}", e)})))?;
            let mut buf = vec![0u8; 64 * 1024];
            for i in 0..meta.total_chunks {
                let cp = upload_dir.join(format!("chunk_{:06}", i));
                let mut cf = File::open(&cp).map_err(|e| {
                    let _ = fs::remove_file(&dest_path);
                    (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": format!("failed to merge chunks: {}", e)}))
                })?;
                loop {
                    let n = cf.read(&mut buf).map_err(|e| {
                        let _ = fs::remove_file(&dest_path);
                        (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": format!("failed to merge chunks: {}", e)}))
                    })?;
                    if n == 0 {
                        break;
                    }
                    out.write_all(&buf[..n]).map_err(|e| {
                        let _ = fs::remove_file(&dest_path);
                        (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": format!("failed to merge chunks: {}", e)}))
                    })?;
                }
            }
        }
        let _ = fs::remove_dir_all(&upload_dir);

        // 若是 moov 在尾部的 MP4，顺手 remux
        if mp4_needs_remux(&dest_path) {
            remux_audio_file(&dest_path, &state_clone.config.ffmpeg_bin);
        }

        // 读取音频元数据并入库
        let audio_meta = match read_audio_metadata(&dest_path) {
            Ok(m) => m,
            Err(e) => {
                let _ = fs::remove_file(&dest_path);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "error": format!("failed to process file: {}", e) }),
                ));
            }
        };

        let primary_artist_id = get_or_create_artist(&conn, &audio_meta.artist)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;
        let album_id = get_or_create_album(&conn, &audio_meta.album, primary_artist_id)
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;

        let dest_str = dest_path.to_string_lossy().to_string();
        conn.execute(
            "INSERT INTO library_track (title, file_path, lyrics, cover_thumbnail, duration, format, added_at, album_id, artist_id, search_text)
             VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, ?7, ?8, '')",
            params![
                audio_meta.title,
                dest_str,
                audio_meta.lyrics,
                audio_meta.duration,
                audio_meta.format,
                now_iso(),
                album_id,
                primary_artist_id,
            ],
        )
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"error": e.to_string()})))?;
        let track_id = conn.last_insert_rowid();

        let artist_names = parse_artists(&audio_meta.artist);
        let artist_ids: Vec<i64> = artist_names
            .iter()
            .filter_map(|n| get_or_create_artist(&conn, n).ok())
            .collect();
        let _ = set_track_artists(&conn, track_id, &artist_ids);
        let _ = build_search_text(&conn, track_id);

        if let Some(raw_cover) = audio_meta.cover_bytes {
            if let Ok(jpeg) = encode_cover_jpeg(&raw_cover, None, false) {
                let covers_dir = state_clone.config.media_dir.join("covers").join("tracks");
                let _ = fs::create_dir_all(&covers_dir);
                let rel = format!("covers/tracks/track_{}_thumb.jpg", track_id);
                if fs::write(state_clone.config.media_dir.join(&rel), &jpeg).is_ok() {
                    let _ = conn.execute(
                        "UPDATE library_track SET cover_thumbnail = ?1 WHERE id = ?2",
                        params![rel, track_id],
                    );
                }
            }
        }

        Ok(json!({
            "success": true,
            "track_id": track_id,
            "title": audio_meta.title,
            "file_path": dest_str
        }))
    })
    .await;

    match res {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err((code, v))) => (code, Json(v)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct UploadIdQuery {
    pub upload_id: Option<String>,
}

/// DELETE /api/upload/cancel/?upload_id=...
pub async fn upload_cancel(
    State(state): State<AppState>,
    Query(q): Query<UploadIdQuery>,
) -> Response {
    let Some(upload_id) = q.upload_id.filter(|s| !s.is_empty() && !s.contains("..")) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "upload_id is required" })),
        )
            .into_response();
    };
    let upload_dir = get_upload_temp_dir(&state).join(&upload_id);
    if !upload_dir.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "upload not found" })),
        )
            .into_response();
    }
    let _ = fs::remove_dir_all(&upload_dir);
    Json(json!({ "success": true })).into_response()
}

/// GET /api/upload/status/?upload_id=...
pub async fn upload_status(
    State(state): State<AppState>,
    Query(q): Query<UploadIdQuery>,
) -> Response {
    let Some(upload_id) = q.upload_id.filter(|s| !s.is_empty() && !s.contains("..")) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "upload_id is required" })),
        )
            .into_response();
    };
    let upload_dir = get_upload_temp_dir(&state).join(&upload_id);
    let meta_path = upload_dir.join("metadata.json");
    let Ok(meta_str) = fs::read_to_string(&meta_path) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "upload not found" })),
        )
            .into_response();
    };
    let Ok(meta) = serde_json::from_str::<UploadMeta>(&meta_str) else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "corrupted metadata" })),
        )
            .into_response();
    };
    let uploaded_chunks = fs::read_dir(&upload_dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_str().map(|n| n.starts_with("chunk_")).unwrap_or(false))
                .count()
        })
        .unwrap_or(0);

    Json(json!({
        "filename": meta.filename,
        "total_chunks": meta.total_chunks,
        "uploaded_chunks": uploaded_chunks,
        "file_size": meta.file_size
    }))
    .into_response()
}
