use crate::audio_tags::{
    encode_cover_jpeg, parse_artists, read_audio_tech_info, read_embedded_cover, write_audio_cover,
    write_audio_tags,
};
use crate::db::{
    build_search_text, cleanup_orphans, get_music_path, get_or_create_album, get_or_create_artist,
    set_track_artists,
};
use crate::state::AppState;
use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use chrono::Local;
use rand::seq::SliceRandom;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

pub fn build_base_url(headers: &HeaderMap) -> String {
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("127.0.0.1:8000");
    format!("{}://{}", proto, host)
}

pub fn format_cover_url(base_url: &str, cover_thumbnail: &Option<String>) -> Option<String> {
    let raw = cover_thumbnail.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    let rel = raw.trim_start_matches('/');
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return Some(rel.to_string());
    }
    if rel.starts_with("media/") {
        Some(format!("{}/{}", base_url, rel))
    } else {
        Some(format!("{}/media/{}", base_url, rel))
    }
}

#[derive(Serialize, Clone)]
pub struct TrackListItem {
    pub id: i64,
    pub title: String,
    pub artist_name: String,
    pub all_artists: Vec<String>,
    pub album_title: String,
    pub track_cover: Option<String>,
    pub duration: f64,
    pub format: String,
    pub added_at: String,
}

#[derive(Serialize)]
pub struct TrackDetailItem {
    #[serde(flatten)]
    pub base: TrackListItem,
    pub lyrics: Option<String>,
    pub file_path: Option<String>,
    pub file_size: Option<u64>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
}

fn load_track_artists(conn: &Connection, track_id: i64) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT a.name FROM library_artist a
         JOIN library_track_artists ta ON ta.artist_id = a.id
         WHERE ta.track_id = ?1
         ORDER BY ta.id ASC",
    ) else {
        return vec![];
    };
    stmt.query_map(params![track_id], |r| r.get::<_, String>(0))
        .map(|rows| rows.flatten().collect())
        .unwrap_or_default()
}

pub fn query_track_item(conn: &Connection, track_id: i64, base_url: &str) -> Option<TrackListItem> {
    let row = conn
        .query_row(
            "SELECT t.id, t.title, a.name, al.title, t.cover_thumbnail, t.duration, t.format, t.added_at
             FROM library_track t
             JOIN library_artist a ON t.artist_id = a.id
             JOIN library_album al ON t.album_id = al.id
             WHERE t.id = ?1",
            params![track_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, f64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()?;

    let all_artists = load_track_artists(conn, row.0);
    Some(TrackListItem {
        id: row.0,
        title: row.1,
        artist_name: row.2,
        all_artists,
        album_title: row.3,
        track_cover: format_cover_url(base_url, &row.4),
        duration: row.5,
        format: row.6,
        added_at: row.7.replacen(' ', "T", 1),
    })
}

#[derive(Deserialize)]
pub struct ListQuery {
    pub page: Option<usize>,
    pub size: Option<usize>,
    pub search: Option<String>,
    pub ordering: Option<String>,
}

fn build_page_link(base_url: &str, path: &str, page: usize, size: usize, search: Option<&str>) -> String {
    let mut url = format!("{}{}?page={}", base_url, path, page);
    if size != 50 {
        url.push_str(&format!("&size={}", size));
    }
    if let Some(s) = search {
        if !s.is_empty() {
            let enc = percent_encoding::utf8_percent_encode(s, percent_encoding::NON_ALPHANUMERIC);
            url.push_str(&format!("&search={}", enc));
        }
    }
    url
}

/// GET /api/tracks/
pub async fn list_tracks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let page = q.page.unwrap_or(1).max(1);
    let size = q.size.unwrap_or(50).clamp(1, 1000);
    let offset = (page - 1) * size;
    let search = q.search.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let order_clause = match q.ordering.as_deref() {
        Some("added_at") => "added_at ASC, id ASC",
        Some("title") => "title ASC, id ASC",
        Some("-title") => "title DESC, id DESC",
        _ => "added_at DESC, id DESC",
    };

    let (count, ids): (usize, Vec<i64>) = if let Some(kw) = search {
        // 支持空格分词 AND 搜索，与 DRF SearchFilter 行为一致
        let terms: Vec<String> = kw.split_whitespace().map(|t| format!("%{}%", t)).collect();
        let where_clause = (0..terms.len())
            .map(|i| format!("search_text LIKE ?{} COLLATE NOCASE", i + 1))
            .collect::<Vec<_>>()
            .join(" AND ");
        let count_sql = format!("SELECT COUNT(*) FROM library_track WHERE {}", where_clause);
        let list_sql = format!(
            "SELECT id FROM library_track WHERE {} ORDER BY {} LIMIT ?{} OFFSET ?{}",
            where_clause,
            order_clause,
            terms.len() + 1,
            terms.len() + 2
        );

        let total: i64 = conn
            .query_row(&count_sql, rusqlite::params_from_iter(terms.iter()), |r| r.get(0))
            .unwrap_or(0);

        let mut list_params: Vec<rusqlite::types::Value> =
            terms.into_iter().map(rusqlite::types::Value::Text).collect();
        list_params.push(rusqlite::types::Value::Integer(size as i64));
        list_params.push(rusqlite::types::Value::Integer(offset as i64));

        let ids = conn
            .prepare(&list_sql)
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(rusqlite::params_from_iter(list_params.iter()), |r| {
                    r.get::<_, i64>(0)
                })
                .ok()
                .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, ids)
    } else {
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM library_track", [], |r| r.get(0))
            .unwrap_or(0);
        let list_sql = format!(
            "SELECT id FROM library_track ORDER BY {} LIMIT ?1 OFFSET ?2",
            order_clause
        );
        let ids = conn
            .prepare(&list_sql)
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(params![size as i64, offset as i64], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, ids)
    };

    let results: Vec<TrackListItem> = ids
        .into_iter()
        .filter_map(|id| query_track_item(&conn, id, &base_url))
        .collect();

    let next = if offset + results.len() < count {
        Some(build_page_link(&base_url, "/api/tracks/", page + 1, size, search))
    } else {
        None
    };
    let previous = if page > 1 {
        Some(build_page_link(&base_url, "/api/tracks/", page - 1, size, search))
    } else {
        None
    };

    Json(json!({
        "count": count,
        "next": next,
        "previous": previous,
        "results": results,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct RandomQuery {
    pub exclude: Option<String>,
}

/// GET /api/tracks/random/
pub async fn random_track(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<RandomQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let exclude: HashSet<i64> = q
        .exclude
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.trim().parse::<i64>().ok())
        .collect();

    let all_ids: Vec<i64> = conn
        .prepare("SELECT id FROM library_track")
        .ok()
        .and_then(|mut stmt| {
            stmt.query_map([], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    if all_ids.is_empty() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "message": "曲库为空" })),
        )
            .into_response();
    }

    let filtered: Vec<i64> = all_ids
        .iter()
        .copied()
        .filter(|id| !exclude.contains(id))
        .collect();
    let pool = if filtered.is_empty() { &all_ids } else { &filtered };
    let Some(&chosen_id) = pool.choose(&mut rand::thread_rng()) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "message": "曲库为空" })),
        )
            .into_response();
    };

    match query_track_item(&conn, chosen_id, &base_url) {
        Some(track) => Json(json!({ "success": true, "track": track })).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "message": "曲库为空" })),
        )
            .into_response(),
    }
}

/// GET /api/tracks/{id}/
pub async fn get_track(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(track_id): Path<i64>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let Some(base) = query_track_item(&conn, track_id, &base_url) else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };
    let (lyrics, file_path): (Option<String>, Option<String>) = conn
        .query_row(
            "SELECT lyrics, file_path FROM library_track WHERE id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((None, None));

    let tech = file_path
        .as_deref()
        .map(|p| read_audio_tech_info(std::path::Path::new(p)))
        .unwrap_or_default();

    Json(TrackDetailItem {
        base,
        lyrics,
        file_path,
        file_size: tech.file_size,
        bitrate: tech.bitrate,
        sample_rate: tech.sample_rate,
        bit_depth: tech.bit_depth,
        channels: tech.channels,
    })
    .into_response()
}

/// PUT / PATCH /api/tracks/{id}/ — 支持 JSON 或 multipart/form-data（含封面上传）
pub async fn update_track(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
    headers: HeaderMap,
    req: axum::extract::Request,
) -> Response {
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    let mut title: Option<String> = None;
    let mut artist_name: Option<String> = None;
    let mut album_title: Option<String> = None;
    let mut lyrics: Option<String> = None;
    let mut cover_upload: Option<Vec<u8>> = None;

    if content_type.starts_with("multipart/form-data") {
        let Ok(mut mp) = <Multipart as axum::extract::FromRequest<_>>::from_request(req, &state).await else {
            return (StatusCode::BAD_REQUEST, Json(json!({"detail": "Invalid multipart"}))).into_response();
        };
        while let Ok(Some(field)) = mp.next_field().await {
            let name = field.name().unwrap_or("").to_string();
            match name.as_str() {
                "title" => title = field.text().await.ok(),
                "artist_name" => artist_name = field.text().await.ok(),
                "album_title" => album_title = field.text().await.ok(),
                "lyrics" => lyrics = field.text().await.ok(),
                "cover_upload" => {
                    if let Ok(b) = field.bytes().await {
                        if !b.is_empty() {
                            cover_upload = Some(b.to_vec());
                        }
                    }
                }
                _ => {}
            }
        }
    } else {
        let Ok(Json(v)) = <Json<Value> as axum::extract::FromRequest<_>>::from_request(req, &state).await else {
            return (StatusCode::BAD_REQUEST, Json(json!({"detail": "Invalid JSON"}))).into_response();
        };
        title = v.get("title").and_then(|x| x.as_str()).map(|s| s.to_string());
        artist_name = v.get("artist_name").and_then(|x| x.as_str()).map(|s| s.to_string());
        album_title = v.get("album_title").and_then(|x| x.as_str()).map(|s| s.to_string());
        lyrics = v.get("lyrics").and_then(|x| x.as_str()).map(|s| s.to_string());
    }

    let db = state.db.clone();
    let media_dir = state.config.media_dir.clone();

    let res = tokio::task::spawn_blocking(move || -> Result<(bool, Vec<String>), (StatusCode, Value)> {
        let conn = db
            .get()
            .map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR, json!({"detail": "DB error"})))?;

        let existing: Option<(String, i64, i64, String, Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT title, artist_id, album_id, file_path, lyrics, cover_thumbnail FROM library_track WHERE id = ?1",
                params![track_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
            .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"detail": e.to_string()})))?;

        let Some((cur_title, old_artist_id, old_album_id, file_path, cur_lyrics, cur_cover)) = existing else {
            return Err((StatusCode::NOT_FOUND, json!({"detail": "Not found."})));
        };

        let old_m2m: Vec<i64> = conn
            .prepare("SELECT artist_id FROM library_track_artists WHERE track_id = ?1")
            .ok()
            .and_then(|mut s| {
                s.query_map(params![track_id], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default();

        let new_title = title.unwrap_or(cur_title);
        let new_artist_id = if let Some(ref an) = artist_name {
            get_or_create_artist(&conn, an)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"detail": e.to_string()})))?
        } else {
            old_artist_id
        };
        let new_album_id = if let Some(ref al) = album_title {
            get_or_create_album(&conn, al, new_artist_id)
                .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"detail": e.to_string()})))?
        } else {
            old_album_id
        };
        let new_lyrics = lyrics.or(cur_lyrics);

        conn.execute(
            "UPDATE library_track SET title = ?1, artist_id = ?2, album_id = ?3, lyrics = ?4 WHERE id = ?5",
            params![new_title, new_artist_id, new_album_id, new_lyrics, track_id],
        )
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, json!({"detail": e.to_string()})))?;

        // 更新多歌手 M2M
        let final_artist_name: String = conn
            .query_row(
                "SELECT name FROM library_artist WHERE id = ?1",
                params![new_artist_id],
                |r| r.get(0),
            )
            .unwrap_or_else(|_| "Unknown Artist".to_string());
        let parsed = parse_artists(&final_artist_name);
        let m2m_ids: Vec<i64> = if parsed.len() > 1 {
            parsed
                .iter()
                .filter_map(|n| get_or_create_artist(&conn, n).ok())
                .collect()
        } else {
            vec![new_artist_id]
        };
        let _ = set_track_artists(&conn, track_id, &m2m_ids);
        let _ = build_search_text(&conn, track_id);

        // 清理旧孤儿
        let mut check_albums = Vec::new();
        if old_album_id != new_album_id {
            check_albums.push(old_album_id);
        }
        let mut check_artists = old_m2m;
        check_artists.push(old_artist_id);
        cleanup_orphans(&conn, &check_albums, &check_artists);

        let final_album_title: String = conn
            .query_row(
                "SELECT title FROM library_album WHERE id = ?1",
                params![new_album_id],
                |r| r.get(0),
            )
            .unwrap_or_default();

        let path = PathBuf::from(&file_path);
        let mut write_errors = Vec::new();

        // 若无封面且未上传，尝试自动提取
        if cur_cover.as_deref().unwrap_or("").is_empty() && cover_upload.is_none() {
            if let Some(raw_pic) = read_embedded_cover(&path) {
                if let Ok(jpeg) = encode_cover_jpeg(&raw_pic, None, false) {
                    let covers_dir = media_dir.join("covers").join("tracks");
                    let _ = fs::create_dir_all(&covers_dir);
                    let rel = format!("covers/tracks/track_{}_thumb.jpg", track_id);
                    if fs::write(media_dir.join(&rel), &jpeg).is_ok() {
                        let _ = conn.execute(
                            "UPDATE library_track SET cover_thumbnail = ?1 WHERE id = ?2",
                            params![rel, track_id],
                        );
                    }
                }
            }
        }

        // 处理上传的封面
        if let Some(raw_bytes) = cover_upload {
            match encode_cover_jpeg(&raw_bytes, Some(300), false) {
                Ok(jpeg) => {
                    let covers_dir = media_dir.join("covers").join("tracks");
                    let _ = fs::create_dir_all(&covers_dir);
                    let rel = format!("covers/tracks/track_{}_thumb.jpg", track_id);
                    if let Some(old_c) = &cur_cover {
                        if !old_c.is_empty() && old_c != &rel {
                            let _ = fs::remove_file(media_dir.join(old_c));
                        }
                    }
                    if fs::write(media_dir.join(&rel), &jpeg).is_ok() {
                        let _ = conn.execute(
                            "UPDATE library_track SET cover_thumbnail = ?1 WHERE id = ?2",
                            params![rel, track_id],
                        );
                    }
                    if let Err(e) = write_audio_cover(&path, &jpeg) {
                        write_errors.push(format!("封面写入音频失败: {}", e));
                    }
                }
                Err(e) => write_errors.push(format!("封面图片处理失败: {}", e)),
            }
        }

        // 写回物理音频标签
        if path.is_file() {
            let lyr_opt = new_lyrics.as_deref().filter(|s| !s.is_empty());
            if let Err(e) = write_audio_tags(
                &path,
                Some(&new_title),
                Some(&final_artist_name),
                Some(&final_album_title),
                None,
                lyr_opt,
            ) {
                write_errors.push(format!("标签写入失败: {}", e));
            }
        }

        Ok((write_errors.is_empty(), write_errors))
    })
    .await;

    match res {
        Ok(Ok((true, _))) => Json(json!({
            "success": true,
            "message": "歌曲信息更新成功",
            "track_id": track_id
        }))
        .into_response(),
        Ok(Ok((false, errors))) => (
            StatusCode::MULTI_STATUS,
            Json(json!({
                "success": false,
                "message": "部分操作失败",
                "errors": errors,
                "track_id": track_id
            })),
        )
            .into_response(),
        Ok(Err((code, body))) => (code, Json(body)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": e.to_string() })),
        )
            .into_response(),
    }
}

fn touch_file_mtime(path: &std::path::Path) {
    if let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

/// 将文件移入音乐库根目录下的 .trash 文件夹
pub fn move_file_to_trash(file_path: &str, music_path: Option<&str>) {
    let src = PathBuf::from(file_path);
    if !src.is_file() {
        return;
    }
    let Some(mp) = music_path else {
        return;
    };
    let trash_dir = PathBuf::from(mp).join(".trash");
    let _ = fs::create_dir_all(&trash_dir);
    let fname = src
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown");
    let mut dst = trash_dir.join(fname);
    if dst.exists() {
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("file");
        let ext = src.extension().and_then(|s| s.to_str()).unwrap_or("");
        let ts = Local::now().format("%Y%m%d_%H%M%S");
        let uid = &uuid::Uuid::new_v4().simple().to_string()[..6];
        let new_name = if ext.is_empty() {
            format!("{}_{}_{}", stem, ts, uid)
        } else {
            format!("{}_{}_{}.{}", stem, ts, uid, ext)
        };
        dst = trash_dir.join(new_name);
    }

    if fs::rename(&src, &dst).is_ok() {
        // 刷新 mtime 为移入回收站的当前时间，确保自动清理严格按「删除时间」而非音频原创建时间计算
        touch_file_mtime(&dst);
    } else {
        // 跨分区或占用时后台重试
        let src_c = src.clone();
        let dst_c = dst.clone();
        std::thread::spawn(move || {
            for _ in 0..30 {
                if fs::rename(&src_c, &dst_c).is_ok()
                    || (fs::copy(&src_c, &dst_c).is_ok() && fs::remove_file(&src_c).is_ok())
                {
                    touch_file_mtime(&dst_c);
                    return;
                }
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        });
    }
}

/// DELETE /api/tracks/{id}/
pub async fn delete_track(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let row: Option<(String, Option<String>, i64, i64)> = conn
        .query_row(
            "SELECT file_path, cover_thumbnail, artist_id, album_id FROM library_track WHERE id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten();

    let Some((file_path, cover_thumb, artist_id, album_id)) = row else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };

    let mut collab_ids: Vec<i64> = conn
        .prepare("SELECT artist_id FROM library_track_artists WHERE track_id = ?1")
        .ok()
        .and_then(|mut s| {
            s.query_map(params![track_id], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();
    collab_ids.push(artist_id);

    let music_path = get_music_path(&conn);
    let _ = conn.execute(
        "DELETE FROM library_track_artists WHERE track_id = ?1",
        params![track_id],
    );
    let _ = conn.execute("DELETE FROM library_track WHERE id = ?1", params![track_id]);

    move_file_to_trash(&file_path, music_path.as_deref());
    if let Some(cov) = cover_thumb {
        if !cov.is_empty() {
            let _ = fs::remove_file(state.config.media_dir.join(cov));
        }
    }
    cleanup_orphans(&conn, &[album_id], &collab_ids);

    StatusCode::NO_CONTENT.into_response()
}

/// GET /api/artists/
pub async fn list_artists(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let page = q.page.unwrap_or(1).max(1);
    let size = q.size.unwrap_or(50).clamp(1, 1000);
    let offset = (page - 1) * size;
    let search = q.search.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let (count, rows): (usize, Vec<(i64, String, i64)>) = if let Some(kw) = search {
        let like = format!("%{}%", kw);
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT a.id FROM library_artist a
                    JOIN library_track_artists ta ON ta.artist_id = a.id
                    WHERE a.name LIKE ?1 COLLATE NOCASE
                    GROUP BY a.id
                )",
                params![like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let rows = conn
            .prepare(
                "SELECT a.id, a.name, COUNT(ta.id) as tc
                 FROM library_artist a
                 JOIN library_track_artists ta ON ta.artist_id = a.id
                 WHERE a.name LIKE ?1 COLLATE NOCASE
                 GROUP BY a.id
                 ORDER BY tc DESC, a.id ASC
                 LIMIT ?2 OFFSET ?3",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(params![like, size as i64, offset as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .ok()
                .map(|r| r.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, rows)
    } else {
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT a.id FROM library_artist a
                    JOIN library_track_artists ta ON ta.artist_id = a.id
                    GROUP BY a.id
                )",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let rows = conn
            .prepare(
                "SELECT a.id, a.name, COUNT(ta.id) as tc
                 FROM library_artist a
                 JOIN library_track_artists ta ON ta.artist_id = a.id
                 GROUP BY a.id
                 ORDER BY tc DESC, a.id ASC
                 LIMIT ?1 OFFSET ?2",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(params![size as i64, offset as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .ok()
                .map(|r| r.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, rows)
    };

    let mut results = Vec::with_capacity(rows.len());
    for (aid, name, track_count) in rows {
        let album_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_album WHERE artist_id = ?1",
                params![aid],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let track_ids: Vec<i64> = conn
            .prepare("SELECT track_id FROM library_track_artists WHERE artist_id = ?1 ORDER BY id ASC")
            .ok()
            .and_then(|mut s| {
                s.query_map(params![aid], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default();
        let tracks: Vec<TrackListItem> = track_ids
            .into_iter()
            .filter_map(|tid| query_track_item(&conn, tid, &base_url))
            .collect();
        let cover = tracks.first().and_then(|t| t.track_cover.clone());
        results.push(json!({
            "id": aid,
            "name": name,
            "track_count": track_count,
            "album_count": album_count,
            "cover": cover,
            "tracks": tracks,
        }));
    }

    let next = if offset + results.len() < count {
        Some(build_page_link(&base_url, "/api/artists/", page + 1, size, search))
    } else {
        None
    };
    let previous = if page > 1 {
        Some(build_page_link(&base_url, "/api/artists/", page - 1, size, search))
    } else {
        None
    };

    Json(json!({
        "count": count,
        "next": next,
        "previous": previous,
        "results": results,
    }))
    .into_response()
}

/// GET /api/artists/{id}/
pub async fn get_artist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(artist_id): Path<i64>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let Some(name): Option<String> = conn
        .query_row(
            "SELECT name FROM library_artist WHERE id = ?1",
            params![artist_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten()
    else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };

    let album_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM library_album WHERE artist_id = ?1",
            params![artist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let track_ids: Vec<i64> = conn
        .prepare("SELECT track_id FROM library_track_artists WHERE artist_id = ?1 ORDER BY id ASC")
        .ok()
        .and_then(|mut s| {
            s.query_map(params![artist_id], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();
    let tracks: Vec<TrackListItem> = track_ids
        .into_iter()
        .filter_map(|tid| query_track_item(&conn, tid, &base_url))
        .collect();
    let cover = tracks.first().and_then(|t| t.track_cover.clone());

    Json(json!({
        "id": artist_id,
        "name": name,
        "track_count": tracks.len(),
        "album_count": album_count,
        "cover": cover,
        "tracks": tracks,
    }))
    .into_response()
}

/// GET /api/albums/
pub async fn list_albums(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let page = q.page.unwrap_or(1).max(1);
    let size = q.size.unwrap_or(50).clamp(1, 1000);
    let offset = (page - 1) * size;
    let search = q.search.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let (count, rows): (usize, Vec<(i64, String, String, i64)>) = if let Some(kw) = search {
        let like = format!("%{}%", kw);
        let total: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM library_album al
                 JOIN library_artist a ON al.artist_id = a.id
                 WHERE al.title LIKE ?1 COLLATE NOCASE OR a.name LIKE ?1 COLLATE NOCASE",
                params![like],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let rows = conn
            .prepare(
                "SELECT al.id, al.title, a.name, COUNT(t.id) as tc
                 FROM library_album al
                 JOIN library_artist a ON al.artist_id = a.id
                 LEFT JOIN library_track t ON t.album_id = al.id
                 WHERE al.title LIKE ?1 COLLATE NOCASE OR a.name LIKE ?1 COLLATE NOCASE
                 GROUP BY al.id
                 ORDER BY tc DESC, al.id ASC
                 LIMIT ?2 OFFSET ?3",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(params![like, size as i64, offset as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .ok()
                .map(|r| r.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, rows)
    } else {
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM library_album", [], |r| r.get(0))
            .unwrap_or(0);
        let rows = conn
            .prepare(
                "SELECT al.id, al.title, a.name, COUNT(t.id) as tc
                 FROM library_album al
                 JOIN library_artist a ON al.artist_id = a.id
                 LEFT JOIN library_track t ON t.album_id = al.id
                 GROUP BY al.id
                 ORDER BY tc DESC, al.id ASC
                 LIMIT ?1 OFFSET ?2",
            )
            .ok()
            .and_then(|mut stmt| {
                stmt.query_map(params![size as i64, offset as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })
                .ok()
                .map(|r| r.flatten().collect())
            })
            .unwrap_or_default();
        (total as usize, rows)
    };

    let mut results = Vec::with_capacity(rows.len());
    for (album_id, title, artist_name, track_count) in rows {
        let track_ids: Vec<i64> = conn
            .prepare("SELECT id FROM library_track WHERE album_id = ?1 ORDER BY id ASC")
            .ok()
            .and_then(|mut s| {
                s.query_map(params![album_id], |r| r.get::<_, i64>(0))
                    .ok()
                    .map(|rows| rows.flatten().collect())
            })
            .unwrap_or_default();
        let tracks: Vec<TrackListItem> = track_ids
            .into_iter()
            .filter_map(|tid| query_track_item(&conn, tid, &base_url))
            .collect();
        let cover = tracks.first().and_then(|t| t.track_cover.clone());
        results.push(json!({
            "id": album_id,
            "title": title,
            "artist_name": artist_name,
            "track_count": track_count,
            "cover": cover,
            "tracks": tracks,
        }));
    }

    let next = if offset + results.len() < count {
        Some(build_page_link(&base_url, "/api/albums/", page + 1, size, search))
    } else {
        None
    };
    let previous = if page > 1 {
        Some(build_page_link(&base_url, "/api/albums/", page - 1, size, search))
    } else {
        None
    };

    Json(json!({
        "count": count,
        "next": next,
        "previous": previous,
        "results": results,
    }))
    .into_response()
}

/// GET /api/albums/{id}/
pub async fn get_album(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(album_id): Path<i64>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };

    let Some((title, artist_name)): Option<(String, String)> = conn
        .query_row(
            "SELECT al.title, a.name FROM library_album al
             JOIN library_artist a ON al.artist_id = a.id
             WHERE al.id = ?1",
            params![album_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten()
    else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };

    let track_ids: Vec<i64> = conn
        .prepare("SELECT id FROM library_track WHERE album_id = ?1 ORDER BY id ASC")
        .ok()
        .and_then(|mut s| {
            s.query_map(params![album_id], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();
    let tracks: Vec<TrackListItem> = track_ids
        .into_iter()
        .filter_map(|tid| query_track_item(&conn, tid, &base_url))
        .collect();
    let cover = tracks.first().and_then(|t| t.track_cover.clone());

    Json(json!({
        "id": album_id,
        "title": title,
        "artist_name": artist_name,
        "track_count": tracks.len(),
        "cover": cover,
        "tracks": tracks,
    }))
    .into_response()
}
