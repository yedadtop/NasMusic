use crate::db::now_str;
use crate::routes::library::{build_base_url, format_cover_url, query_track_item, TrackListItem};
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

#[derive(Serialize)]
struct PlaylistSummary {
    id: i64,
    name: String,
    description: String,
    track_count: i64,
    cover: Option<String>,
    covers: Vec<String>,
    created_at: String,
    updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    contains_track: Option<bool>,
}

fn format_iso(ts: String) -> String {
    ts.replacen(' ', "T", 1)
}

/// 抽取播放列表前 4 张互不重复的歌曲封面（满 4 张供前端 2×2 拼图，不足则展示首曲封面）
fn load_playlist_covers(conn: &Connection, playlist_id: i64, base_url: &str) -> Vec<String> {
    let Ok(mut stmt) = conn.prepare(
        "SELECT t.cover_thumbnail
         FROM library_playlist_tracks pt
         JOIN library_track t ON pt.track_id = t.id
         WHERE pt.playlist_id = ?1
           AND t.cover_thumbnail IS NOT NULL
           AND TRIM(t.cover_thumbnail) != ''
         ORDER BY pt.position ASC, pt.id ASC",
    ) else {
        return vec![];
    };

    let mut seen = HashSet::new();
    let mut covers = Vec::with_capacity(4);
    if let Ok(rows) = stmt.query_map(params![playlist_id], |r| r.get::<_, Option<String>>(0)) {
        for raw in rows.flatten() {
            if let Some(url) = format_cover_url(base_url, &raw) {
                if seen.insert(url.clone()) {
                    covers.push(url);
                    if covers.len() >= 4 {
                        break;
                    }
                }
            }
        }
    }
    covers
}

fn build_playlist_summary(
    conn: &Connection,
    row: (i64, String, String, String, String, i64),
    base_url: &str,
    check_track_id: Option<i64>,
) -> PlaylistSummary {
    let (id, name, description, created_at, updated_at, track_count) = row;
    let covers = load_playlist_covers(conn, id, base_url);
    let cover = covers.first().cloned();
    let contains_track = check_track_id.map(|tid| {
        conn.query_row(
            "SELECT 1 FROM library_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2 LIMIT 1",
            params![id, tid],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false)
    });

    PlaylistSummary {
        id,
        name,
        description,
        track_count,
        cover,
        covers,
        created_at: format_iso(created_at),
        updated_at: format_iso(updated_at),
        contains_track,
    }
}

#[derive(Deserialize)]
pub struct ListPlaylistsQuery {
    pub search: Option<String>,
    pub track_id: Option<i64>,
}

/// GET /api/playlists/
pub async fn list_playlists(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<ListPlaylistsQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let search = q.search.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let rows: Vec<(i64, String, String, String, String, i64)> = if let Some(kw) = search {
        let like = format!("%{}%", kw);
        conn.prepare(
            "SELECT p.id, p.name, p.description, p.created_at, p.updated_at, COUNT(pt.id) as tc
             FROM library_playlist p
             LEFT JOIN library_playlist_tracks pt ON pt.playlist_id = p.id
             WHERE p.name LIKE ?1 COLLATE NOCASE OR p.description LIKE ?1 COLLATE NOCASE
             GROUP BY p.id
             ORDER BY p.updated_at DESC, p.id DESC",
        )
        .ok()
        .and_then(|mut s| {
            s.query_map(params![like], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .ok()
            .map(|rs| rs.flatten().collect())
        })
        .unwrap_or_default()
    } else {
        conn.prepare(
            "SELECT p.id, p.name, p.description, p.created_at, p.updated_at, COUNT(pt.id) as tc
             FROM library_playlist p
             LEFT JOIN library_playlist_tracks pt ON pt.playlist_id = p.id
             GROUP BY p.id
             ORDER BY p.updated_at DESC, p.id DESC",
        )
        .ok()
        .and_then(|mut s| {
            s.query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .ok()
            .map(|rs| rs.flatten().collect())
        })
        .unwrap_or_default()
    };

    let results: Vec<PlaylistSummary> = rows
        .into_iter()
        .map(|row| build_playlist_summary(&conn, row, &base_url, q.track_id))
        .collect();

    Json(json!({
        "count": results.len(),
        "results": results,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct CreatePlaylistBody {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// POST /api/playlists/
pub async fn create_playlist(
    State(state): State<AppState>,
    Json(body): Json<CreatePlaylistBody>,
) -> Response {
    let name = body.name.trim().to_string();
    if name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "播放列表名称不能为空" })),
        )
            .into_response();
    }
    if name.chars().count() > 100 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "播放列表名称不能超过 100 个字符" })),
        )
            .into_response();
    }
    let description = body.description.unwrap_or_default().trim().to_string();

    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let dup: bool = conn
        .query_row(
            "SELECT 1 FROM library_playlist WHERE name = ?1 COLLATE NOCASE LIMIT 1",
            params![name],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false);
    if dup {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "detail": "已存在同名播放列表" })),
        )
            .into_response();
    }

    let now = now_str();
    if let Err(e) = conn.execute(
        "INSERT INTO library_playlist (name, description, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![name, description, now, now],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("创建播放列表失败: {}", e) })),
        )
            .into_response();
    }
    let id = conn.last_insert_rowid();
    let iso = format_iso(now);

    (
        StatusCode::CREATED,
        Json(PlaylistSummary {
            id,
            name,
            description,
            track_count: 0,
            cover: None,
            covers: vec![],
            created_at: iso.clone(),
            updated_at: iso,
            contains_track: None,
        }),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct PlaylistDetailQuery {
    pub ordering: Option<String>,
}

/// GET /api/playlists/{id}/
pub async fn get_playlist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(playlist_id): Path<i64>,
    Query(q): Query<PlaylistDetailQuery>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let Some((name, description, created_at, updated_at)): Option<(String, String, String, String)> =
        conn.query_row(
            "SELECT name, description, created_at, updated_at FROM library_playlist WHERE id = ?1",
            params![playlist_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten()
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "播放列表不存在" })),
        )
            .into_response();
    };

    let order_clause = match q.ordering.as_deref() {
        Some("-added_at") => "pt.added_at DESC, pt.id DESC",
        Some("title") => "t.title COLLATE NOCASE ASC, pt.id ASC",
        _ => "pt.position ASC, pt.id ASC",
    };

    let sql = format!(
        "SELECT pt.track_id
         FROM library_playlist_tracks pt
         JOIN library_track t ON pt.track_id = t.id
         WHERE pt.playlist_id = ?1
         ORDER BY {}",
        order_clause
    );

    let track_ids: Vec<i64> = conn
        .prepare(&sql)
        .ok()
        .and_then(|mut s| {
            s.query_map(params![playlist_id], |r| r.get::<_, i64>(0))
                .ok()
                .map(|rows| rows.flatten().collect())
        })
        .unwrap_or_default();

    let tracks: Vec<TrackListItem> = track_ids
        .into_iter()
        .filter_map(|tid| query_track_item(&conn, tid, &base_url))
        .collect();

    let covers = load_playlist_covers(&conn, playlist_id, &base_url);
    let cover = covers.first().cloned();

    Json(json!({
        "id": playlist_id,
        "name": name,
        "description": description,
        "track_count": tracks.len(),
        "cover": cover,
        "covers": covers,
        "created_at": format_iso(created_at),
        "updated_at": format_iso(updated_at),
        "tracks": tracks,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct UpdatePlaylistBody {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// PUT / PATCH /api/playlists/{id}/
pub async fn update_playlist(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(playlist_id): Path<i64>,
    Json(body): Json<UpdatePlaylistBody>,
) -> Response {
    let base_url = build_base_url(&headers);
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let Some((cur_name, cur_desc, created_at)): Option<(String, String, String)> = conn
        .query_row(
            "SELECT name, description, created_at FROM library_playlist WHERE id = ?1",
            params![playlist_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten()
    else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "播放列表不存在" })),
        )
            .into_response();
    };

    let new_name = match body.name {
        Some(raw) => {
            let trimmed = raw.trim().to_string();
            if trimmed.is_empty() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "detail": "播放列表名称不能为空" })),
                )
                    .into_response();
            }
            if trimmed.chars().count() > 100 {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "detail": "播放列表名称不能超过 100 个字符" })),
                )
                    .into_response();
            }
            let dup: bool = conn
                .query_row(
                    "SELECT 1 FROM library_playlist WHERE name = ?1 COLLATE NOCASE AND id != ?2 LIMIT 1",
                    params![trimmed, playlist_id],
                    |_| Ok(true),
                )
                .optional()
                .ok()
                .flatten()
                .unwrap_or(false);
            if dup {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({ "detail": "已存在同名播放列表" })),
                )
                    .into_response();
            }
            trimmed
        }
        None => cur_name,
    };

    let new_desc = match body.description {
        Some(d) => d.trim().to_string(),
        None => cur_desc,
    };

    let now = now_str();
    if let Err(e) = conn.execute(
        "UPDATE library_playlist SET name = ?1, description = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_name, new_desc, now, playlist_id],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("更新播放列表失败: {}", e) })),
        )
            .into_response();
    }

    let track_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM library_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let summary = build_playlist_summary(
        &conn,
        (playlist_id, new_name, new_desc, created_at, now, track_count),
        &base_url,
        None,
    );

    Json(summary).into_response()
}

/// DELETE /api/playlists/{id}/
pub async fn delete_playlist(
    State(state): State<AppState>,
    Path(playlist_id): Path<i64>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let affected = conn
        .execute(
            "DELETE FROM library_playlist WHERE id = ?1",
            params![playlist_id],
        )
        .unwrap_or(0);

    if affected == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "播放列表不存在" })),
        )
            .into_response();
    }

    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub struct AddPlaylistTracksBody {
    pub track_id: Option<i64>,
    pub track_ids: Option<Vec<i64>>,
}

/// POST /api/playlists/{id}/tracks/
pub async fn add_playlist_tracks(
    State(state): State<AppState>,
    Path(playlist_id): Path<i64>,
    Json(body): Json<AddPlaylistTracksBody>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM library_playlist WHERE id = ?1",
            params![playlist_id],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false);
    if !exists {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "播放列表不存在" })),
        )
            .into_response();
    }

    let mut ids = Vec::new();
    if let Some(tid) = body.track_id {
        ids.push(tid);
    }
    if let Some(list) = body.track_ids {
        for tid in list {
            if !ids.contains(&tid) {
                ids.push(tid);
            }
        }
    }
    if ids.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "请提供要添加的歌曲 ID" })),
        )
            .into_response();
    }

    let mut max_pos: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(position), 0) FROM library_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let now = now_str();
    let mut added_count: usize = 0;
    let mut valid_count: usize = 0;

    for tid in &ids {
        let track_exists: bool = conn
            .query_row(
                "SELECT 1 FROM library_track WHERE id = ?1",
                params![tid],
                |_| Ok(true),
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or(false);
        if !track_exists {
            continue;
        }
        valid_count += 1;
        max_pos += 1;
        let inserted = conn
            .execute(
                "INSERT OR IGNORE INTO library_playlist_tracks (playlist_id, track_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![playlist_id, tid, max_pos, now],
            )
            .unwrap_or(0);
        if inserted > 0 {
            added_count += 1;
        } else {
            max_pos -= 1;
        }
    }

    if valid_count == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "歌曲不存在" })),
        )
            .into_response();
    }

    if added_count > 0 {
        let _ = conn.execute(
            "UPDATE library_playlist SET updated_at = ?1 WHERE id = ?2",
            params![now, playlist_id],
        );
    }

    let track_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM library_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Json(json!({
        "success": true,
        "playlist_id": playlist_id,
        "added_count": added_count,
        "already_exists": added_count == 0,
        "track_count": track_count,
    }))
    .into_response()
}

/// DELETE /api/playlists/{id}/tracks/{track_id}/
pub async fn remove_playlist_track(
    State(state): State<AppState>,
    Path((playlist_id, track_id)): Path<(i64, i64)>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "DB error" })),
        )
            .into_response();
    };

    let exists: bool = conn
        .query_row(
            "SELECT 1 FROM library_playlist WHERE id = ?1",
            params![playlist_id],
            |_| Ok(true),
        )
        .optional()
        .ok()
        .flatten()
        .unwrap_or(false);
    if !exists {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": "播放列表不存在" })),
        )
            .into_response();
    }

    let removed = conn
        .execute(
            "DELETE FROM library_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )
        .unwrap_or(0);

    if removed > 0 {
        let _ = conn.execute(
            "UPDATE library_playlist SET updated_at = ?1 WHERE id = ?2",
            params![now_str(), playlist_id],
        );
    }

    let track_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM library_playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Json(json!({
        "success": true,
        "playlist_id": playlist_id,
        "track_id": track_id,
        "removed": removed > 0,
        "track_count": track_count,
    }))
    .into_response()
}
