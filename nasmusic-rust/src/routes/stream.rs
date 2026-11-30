use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rusqlite::{params, OptionalExtension};
use std::io::SeekFrom;
use std::path::PathBuf;
use tokio::fs::File;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

fn audio_mime(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .as_deref()
    {
        Some("mp3") => "audio/mpeg",
        Some("flac") => "audio/flac",
        Some("m4a") | Some("mp4") => "audio/mp4",
        Some("ogg") | Some("opus") => "audio/ogg",
        Some("wav") => "audio/wav",
        Some("aac") => "audio/aac",
        _ => "application/octet-stream",
    }
}

fn parse_range(range_hdr: &str, file_size: u64) -> Option<(u64, u64)> {
    let s = range_hdr.trim();
    let rest = s.strip_prefix("bytes=").or_else(|| s.strip_prefix("BYTES="))?;
    let first_part = rest.split(',').next()?.trim();
    let (start_s, end_s) = first_part.split_once('-')?;

    if start_s.is_empty() {
        // suffix range: bytes=-500
        let suffix: u64 = end_s.parse().ok()?;
        if suffix == 0 || file_size == 0 {
            return None;
        }
        let start = file_size.saturating_sub(suffix);
        return Some((start, file_size - 1));
    }

    let start: u64 = start_s.parse().ok()?;
    let end: u64 = if end_s.is_empty() {
        file_size.saturating_sub(1)
    } else {
        end_s.parse::<u64>().ok()?.min(file_size.saturating_sub(1))
    };
    if start > end || start >= file_size {
        return None;
    }
    Some((start, end))
}

/// GET /stream/{id}/ — 原生流式输出音频，完整支持 HTTP 206 Range 拖拽
pub async fn stream_audio(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
    headers: HeaderMap,
) -> Response {
    let file_path: Option<String> = {
        let Ok(conn) = state.db.get() else {
            return (StatusCode::INTERNAL_SERVER_ERROR, "DB error").into_response();
        };
        conn.query_row(
            "SELECT file_path FROM library_track WHERE id = ?1",
            params![track_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
    };

    let Some(file_path) = file_path else {
        return (StatusCode::NOT_FOUND, "Track not found").into_response();
    };

    let path = PathBuf::from(&file_path);
    let Ok(meta) = tokio::fs::metadata(&path).await else {
        return (StatusCode::NOT_FOUND, "Audio file not found on disk").into_response();
    };
    let file_size = meta.len();
    let mime = audio_mime(&path);

    let Ok(mut file) = File::open(&path).await else {
        return (StatusCode::NOT_FOUND, "Failed to open audio file").into_response();
    };

    if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        match parse_range(range_val, file_size) {
            Some((start, end)) => {
                let len = end - start + 1;
                if file.seek(SeekFrom::Start(start)).await.is_err() {
                    return (StatusCode::INTERNAL_SERVER_ERROR, "Seek error").into_response();
                }
                let limited = file.take(len);
                let stream = ReaderStream::with_capacity(limited, 64 * 1024);
                let mut resp = Response::new(Body::from_stream(stream));
                *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
                let h = resp.headers_mut();
                h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
                h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
                if let Ok(v) = HeaderValue::from_str(&format!("bytes {}-{}/{}", start, end, file_size)) {
                    h.insert(header::CONTENT_RANGE, v);
                }
                h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
                h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
                return resp;
            }
            None => {
                let mut resp = (StatusCode::RANGE_NOT_SATISFIABLE, "Requested Range Not Satisfiable").into_response();
                if let Ok(v) = HeaderValue::from_str(&format!("bytes */{}", file_size)) {
                    resp.headers_mut().insert(header::CONTENT_RANGE, v);
                }
                return resp;
            }
        }
    }

    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(file_size));
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    resp
}

/// GET /stream/{id}/download/ — 下载音频文件（RFC 5987 中文文件名）
pub async fn download_audio(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
) -> Response {
    let row: Option<(String, String, String)> = {
        let Ok(conn) = state.db.get() else {
            return (StatusCode::INTERNAL_SERVER_ERROR, "DB error").into_response();
        };
        conn.query_row(
            "SELECT t.file_path, t.title, a.name
             FROM library_track t
             JOIN library_artist a ON t.artist_id = a.id
             WHERE t.id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten()
    };

    let Some((file_path, title, artist_name)) = row else {
        return (StatusCode::NOT_FOUND, "Track not found").into_response();
    };

    let path = PathBuf::from(&file_path);
    let Ok(meta) = tokio::fs::metadata(&path).await else {
        return (StatusCode::NOT_FOUND, "Audio file not found on disk").into_response();
    };
    let Ok(file) = File::open(&path).await else {
        return (StatusCode::NOT_FOUND, "Failed to open audio file").into_response();
    };

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| format!(".{}", s))
        .unwrap_or_else(|| ".mp3".to_string());
    let artist_display = if artist_name.is_empty() {
        "未知歌手"
    } else {
        artist_name.as_str()
    };
    let filename = format!("{} - {}{}", title, artist_display, ext);
    let encoded = utf8_percent_encode(&filename, NON_ALPHANUMERIC).to_string();
    let disposition = format!("attachment; filename*=UTF-8''{}", encoded);

    let stream = ReaderStream::with_capacity(file, 64 * 1024);
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = StatusCode::OK;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(audio_mime(&path)));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(meta.len()));
    if let Ok(v) = HeaderValue::from_str(&disposition) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    resp
}
