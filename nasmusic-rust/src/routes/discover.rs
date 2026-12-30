use crate::audio_tags::{
    encode_cover_jpeg, parse_artists, read_audio_metadata, remux_audio_file, write_audio_cover,
    write_audio_tags,
};
use crate::db::{
    build_search_text, get_music_path, get_or_create_album, get_or_create_artist, now_iso,
    set_track_artists,
};
use crate::netease;
use crate::online_config::{
    load_netease_cookie, load_online_config, save_netease_cookie, save_online_config, OnlineConfig,
};
use crate::providers::{resolve_audio_chain, ResolvedAudio, TrackQuery};
use crate::routes::scraper::fetch_lyrics_for_track;
use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures::StreamExt;
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

// ==================== 发现页 / 歌单 / 专辑 / 搜索 / 歌词 ====================

/// GET /api/discover/home
pub async fn discover_home(State(state): State<AppState>) -> Response {
    let data = netease::discover_home(&state).await;
    Json(data).into_response()
}

/// GET /api/discover/playlist/{id}
pub async fn discover_playlist(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Response {
    match netease::playlist_detail(&state, id).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("获取歌单失败: {}", e) })),
        )
            .into_response(),
    }
}

/// GET /api/discover/album/{id}
pub async fn discover_album(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Response {
    match netease::album_detail(&state, id).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("获取专辑失败: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct DiscoverSearchQuery {
    pub q: Option<String>,
    pub keyword: Option<String>,
    pub page: Option<u32>,
    pub limit: Option<u32>,
}

/// GET /api/discover/search?q=...&page=1&limit=25
pub async fn discover_search(
    State(state): State<AppState>,
    Query(query): Query<DiscoverSearchQuery>,
) -> Response {
    let kw = query
        .q
        .or(query.keyword)
        .unwrap_or_default()
        .trim()
        .to_string();
    if kw.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "搜索关键词不能为空" })),
        )
            .into_response();
    }
    let page = query.page.unwrap_or(1).max(1);
    let limit = query.limit.unwrap_or(25).clamp(1, 50);
    match netease::search_songs(&state, &kw, page, limit).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("在线搜索失败: {}", e) })),
        )
            .into_response(),
    }
}

/// GET /api/discover/lyrics/{id}
pub async fn discover_lyrics(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Response {
    match netease::fetch_lyrics(&state, id).await {
        Ok(lyrics) => Json(json!({
            "success": !lyrics.is_empty(),
            "netease_id": id,
            "lyrics": lyrics
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "success": false, "lyrics": "", "message": e.to_string() })),
        )
            .into_response(),
    }
}

// ==================== 在线音源配置 & 网易云账号 ====================

/// GET /api/online/config
pub async fn get_online_config(State(state): State<AppState>) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let cfg = load_online_config(&conn);
    let has_cookie = !load_netease_cookie(&conn).is_empty();
    Json(json!({
        "config": cfg,
        "has_netease_cookie": has_cookie,
    }))
    .into_response()
}

/// PUT /api/online/config（需 Token）
pub async fn put_online_config(
    State(state): State<AppState>,
    Json(body): Json<OnlineConfig>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let norm = body.normalized();
    if let Err(e) = save_online_config(&conn, &norm) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "message": format!("保存配置失败: {}", e) })),
        )
            .into_response();
    }
    state.playurl_cache.lock().await.clear();
    Json(json!({
        "success": true,
        "message": "在线音源配置已保存",
        "config": norm,
    }))
    .into_response()
}

/// GET /api/online/netease/account
pub async fn get_netease_account(State(state): State<AppState>) -> Response {
    let status = netease::account_status(&state).await;
    Json(status).into_response()
}

/// POST /api/online/netease/qr/create（需 Token）
pub async fn post_netease_qr_create(State(state): State<AppState>) -> Response {
    match netease::qr_create(&state).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("创建二维码失败: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct QrCheckBody {
    pub key: String,
}

/// POST /api/online/netease/qr/check（需 Token）
pub async fn post_netease_qr_check(
    State(state): State<AppState>,
    Json(body): Json<QrCheckBody>,
) -> Response {
    let key = body.key.trim();
    if key.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "key 不能为空" })),
        )
            .into_response();
    }
    match netease::qr_check(&state, key).await {
        Ok((mut resp_val, maybe_cookie)) => {
            if let Some(cookie) = maybe_cookie {
                if let Ok(conn) = state.db.get() {
                    if let Err(e) = save_netease_cookie(&conn, &cookie) {
                        tracing::error!("保存扫码 Cookie 失败: {}", e);
                    } else {
                        state.clear_discover_cache().await;
                        resp_val["cookie_saved"] = json!(true);
                    }
                }
            }
            Json(resp_val).into_response()
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("检测扫码状态失败: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SaveCookieBody {
    pub cookie: String,
}

/// POST /api/online/netease/cookie（需 Token）
pub async fn post_netease_cookie(
    State(state): State<AppState>,
    Json(body): Json<SaveCookieBody>,
) -> Response {
    let cookie = body.cookie.trim();
    if cookie.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "Cookie 不能为空" })),
        )
            .into_response();
    }
    let normalized = if cookie.contains('=') {
        cookie.to_string()
    } else {
        // 允许用户直接粘贴 MUSIC_U 的值
        format!("MUSIC_U={}", cookie)
    };

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    if let Err(e) = save_netease_cookie(&conn, &normalized) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "message": format!("保存 Cookie 失败: {}", e) })),
        )
            .into_response();
    }
    state.clear_discover_cache().await;
    let account = netease::account_status(&state).await;
    Json(json!({
        "success": true,
        "account": account,
    }))
    .into_response()
}

/// DELETE /api/online/netease/cookie（需 Token）
pub async fn delete_netease_cookie(State(state): State<AppState>) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let _ = save_netease_cookie(&conn, "");
    state.clear_discover_cache().await;
    Json(json!({ "success": true, "message": "已退出网易云账号" })).into_response()
}

// ==================== 多源播放地址解析 + 安全流代理 ====================

#[derive(Deserialize)]
pub struct OnlinePlayUrlQuery {
    pub netease_id: Option<i64>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub duration_ms: Option<i64>,
    pub prefer_source: Option<String>,
    /// 逗号分隔的要排除的源，例如 "netease,bodian"
    pub exclude: Option<String>,
}

/// GET /api/online/playurl
pub async fn online_playurl(
    State(state): State<AppState>,
    Query(q): Query<OnlinePlayUrlQuery>,
) -> Response {
    let title = q.title.unwrap_or_default().trim().to_string();
    let artist = q.artist.unwrap_or_default().trim().to_string();
    if title.is_empty() && q.netease_id.is_none() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "缺少歌曲标题或 netease_id" })),
        )
            .into_response();
    }

    let cfg = state
        .db
        .get()
        .ok()
        .map(|c| load_online_config(&c))
        .unwrap_or_default();

    let exclude: Vec<String> = q
        .exclude
        .unwrap_or_default()
        .split(',')
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let prefer = q
        .prefer_source
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    let cache_key = format!(
        "play:{}:{}:{}:{}:{}",
        q.netease_id.unwrap_or(0),
        title,
        artist,
        prefer.as_deref().unwrap_or(""),
        exclude.join(",")
    );

    if let Some(cached) = AppState::get_cached(&state.playurl_cache, &cache_key).await {
        return Json(cached).into_response();
    }

    let tq = TrackQuery {
        netease_id: q.netease_id,
        title: title.clone(),
        artist: artist.clone(),
        duration_ms: q.duration_ms.unwrap_or(0),
    };

    let (resolved_opt, tried) =
        resolve_audio_chain(&state, &cfg, &tq, prefer.as_deref(), &exclude).await;

    let Some(resolved) = resolved_opt else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "success": false,
                "message": "所有已启用音源均未找到可播资源",
                "tried": tried,
                "available_sources": cfg.sources,
            })),
        )
            .into_response();
    };

    let stream_id = uuid::Uuid::new_v4().to_string();
    let stream_entry = serde_json::to_value(&resolved).unwrap_or(Value::Null);
    AppState::set_cached(
        &state.playurl_cache,
        format!("stream:{}", stream_id),
        stream_entry,
        1800,
    )
    .await;

    let resp_json = json!({
        "success": true,
        "stream_id": stream_id,
        "proxy_url": format!("/api/online/proxy?id={}", stream_id),
        "source": resolved.source,
        "source_name": resolved.source_name,
        "quality": resolved.quality,
        "ext": resolved.ext,
        "tried": tried,
        "available_sources": cfg.sources,
    });

    AppState::set_cached(&state.playurl_cache, cache_key, resp_json.clone(), 600).await;
    Json(resp_json).into_response()
}

#[derive(Deserialize)]
pub struct OnlineProxyQuery {
    pub id: Option<String>,
}

/// GET /api/online/proxy?id=<stream_id>（支持 Range 断点续传，SSRF 零风险）
pub async fn online_proxy_stream(
    State(state): State<AppState>,
    Query(q): Query<OnlineProxyQuery>,
    req_headers: HeaderMap,
) -> Response {
    let stream_id = q.id.unwrap_or_default().trim().to_string();
    if stream_id.is_empty() {
        return (StatusCode::BAD_REQUEST, "missing stream id").into_response();
    }
    let Some(val) = AppState::get_cached(&state.playurl_cache, &format!("stream:{}", stream_id)).await
    else {
        return (StatusCode::GONE, "stream expired").into_response();
    };
    let Ok(entry) = serde_json::from_value::<ResolvedAudio>(val) else {
        return (StatusCode::INTERNAL_SERVER_ERROR, "invalid stream entry").into_response();
    };

    let mut req = state.http_stateless.get(&entry.url);
    if !entry.referer.is_empty() {
        req = req.header(header::REFERER, &entry.referer);
    }
    if !entry.user_agent.is_empty() {
        req = req.header(header::USER_AGENT, &entry.user_agent);
    }
    if let Some(range) = req_headers.get(header::RANGE) {
        req = req.header(header::RANGE, range);
    }

    let resp = match req.timeout(Duration::from_secs(30)).send().await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                format!("代理音频流失败: {}", e),
            )
                .into_response();
        }
    };

    let upstream_status = resp.status();
    let status = StatusCode::from_u16(upstream_status.as_u16()).unwrap_or(StatusCode::OK);
    let mut out_headers = HeaderMap::new();
    let fallback_ct = match entry.ext.as_str() {
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        _ => "audio/mpeg",
    };
    if let Some(ct) = resp.headers().get(header::CONTENT_TYPE) {
        out_headers.insert(header::CONTENT_TYPE, ct.clone());
    } else if let Ok(hv) = HeaderValue::from_str(fallback_ct) {
        out_headers.insert(header::CONTENT_TYPE, hv);
    }
    for h in [
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
        header::ACCEPT_RANGES,
    ] {
        if let Some(v) = resp.headers().get(&h) {
            out_headers.insert(h, v.clone());
        }
    }
    if !out_headers.contains_key(header::ACCEPT_RANGES) {
        out_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    }

    let stream = resp.bytes_stream();
    let body = Body::from_stream(stream);
    let mut builder = Response::builder().status(status);
    for (k, v) in out_headers.iter() {
        builder = builder.header(k, v);
    }
    builder
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// ==================== 一键下载入库 NAS（写入网易云标准标签/封面/歌词） ====================

#[derive(Deserialize)]
pub struct OnlineDownloadBody {
    pub netease_id: Option<i64>,
    pub title: String,
    pub artist_name: Option<String>,
    pub album_title: Option<String>,
    pub track_cover: Option<String>,
    pub duration_ms: Option<i64>,
    pub prefer_source: Option<String>,
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect();
    let trimmed: String = cleaned
        .trim()
        .trim_matches(&[' ', '.'][..])
        .chars()
        .take(100)
        .collect();
    if trimmed.is_empty() {
        "online_track".to_string()
    } else {
        trimmed
    }
}

/// POST /api/online/download（需 Token）
pub async fn online_download(
    State(state): State<AppState>,
    Json(body): Json<OnlineDownloadBody>,
) -> Response {
    let title = body.title.trim().to_string();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "title 不能为空" })),
        )
            .into_response();
    }
    let artist_name = body
        .artist_name
        .unwrap_or_default()
        .trim()
        .to_string();
    let album_title = body
        .album_title
        .unwrap_or_default()
        .trim()
        .to_string();
    let cover_url = body.track_cover.unwrap_or_default().trim().to_string();

    let (music_path, cfg) = {
        let Ok(conn) = state.db.get() else {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
        };
        let Some(mp) = get_music_path(&conn) else {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "message": "请先在设置中配置音乐库路径" })),
            )
                .into_response();
        };
        (mp, load_online_config(&conn))
    };

    let tq = TrackQuery {
        netease_id: body.netease_id,
        title: title.clone(),
        artist: artist_name.clone(),
        duration_ms: body.duration_ms.unwrap_or(0),
    };

    let (resolved_opt, tried) = resolve_audio_chain(
        &state,
        &cfg,
        &tq,
        body.prefer_source.as_deref(),
        &[],
    )
    .await;

    let Some(resolved) = resolved_opt else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "message": "所有已启用音源均无法获取下载链接",
                "tried": tried
            })),
        )
            .into_response();
    };

    let ext = match resolved.ext.as_str() {
        "flac" | "mp3" | "m4a" | "ogg" => resolved.ext.as_str(),
        _ => "mp3",
    };

    let base_name = if artist_name.is_empty() {
        sanitize_filename(&title)
    } else {
        sanitize_filename(&format!("{} - {}", artist_name, title))
    };
    let music_dir = PathBuf::from(&music_path);
    let _ = fs::create_dir_all(&music_dir);
    let mut target_path = music_dir.join(format!("{}.{}", base_name, ext));
    let mut counter = 1;
    while target_path.exists() {
        target_path = music_dir.join(format!("{}_{}.{}", base_name, counter, ext));
        counter += 1;
    }

    // 流式下载音频文件
    let mut req = state.http_stateless.get(&resolved.url);
    if !resolved.referer.is_empty() {
        req = req.header(header::REFERER, &resolved.referer);
    }
    if !resolved.user_agent.is_empty() {
        req = req.header(header::USER_AGENT, &resolved.user_agent);
    }

    let resp = match req.timeout(Duration::from_secs(120)).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("下载音频失败: HTTP {}", r.status()) })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("下载音频异常: {}", e) })),
            )
                .into_response();
        }
    };

    let mut file = match tokio::fs::File::create(&target_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": format!("创建目标文件失败: {}", e) })),
            )
                .into_response();
        }
    };

    let mut stream = resp.bytes_stream();
    let mut total_bytes: u64 = 0;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                total_bytes += bytes.len() as u64;
                if let Err(e) = file.write_all(&bytes).await {
                    let _ = tokio::fs::remove_file(&target_path).await;
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "message": format!("写入文件失败: {}", e) })),
                    )
                        .into_response();
                }
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&target_path).await;
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "message": format!("音频下载中断: {}", e) })),
                )
                    .into_response();
            }
        }
    }
    let _ = file.flush().await;
    drop(file);

    if total_bytes < 4096 {
        let _ = fs::remove_file(&target_path);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "下载到的音频文件无效（体积过小）" })),
        )
            .into_response();
    }

    // m4a 做 faststart remux（B站音频必需）
    if ext == "m4a" {
        let _ = remux_audio_file(&target_path, &state.config.ffmpeg_bin);
    }

    // 并行获取高清封面与网易云精准歌词
    let (cover_bytes_opt, lyrics_str) = tokio::join!(
        async {
            if cover_url.is_empty() {
                return None;
            }
            state
                .http_stateless
                .get(&cover_url)
                .timeout(Duration::from_secs(12))
                .send()
                .await
                .ok()?
                .bytes()
                .await
                .ok()
                .map(|b| b.to_vec())
        },
        async {
            if let Some(nid) = body.netease_id {
                netease::fetch_lyrics(&state, nid).await.unwrap_or_default()
            } else {
                String::new()
            }
        }
    );

    let effective_artist = if artist_name.is_empty() {
        "未知歌手".to_string()
    } else {
        artist_name.clone()
    };
    let effective_album = if album_title.is_empty() {
        "单曲".to_string()
    } else {
        album_title.clone()
    };

    // 写入标准音频标签与内嵌封面
    let _ = write_audio_tags(
        &target_path,
        Some(&title),
        Some(&effective_artist),
        Some(&effective_album),
        Some(&effective_artist),
        if lyrics_str.is_empty() {
            None
        } else {
            Some(&lyrics_str)
        },
    );

    let mut cover_rel_path: Option<String> = None;
    if let Some(raw_img) = cover_bytes_opt {
        if let Ok(jpeg) = encode_cover_jpeg(&raw_img, Some(600), true) {
            let _ = write_audio_cover(&target_path, &jpeg);
            let cover_name = if let Some(nid) = body.netease_id {
                format!("ncm_{}.jpg", nid)
            } else {
                format!("online_{}.jpg", uuid::Uuid::new_v4().simple())
            };
            let cover_full = state
                .config
                .media_dir
                .join("covers")
                .join("tracks")
                .join(&cover_name);
            if fs::write(&cover_full, &jpeg).is_ok() {
                cover_rel_path = Some(format!("covers/tracks/{}", cover_name));
            }
        }
    }

    let duration_sec = read_audio_metadata(&target_path)
        .map(|m| m.duration)
        .ok()
        .filter(|&d| d > 0.0)
        .unwrap_or_else(|| (body.duration_ms.unwrap_or(0) as f64) / 1000.0);

    let file_path_str = target_path.to_string_lossy().to_string();

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };

    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM library_track WHERE file_path = ?1",
            params![&file_path_str],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();

    let artist_names = parse_artists(&effective_artist);
    let mut artist_ids = Vec::new();
    for an in &artist_names {
        if let Ok(aid) = get_or_create_artist(&conn, an) {
            artist_ids.push(aid);
        }
    }
    let primary_artist_id = match artist_ids.first().copied() {
        Some(id) => id,
        None => get_or_create_artist(&conn, "Unknown Artist").unwrap_or(1),
    };
    let album_id = get_or_create_album(&conn, &effective_album, primary_artist_id).unwrap_or(1);
    let now = now_iso();

    let track_id = if let Some(tid) = existing_id {
        let _ = conn.execute(
            "UPDATE library_track SET title=?1, artist_id=?2, album_id=?3, duration=?4, format=?5, lyrics=?6, cover_thumbnail=?7 WHERE id=?8",
            params![
                &title,
                primary_artist_id,
                album_id,
                duration_sec,
                ext,
                &lyrics_str,
                &cover_rel_path,
                tid
            ],
        );
        tid
    } else {
        if let Err(e) = conn.execute(
            "INSERT INTO library_track (title, file_path, lyrics, cover_thumbnail, duration, format, added_at, album_id, artist_id, search_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, '')",
            params![
                &title,
                &file_path_str,
                &lyrics_str,
                &cover_rel_path,
                duration_sec,
                ext,
                &now,
                album_id,
                primary_artist_id
            ],
        ) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": format!("写入数据库失败: {}", e) })),
            )
                .into_response();
        }
        conn.last_insert_rowid()
    };

    let _ = set_track_artists(&conn, track_id, &artist_ids);
    let _ = build_search_text(&conn, track_id);

    Json(json!({
        "success": true,
        "message": format!("已保存（来源：{} · {}）", resolved.source_name, resolved.quality),
        "track_id": track_id,
        "source": resolved.source,
        "source_name": resolved.source_name,
        "quality": resolved.quality,
        "format": ext,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct OnlineExportQuery {
    pub netease_id: Option<i64>,
    pub local_track_id: Option<i64>,
    pub title: String,
    pub artist_name: Option<String>,
    pub album_title: Option<String>,
    pub track_cover: Option<String>,
    pub duration_ms: Option<i64>,
    pub prefer_source: Option<String>,
}

fn export_audio_mime(ext: &str) -> &'static str {
    match ext {
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "audio/mpeg",
    }
}

/// GET /api/online/export — 直接下载在线歌曲到浏览器（不入 NAS 曲库，自动内嵌封面与歌词）
pub async fn online_export(
    State(state): State<AppState>,
    Query(q): Query<OnlineExportQuery>,
) -> Response {
    let title = q.title.trim().to_string();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "title 不能为空" })),
        )
            .into_response();
    }
    let artist_name = q.artist_name.unwrap_or_default().trim().to_string();
    let album_title = q.album_title.unwrap_or_default().trim().to_string();
    let cover_url = q.track_cover.unwrap_or_default().trim().to_string();

    // 若本地曲库已有该歌曲，直接返回本地无损文件（已带标签/封面/歌词，零等待）
    if let Some(lid) = q.local_track_id {
        let local_path: Option<String> = state.db.get().ok().and_then(|conn| {
            conn.query_row(
                "SELECT file_path FROM library_track WHERE id = ?1",
                params![lid],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });
        if let Some(fp) = local_path {
            let p = PathBuf::from(&fp);
            if let Ok(bytes) = tokio::fs::read(&p).await {
                let ext = p
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_else(|| "mp3".to_string());
                let fname = if artist_name.is_empty() {
                    format!("{}.{}", sanitize_filename(&title), ext)
                } else {
                    format!("{} - {}.{}", sanitize_filename(&title), sanitize_filename(&artist_name), ext)
                };
                let encoded = utf8_percent_encode(&fname, NON_ALPHANUMERIC).to_string();
                let mut resp = Response::new(Body::from(bytes));
                *resp.status_mut() = StatusCode::OK;
                let h = resp.headers_mut();
                h.insert(header::CONTENT_TYPE, HeaderValue::from_static(export_audio_mime(&ext)));
                if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{}", encoded)) {
                    h.insert(header::CONTENT_DISPOSITION, v);
                }
                return resp;
            }
        }
    }

    let cfg = {
        let Ok(conn) = state.db.get() else {
            return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "message": "DB error" }))).into_response();
        };
        load_online_config(&conn)
    };

    let tq = TrackQuery {
        netease_id: q.netease_id,
        title: title.clone(),
        artist: artist_name.clone(),
        duration_ms: q.duration_ms.unwrap_or(0),
    };

    let (resolved_opt, _) = resolve_audio_chain(&state, &cfg, &tq, q.prefer_source.as_deref(), &[]).await;
    let Some(resolved) = resolved_opt else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "无法解析可用的在线音频源" })),
        )
            .into_response();
    };

    let ext = match resolved.ext.as_str() {
        "flac" | "mp3" | "m4a" | "ogg" => resolved.ext.as_str(),
        _ => "mp3",
    };

    let tmp_path = std::env::temp_dir().join(format!(
        "nasmusic_export_{}.{}",
        uuid::Uuid::new_v4().simple(),
        ext
    ));

    let mut req = state.http_stateless.get(&resolved.url);
    if !resolved.referer.is_empty() {
        req = req.header(header::REFERER, &resolved.referer);
    }
    if !resolved.user_agent.is_empty() {
        req = req.header(header::USER_AGENT, &resolved.user_agent);
    }

    let resp = match req.timeout(Duration::from_secs(120)).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("拉取音频失败: HTTP {}", r.status()) })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("拉取音频异常: {}", e) })),
            )
                .into_response();
        }
    };

    let write_res: anyhow::Result<u64> = async {
        let mut f = tokio::fs::File::create(&tmp_path).await?;
        let mut stream = resp.bytes_stream();
        let mut total: u64 = 0;
        while let Some(chunk) = stream.next().await {
            let b = chunk?;
            total += b.len() as u64;
            f.write_all(&b).await?;
        }
        f.flush().await?;
        Ok(total)
    }
    .await;

    match write_res {
        Ok(sz) if sz >= 4096 => {}
        _ => {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": "音频文件下载不完整或无效" })),
            )
                .into_response();
        }
    }

    // 并发获取高清封面与歌词（网易云优先，缺失时走 QQ 音乐 / LRCLIB 兜底）
    let (cover_bytes_opt, lyrics_str) = tokio::join!(
        async {
            if cover_url.is_empty() {
                return None;
            }
            state
                .http_stateless
                .get(&cover_url)
                .timeout(Duration::from_secs(12))
                .send()
                .await
                .ok()?
                .bytes()
                .await
                .ok()
                .map(|b| b.to_vec())
        },
        async {
            if let Some(nid) = q.netease_id {
                let lyr = netease::fetch_lyrics(&state, nid).await.unwrap_or_default();
                if !lyr.trim().is_empty() {
                    return lyr;
                }
            }
            fetch_lyrics_for_track(&state.http, &title, &artist_name).await
        }
    );

    let ffmpeg_bin = state.config.ffmpeg_bin.clone();
    let tmp_c = tmp_path.clone();
    let ext_owned = ext.to_string();
    let title_c = title.clone();
    let artist_c = if artist_name.is_empty() { "未知歌手".to_string() } else { artist_name.clone() };
    let album_c = if album_title.is_empty() { "单曲".to_string() } else { album_title.clone() };

    let final_bytes = tokio::task::spawn_blocking(move || -> anyhow::Result<Vec<u8>> {
        if ext_owned == "m4a" {
            let _ = remux_audio_file(&tmp_c, &ffmpeg_bin);
        }
        let _ = write_audio_tags(
            &tmp_c,
            Some(&title_c),
            Some(&artist_c),
            Some(&album_c),
            Some(&artist_c),
            if lyrics_str.trim().is_empty() { None } else { Some(&lyrics_str) },
        );
        if let Some(raw_img) = cover_bytes_opt {
            if let Ok(jpeg) = encode_cover_jpeg(&raw_img, Some(600), true) {
                let _ = write_audio_cover(&tmp_c, &jpeg);
            }
        }
        let data = fs::read(&tmp_c)?;
        let _ = fs::remove_file(&tmp_c);
        Ok(data)
    })
    .await;

    let bytes = match final_bytes {
        Ok(Ok(b)) => b,
        _ => {
            let _ = fs::remove_file(&tmp_path);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "message": "封装音频标签失败" })),
            )
                .into_response();
        }
    };

    let filename = if artist_name.is_empty() {
        format!("{}.{}", sanitize_filename(&title), ext)
    } else {
        format!("{} - {}.{}", sanitize_filename(&title), sanitize_filename(&artist_name), ext)
    };
    let encoded = utf8_percent_encode(&filename, NON_ALPHANUMERIC).to_string();
    let mut out = Response::new(Body::from(bytes));
    *out.status_mut() = StatusCode::OK;
    let h = out.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(export_audio_mime(ext)));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{}", encoded)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    out
}
