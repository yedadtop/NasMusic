use crate::audio_tags::{
    encode_cover_jpeg, parse_artists, read_audio_metadata, remux_audio_file, write_audio_cover,
    write_audio_tags,
};
use crate::db::{
    build_search_text, get_music_path, get_or_create_album, get_or_create_artist, now_iso,
    set_track_artists,
};
use crate::online_config::load_online_config;
use crate::routes::scraper::fetch_bili_lyrics_text;
use crate::state::AppState;
use anyhow::{anyhow, Result};
use axum::{
    body::Body,
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use futures::StreamExt;
use md5::{Digest, Md5};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::AsyncWriteExt;

const MIXIN_KEY_ENC_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

const BILI_REFERER: &str = "https://www.bilibili.com/";

fn quality_desc(codec_id: i64) -> &'static str {
    match codec_id {
        30251 => "Hi-Res 无损",
        30250 => "杜比全景声",
        30280 => "192K 高码率",
        30232 => "132K 标准",
        30216 => "64K 流畅",
        _ => "未知",
    }
}

fn quality_priority(codec_id: i64) -> i32 {
    match codec_id {
        30251 => 5,
        30250 => 4,
        30280 => 3,
        30232 => 2,
        30216 => 1,
        _ => 0,
    }
}

fn get_mixin_key(orig: &str) -> String {
    let bytes = orig.as_bytes();
    MIXIN_KEY_ENC_TAB
        .iter()
        .take(32)
        .filter_map(|&idx| bytes.get(idx).map(|&b| b as char))
        .collect()
}

fn extract_key_from_url(u: &str) -> String {
    u.rsplit('/')
        .next()
        .unwrap_or("")
        .split('.')
        .next()
        .unwrap_or("")
        .to_string()
}

async fn get_wbi_keys(state: &AppState) -> Result<(String, String)> {
    let mut cache = state.wbi_cache.lock().await;
    if let Some((img, sub, ts)) = cache.as_ref() {
        if ts.elapsed() < Duration::from_secs(1800) {
            return Ok((img.clone(), sub.clone()));
        }
    }

    // 先访问首页拿 buvid3 cookie，降低搜索接口风控
    let _ = state
        .http
        .get("https://www.bilibili.com/")
        .timeout(Duration::from_secs(10))
        .send()
        .await;

    let nav: Value = state
        .http
        .get("https://api.bilibili.com/x/web-interface/nav")
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(10))
        .send()
        .await?
        .json()
        .await?;

    let img_url = nav
        .pointer("/data/wbi_img/img_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("无法获取 B 站 WBI img_url"))?;
    let sub_url = nav
        .pointer("/data/wbi_img/sub_url")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("无法获取 B 站 WBI sub_url"))?;

    let img_key = extract_key_from_url(img_url);
    let sub_key = extract_key_from_url(sub_url);
    *cache = Some((img_key.clone(), sub_key.clone(), Instant::now()));
    Ok((img_key, sub_key))
}

const WBI_ENCODE_SET: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

fn sign_wbi_params(mut params: Vec<(String, String)>, img_key: &str, sub_key: &str) -> String {
    let mixin = get_mixin_key(&format!("{}{}", img_key, sub_key));
    let wts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
        .to_string();
    params.push(("wts".to_string(), wts));
    params.sort_by(|a, b| a.0.cmp(&b.0));

    // B 站 WBI 规范要求空格编码为 %20（不能是 +）
    let query = params
        .iter()
        .map(|(k, v)| {
            let clean_v: String = v
                .chars()
                .filter(|c| !matches!(c, '!' | '\'' | '(' | ')' | '*'))
                .collect();
            format!(
                "{}={}",
                percent_encoding::utf8_percent_encode(k, WBI_ENCODE_SET),
                percent_encoding::utf8_percent_encode(&clean_v, WBI_ENCODE_SET)
            )
        })
        .collect::<Vec<_>>()
        .join("&");

    let mut hasher = Md5::new();
    hasher.update(format!("{}{}", query, mixin).as_bytes());
    let w_rid = format!("{:x}", hasher.finalize());
    format!("{}&w_rid={}", query, w_rid)
}

fn strip_html_tags(s: &str) -> String {
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    TAG_RE
        .get_or_init(|| Regex::new(r"<[^>]+>").unwrap())
        .replace_all(s, "")
        .to_string()
}

fn sanitize_bili_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f' => '_',
            _ => c,
        })
        .collect();
    let trimmed: String = cleaned.trim().trim_matches(&[' ', '.'][..]).chars().take(100).collect();
    if trimmed.is_empty() {
        "bilibili_audio".to_string()
    } else {
        trimmed
    }
}

async fn fetch_video_info(state: &AppState, bvid: &str) -> Result<Value> {
    let data: Value = state
        .http
        .get("https://api.bilibili.com/x/web-interface/view")
        .header("Referer", BILI_REFERER)
        .query(&[("bvid", bvid)])
        .timeout(Duration::from_secs(10))
        .send()
        .await?
        .json()
        .await?;
    if data.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        return Err(anyhow!(
            "获取视频信息失败: {}",
            data.get("message").and_then(|v| v.as_str()).unwrap_or("unknown")
        ));
    }
    Ok(data.get("data").cloned().unwrap_or(Value::Null))
}

async fn fetch_dash_audio(state: &AppState, bvid: &str, cid: i64) -> Result<Value> {
    let (img_key, sub_key) = get_wbi_keys(state).await?;
    let qs = sign_wbi_params(
        vec![
            ("bvid".to_string(), bvid.to_string()),
            ("cid".to_string(), cid.to_string()),
            ("fnval".to_string(), "4048".to_string()),
            ("fnver".to_string(), "0".to_string()),
            ("fourk".to_string(), "1".to_string()),
        ],
        &img_key,
        &sub_key,
    );
    let url = format!("https://api.bilibili.com/x/player/wbi/playurl?{}", qs);
    let data: Value = state
        .http
        .get(&url)
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(10))
        .send()
        .await?
        .json()
        .await?;
    if data.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        return Err(anyhow!(
            "获取 playurl 失败: {}",
            data.get("message").and_then(|v| v.as_str()).unwrap_or("unknown")
        ));
    }
    Ok(data.get("data").cloned().unwrap_or(Value::Null))
}

fn select_best_audio(streams: &[Value]) -> Option<Value> {
    let mut best: Option<Value> = None;
    let mut best_prio = -1;
    for s in streams {
        let has_url = s
            .get("baseUrl")
            .or_else(|| s.get("base_url"))
            .or_else(|| s.get("src"))
            .and_then(|v| v.as_str())
            .map(|u| !u.is_empty())
            .unwrap_or(false);
        if !has_url {
            continue;
        }
        let codec = s
            .get("id")
            .or_else(|| s.get("codecid"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let prio = quality_priority(codec);
        if prio > best_prio {
            best = Some(s.clone());
            best_prio = prio;
        }
    }
    best.or_else(|| streams.first().cloned())
}

#[derive(Deserialize)]
pub struct BiliSearchQuery {
    pub keyword: Option<String>,
    /// 传入 raw=1 或 raw=true 时临时跳过附加词/排除词/时长过滤
    pub raw: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BiliVideoItem {
    pub bvid: String,
    pub title: String,
    pub author: String,
    pub track_cover: String,
    pub duration: String,
    pub duration_secs: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct BiliSearchOutcome {
    pub results: Vec<BiliVideoItem>,
    pub effective_keyword: String,
    pub fallback_used: bool,
    pub filtered_out: usize,
    pub append_keyword: String,
    pub exclude_keywords: Vec<String>,
    pub max_duration_min: u32,
}

pub fn parse_bili_duration_secs(raw: &str) -> Option<u64> {
    let parts: Vec<u64> = raw
        .trim()
        .split(':')
        .map(|p| p.trim().parse::<u64>().ok())
        .collect::<Option<Vec<_>>>()?;
    match parts.as_slice() {
        [m, s] => Some(m * 60 + s),
        [h, m, s] => Some(h * 3600 + m * 60 + s),
        [s] => Some(*s),
        _ => None,
    }
}

async fn raw_bili_search(state: &AppState, keyword: &str) -> Result<Vec<BiliVideoItem>> {
    let (img_key, sub_key) = get_wbi_keys(state).await?;
    let qs = sign_wbi_params(
        vec![
            ("search_type".to_string(), "video".to_string()),
            ("keyword".to_string(), keyword.to_string()),
            ("page".to_string(), "1".to_string()),
        ],
        &img_key,
        &sub_key,
    );
    let url = format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{}", qs);

    let r = state
        .http
        .get(&url)
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(12))
        .send()
        .await?;
    let data: Value = r.json().await?;

    if data.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = data
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("风控拦截");
        return Err(anyhow!("{}", msg));
    }

    let list = data
        .pointer("/data/result")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let items = list
        .into_iter()
        .take(30)
        .map(|item| {
            let mut pic = item
                .get("pic")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if pic.starts_with("//") {
                pic = format!("https:{}", pic);
            }
            let duration = item
                .get("duration")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let duration_secs = parse_bili_duration_secs(&duration);
            BiliVideoItem {
                bvid: item
                    .get("bvid")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                title: strip_html_tags(item.get("title").and_then(|v| v.as_str()).unwrap_or("")),
                author: item
                    .get("author")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                track_cover: pic,
                duration,
                duration_secs,
            }
        })
        .filter(|it| !it.bvid.is_empty())
        .collect();

    Ok(items)
}

fn filter_bili_items(
    items: Vec<BiliVideoItem>,
    exclude_keywords: &[String],
    max_duration_min: u32,
) -> (Vec<BiliVideoItem>, usize) {
    let max_secs = if max_duration_min > 0 {
        Some((max_duration_min as u64) * 60)
    } else {
        None
    };
    let lower_excludes: Vec<String> = exclude_keywords
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();

    let mut kept = Vec::new();
    let mut filtered = 0usize;
    for item in items {
        let title_low = item.title.to_lowercase();
        let hit_exclude = lower_excludes.iter().any(|ex| title_low.contains(ex));
        let over_duration = match (max_secs, item.duration_secs) {
            (Some(limit), Some(d)) => d > limit,
            _ => false,
        };
        if hit_exclude || over_duration {
            filtered += 1;
        } else {
            kept.push(item);
        }
    }
    kept.truncate(20);
    (kept, filtered)
}

pub async fn search_bili_filtered(
    state: &AppState,
    raw_keyword: &str,
    ignore_filter: bool,
) -> Result<BiliSearchOutcome> {
    let cfg = state
        .db
        .get()
        .ok()
        .map(|c| load_online_config(&c))
        .unwrap_or_default();

    let append_kw = if ignore_filter {
        String::new()
    } else {
        cfg.bili_append_keyword.trim().to_string()
    };
    let exclude_kws = if ignore_filter {
        Vec::new()
    } else {
        cfg.bili_exclude_keywords.clone()
    };
    let max_dur = if ignore_filter {
        0
    } else {
        cfg.bili_max_duration_min
    };

    let already_has_append = !append_kw.is_empty()
        && raw_keyword
            .to_lowercase()
            .contains(&append_kw.to_lowercase());
    let first_kw = if !append_kw.is_empty() && !already_has_append {
        format!("{} {}", raw_keyword, append_kw)
    } else {
        raw_keyword.to_string()
    };

    let raw_items = raw_bili_search(state, &first_kw).await?;
    let (mut kept, mut filtered_out) = filter_bili_items(raw_items, &exclude_kws, max_dur);
    let mut effective_keyword = first_kw.clone();
    let mut fallback_used = false;

    if kept.is_empty() && first_kw != raw_keyword && cfg.bili_append_fallback {
        let retry_items = raw_bili_search(state, raw_keyword).await?;
        let (retry_kept, retry_filtered) = filter_bili_items(retry_items, &exclude_kws, max_dur);
        kept = retry_kept;
        filtered_out = retry_filtered;
        effective_keyword = raw_keyword.to_string();
        fallback_used = true;
    }

    Ok(BiliSearchOutcome {
        results: kept,
        effective_keyword,
        fallback_used,
        filtered_out,
        append_keyword: append_kw,
        exclude_keywords: exclude_kws,
        max_duration_min: max_dur,
    })
}

pub async fn resolve_bvid_audio(state: &AppState, bvid: &str) -> Result<(String, String, i64)> {
    let info = fetch_video_info(state, bvid).await?;
    let cid = info
        .get("cid")
        .and_then(|v| v.as_i64())
        .or_else(|| info.pointer("/pages/0/cid").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    if cid == 0 {
        return Err(anyhow!("未找到可用的音频流"));
    }
    let playdata = fetch_dash_audio(state, bvid, cid).await?;
    let streams = playdata
        .pointer("/dash/audio")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let best = select_best_audio(&streams).ok_or_else(|| anyhow!("未找到可用的音频流"))?;
    let audio_url = best
        .get("baseUrl")
        .or_else(|| best.get("base_url"))
        .or_else(|| best.get("src"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if audio_url.is_empty() {
        return Err(anyhow!("未找到可用的音频流"));
    }
    let audio_codec = best
        .get("id")
        .or_else(|| best.get("codecid"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let bandwidth = best.get("bandwidth").and_then(|v| v.as_i64()).unwrap_or(0);
    let bitrate = if bandwidth > 0 { (bandwidth + 500) / 1000 } else { 0 };
    Ok((audio_url, quality_desc(audio_codec).to_string(), bitrate))
}

/// GET /api/scraper/bili/search/?keyword=...&raw=0|1
pub async fn bili_search(
    State(state): State<AppState>,
    Query(q): Query<BiliSearchQuery>,
) -> Response {
    let keyword = q.keyword.unwrap_or_default().trim().to_string();
    if keyword.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "keyword 参数不能为空" })),
        )
            .into_response();
    }
    let ignore_filter = matches!(
        q.raw.as_deref().map(|s| s.to_lowercase()).as_deref(),
        Some("1" | "true")
    );

    let outcome = match search_bili_filtered(&state, &keyword, ignore_filter).await {
        Ok(o) => o,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("B站搜索失败: {}", e) })),
            )
                .into_response();
        }
    };

    let results: Vec<Value> = outcome
        .results
        .into_iter()
        .map(|item| {
            json!({
                "bvid": item.bvid,
                "title": item.title,
                "author": item.author,
                "track_cover": item.track_cover,
                "duration": item.duration,
            })
        })
        .collect();

    Json(json!({
        "success": true,
        "keyword": keyword,
        "effective_keyword": outcome.effective_keyword,
        "fallback_used": outcome.fallback_used,
        "filtered_out": outcome.filtered_out,
        "filter_applied": !ignore_filter && (!outcome.append_keyword.is_empty() || !outcome.exclude_keywords.is_empty() || outcome.max_duration_min > 0),
        "append_keyword": outcome.append_keyword,
        "exclude_keywords": outcome.exclude_keywords,
        "max_duration_min": outcome.max_duration_min,
        "count": results.len(),
        "results": results
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BiliPlayUrlQuery {
    pub bvid: Option<String>,
}

/// GET /api/scraper/bili/playurl/?bvid=...
pub async fn bili_playurl(
    State(state): State<AppState>,
    Query(q): Query<BiliPlayUrlQuery>,
) -> Response {
    let bvid = q.bvid.unwrap_or_default().trim().to_string();
    if bvid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "bvid 参数不能为空" })),
        )
            .into_response();
    }

    let info = match fetch_video_info(&state, &bvid).await {
        Ok(i) => i,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("获取播放链接失败: {}", e) })),
            )
                .into_response();
        }
    };
    let cid = info
        .get("cid")
        .and_then(|v| v.as_i64())
        .or_else(|| info.pointer("/pages/0/cid").and_then(|v| v.as_i64()))
        .unwrap_or(0);
    if cid == 0 {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "未找到可用的音频流" })),
        )
            .into_response();
    }

    let playdata = match fetch_dash_audio(&state, &bvid, cid).await {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("获取播放链接失败: {}", e) })),
            )
                .into_response();
        }
    };

    let streams = playdata
        .pointer("/dash/audio")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let Some(best) = select_best_audio(&streams) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "未找到可用的音频流" })),
        )
            .into_response();
    };

    let audio_url = best
        .get("baseUrl")
        .or_else(|| best.get("base_url"))
        .or_else(|| best.get("src"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if audio_url.is_empty() || !audio_url.starts_with("https://") {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "未找到有效的音频流地址" })),
        )
            .into_response();
    }
    let audio_codec = best
        .get("id")
        .or_else(|| best.get("codecid"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let bandwidth = best.get("bandwidth").and_then(|v| v.as_i64()).unwrap_or(0);
    let audio_size = best.get("size").and_then(|v| v.as_i64()).unwrap_or(bandwidth);
    let bitrate = if bandwidth > 0 { (bandwidth + 500) / 1000 } else { 0 };

    // 仅由服务端缓存上游流地址并签发短时 stream_id，杜绝代理接口被当作任意 URL 的开放 SSRF 跳板
    let stream_id = uuid::Uuid::new_v4().simple().to_string();
    AppState::set_cached(
        &state.playurl_cache,
        format!("bili_stream:{}", stream_id),
        json!({ "url": audio_url }),
        3600,
    )
    .await;
    let proxy_url = format!("/api/scraper/bili/proxy/?id={}", stream_id);

    Json(json!({
        "success": true,
        "bvid": bvid,
        "cid": cid,
        "audio_url": audio_url,
        "proxy_url": proxy_url,
        "quality_desc": quality_desc(audio_codec),
        "audio_size": audio_size,
        "audio_codecid": audio_codec,
        "bitrate": bitrate
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BiliProxyQuery {
    pub id: Option<String>,
}

/// GET /api/scraper/bili/proxy/?id=...
/// 只代理服务端 playurl 接口缓存过的音频流 ID，禁止接收客户端任意 URL
pub async fn bili_proxy_stream(
    State(state): State<AppState>,
    Query(q): Query<BiliProxyQuery>,
    headers: HeaderMap,
) -> Response {
    let stream_id = q.id.unwrap_or_default().trim().to_string();
    if stream_id.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "缺少有效的流标识 id" })),
        )
            .into_response();
    }

    let Some(cached) =
        AppState::get_cached(&state.playurl_cache, &format!("bili_stream:{}", stream_id)).await
    else {
        return (
            StatusCode::GONE,
            Json(json!({ "message": "音频流链接已过期，请重新播放" })),
        )
            .into_response();
    };
    let Some(url) = cached.get("url").and_then(|v| v.as_str()).filter(|u| u.starts_with("https://")) else {
        return (
            StatusCode::GONE,
            Json(json!({ "message": "音频流链接无效" })),
        )
            .into_response();
    };

    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("bytes=0-");

    // 使用无共享 Cookie 池的 http_stateless，避免代理请求携带其他站点 Cookie
    let upstream = state
        .http_stateless
        .get(url)
        .header("Referer", BILI_REFERER)
        .header("Accept", "*/*")
        .header("Accept-Encoding", "identity")
        .header("Range", range)
        .timeout(Duration::from_secs(60))
        .send()
        .await;

    let Ok(up) = upstream else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "请求上游媒体流失败" })),
        )
            .into_response();
    };
    if !up.status().is_success() && up.status() != StatusCode::PARTIAL_CONTENT {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("请求上游媒体流失败: HTTP {}", up.status()) })),
        )
            .into_response();
    }

    let status = up.status();
    // 严格限制响应 Content-Type 为音视频/二进制流，防止上游返回 HTML 造成同源 XSS
    let ct = up
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase())
        .filter(|m| {
            m.starts_with("audio/")
                || m == "video/mp4"
                || m == "application/octet-stream"
        })
        .and_then(|m| HeaderValue::from_str(&m).ok())
        .unwrap_or_else(|| HeaderValue::from_static("audio/mp4"));
    let cl = up.headers().get(header::CONTENT_LENGTH).cloned();
    let cr = up.headers().get(header::CONTENT_RANGE).cloned();

    let stream = up.bytes_stream();
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, ct);
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    if let Some(v) = cl {
        h.insert(header::CONTENT_LENGTH, v);
    }
    if let Some(v) = cr {
        h.insert(header::CONTENT_RANGE, v);
    }
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("Content-Range, Accept-Ranges"),
    );
    resp
}

#[derive(Deserialize)]
pub struct BiliDownloadBody {
    pub bvid: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub cover: Option<String>,
}

/// POST /api/scraper/bili/download/
pub async fn bili_download(
    State(state): State<AppState>,
    Json(body): Json<BiliDownloadBody>,
) -> Response {
    let bvid = body.bvid.unwrap_or_default().trim().to_string();
    let mut title = body.title.unwrap_or_default().trim().to_string();
    let mut author = body.author.unwrap_or_default().trim().to_string();
    let mut cover_url = body.cover.unwrap_or_default().trim().to_string();

    if bvid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "bvid 参数不能为空" })),
        )
            .into_response();
    }

    let music_path = state.db.get().ok().and_then(|c| get_music_path(&c));
    let Some(music_dir) = music_path.filter(|p| std::path::Path::new(p).is_dir()) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "音乐库路径未配置或不存在，无法保存" })),
        )
            .into_response();
    };

    // 去重检查
    let already: bool = state
        .db
        .get()
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT 1 FROM library_track WHERE file_path LIKE ?1 COLLATE NOCASE LIMIT 1",
                params![format!("%{}%", bvid)],
                |_| Ok(true),
            )
            .optional()
            .ok()
            .flatten()
        })
        .unwrap_or(false);
    if already {
        return Json(json!({
            "success": true,
            "already": true,
            "message": "该歌曲已在音乐库中"
        }))
        .into_response();
    }

    let info = match fetch_video_info(&state, &bvid).await {
        Ok(i) => i,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("保存失败: {}", e) })),
            )
                .into_response();
        }
    };
    if title.is_empty() {
        title = strip_html_tags(info.get("title").and_then(|v| v.as_str()).unwrap_or(&bvid));
    }
    if author.is_empty() {
        author = info
            .pointer("/owner/name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Artist")
            .to_string();
    }
    if cover_url.is_empty() {
        cover_url = info
            .get("pic")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    let video_duration = info.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let cid = info
        .get("cid")
        .and_then(|v| v.as_i64())
        .or_else(|| info.pointer("/pages/0/cid").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    let playdata = match fetch_dash_audio(&state, &bvid, cid).await {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("保存失败: {}", e) })),
            )
                .into_response();
        }
    };
    let streams = playdata
        .pointer("/dash/audio")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let Some(best) = select_best_audio(&streams) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "未找到可用的音频流" })),
        )
            .into_response();
    };
    let audio_url = best
        .get("baseUrl")
        .or_else(|| best.get("base_url"))
        .or_else(|| best.get("src"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let audio_codec = best
        .get("id")
        .or_else(|| best.get("codecid"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let q_desc = quality_desc(audio_codec);

    let safe_title = sanitize_bili_filename(&title);
    let file_path = PathBuf::from(&music_dir).join(format!("{}_{}.m4a", safe_title, bvid));
    let tmp_path = PathBuf::from(format!("{}.part", file_path.display()));

    // 流式下载音频
    let dl_resp = state
        .http
        .get(audio_url)
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(120))
        .send()
        .await;
    let Ok(up) = dl_resp else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "下载音频流失败" })),
        )
            .into_response();
    };
    if !up.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("下载音频流失败: HTTP {}", up.status()) })),
        )
            .into_response();
    }

    let write_res: Result<()> = async {
        let mut out = tokio::fs::File::create(&tmp_path).await?;
        let mut stream = up.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let b = chunk?;
            out.write_all(&b).await?;
        }
        out.flush().await?;
        drop(out);
        tokio::fs::rename(&tmp_path, &file_path).await?;
        Ok(())
    }
    .await;

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("下载音频流失败: {}", e) })),
        )
            .into_response();
    }

    // 并发下载封面与匹配歌词（失败不影响保存）
    let (cover_jpeg, bili_lyrics) = tokio::join!(
        async {
            if cover_url.is_empty() {
                return None;
            }
            let url = if cover_url.starts_with("//") {
                format!("https:{}", cover_url)
            } else {
                cover_url.clone()
            };
            let ir = state
                .http
                .get(&url)
                .header("Referer", BILI_REFERER)
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .ok()?;
            let raw = ir.bytes().await.ok()?;
            encode_cover_jpeg(&raw, Some(600), true).ok()
        },
        fetch_bili_lyrics_text(&state.http, &title)
    );

    // 阻塞任务：ffmpeg remux + 写入标签/歌词/封面 + 入库
    let state_c = state.clone();
    let fp_c = file_path.clone();
    let title_c = title.clone();
    let author_c = author.clone();
    let bvid_c = bvid.clone();

    let finish = tokio::task::spawn_blocking(move || -> Result<(i64, bool, bool)> {
        let remuxed = remux_audio_file(&fp_c, &state_c.config.ffmpeg_bin);
        let text_ok = write_audio_tags(
            &fp_c,
            Some(&title_c),
            Some(&author_c),
            Some("Bilibili"),
            Some(&author_c),
            if bili_lyrics.trim().is_empty() { None } else { Some(&bili_lyrics) },
        )
        .is_ok();
        if let Some(ref cov) = cover_jpeg {
            let _ = write_audio_cover(&fp_c, cov);
        }

        let duration = read_audio_metadata(&fp_c)
            .ok()
            .map(|m| m.duration)
            .filter(|&d| d > 0.0)
            .unwrap_or(video_duration);

        let conn = state_c.db.get()?;
        let primary_artist_id = get_or_create_artist(&conn, &author_c)?;
        let album_id = get_or_create_album(&conn, "Bilibili", primary_artist_id)?;

        let mut cover_rel = String::new();
        if let Some(ref cov) = cover_jpeg {
            let covers_dir = state_c.config.media_dir.join("covers").join("tracks");
            let _ = fs::create_dir_all(&covers_dir);
            let rel = format!("covers/tracks/bili_{}.jpg", bvid_c);
            if fs::write(state_c.config.media_dir.join(&rel), cov).is_ok() {
                cover_rel = rel;
            }
        }

        let fp_str = fp_c.to_string_lossy().to_string();
        conn.execute(
            "INSERT INTO library_track (title, file_path, lyrics, cover_thumbnail, duration, format, added_at, album_id, artist_id, search_text)
             VALUES (?1, ?2, ?3, ?4, ?5, 'm4a', ?6, ?7, ?8, '')",
            params![title_c, fp_str, bili_lyrics, cover_rel, duration, now_iso(), album_id, primary_artist_id],
        )?;
        let track_id = conn.last_insert_rowid();

        let artist_ids: Vec<i64> = parse_artists(&author_c)
            .iter()
            .filter_map(|n| get_or_create_artist(&conn, n).ok())
            .collect();
        let _ = set_track_artists(&conn, track_id, &artist_ids);
        let _ = build_search_text(&conn, track_id);

        Ok((track_id, text_ok, remuxed))
    })
    .await;

    match finish {
        Ok(Ok((track_id, tags_embedded, remuxed))) => {
            let all_ok = tags_embedded && remuxed;
            Json(json!({
                "success": true,
                "message": if all_ok {
                    "已保存到音乐库"
                } else {
                    "已保存到音乐库（部分信息未能写入文件，回收站恢复后封面/时长可能丢失）"
                },
                "track_id": track_id,
                "quality_desc": q_desc,
                "tags_embedded": tags_embedded,
                "remuxed": remuxed
            }))
            .into_response()
        }
        Ok(Err(e)) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("保存失败: {}", e) })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "message": format!("保存失败: {}", e) })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BiliExportQuery {
    pub bvid: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub cover: Option<String>,
}

/// GET /api/scraper/bili/export — 直接下载 B 站音频到浏览器（不入 NAS 曲库，自动 remux + 内嵌封面与歌词）
pub async fn bili_export(
    State(state): State<AppState>,
    Query(q): Query<BiliExportQuery>,
) -> Response {
    let bvid = q.bvid.unwrap_or_default().trim().to_string();
    let mut title = q.title.unwrap_or_default().trim().to_string();
    let mut author = q.author.unwrap_or_default().trim().to_string();
    let mut cover_url = q.cover.unwrap_or_default().trim().to_string();

    if bvid.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "bvid 参数不能为空" })),
        )
            .into_response();
    }

    let info = match fetch_video_info(&state, &bvid).await {
        Ok(i) => i,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("获取视频信息失败: {}", e) })),
            )
                .into_response();
        }
    };
    if title.is_empty() {
        title = strip_html_tags(info.get("title").and_then(|v| v.as_str()).unwrap_or(&bvid));
    }
    if author.is_empty() {
        author = info
            .pointer("/owner/name")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown Artist")
            .to_string();
    }
    if cover_url.is_empty() {
        cover_url = info
            .get("pic")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
    }
    let cid = info
        .get("cid")
        .and_then(|v| v.as_i64())
        .or_else(|| info.pointer("/pages/0/cid").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    let playdata = match fetch_dash_audio(&state, &bvid, cid).await {
        Ok(d) => d,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("获取音频流失败: {}", e) })),
            )
                .into_response();
        }
    };
    let streams = playdata
        .pointer("/dash/audio")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let Some(best) = select_best_audio(&streams) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "message": "未找到可用的音频流" })),
        )
            .into_response();
    };
    let audio_url = best
        .get("baseUrl")
        .or_else(|| best.get("base_url"))
        .or_else(|| best.get("src"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let tmp_path = std::env::temp_dir().join(format!(
        "nasmusic_bili_{}.m4a",
        uuid::Uuid::new_v4().simple()
    ));

    let dl_resp = state
        .http
        .get(audio_url)
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(120))
        .send()
        .await;
    let Ok(up) = dl_resp else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "拉取 B 站音频流失败" })),
        )
            .into_response();
    };
    if !up.status().is_success() {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("拉取 B 站音频流失败: HTTP {}", up.status()) })),
        )
            .into_response();
    }

    let write_res: Result<()> = async {
        let mut out = tokio::fs::File::create(&tmp_path).await?;
        let mut stream = up.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let b = chunk?;
            out.write_all(&b).await?;
        }
        out.flush().await?;
        Ok(())
    }
    .await;

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("下载音频流失败: {}", e) })),
        )
            .into_response();
    }

    let (cover_jpeg, bili_lyrics) = tokio::join!(
        async {
            if cover_url.is_empty() {
                return None;
            }
            let url = if cover_url.starts_with("//") {
                format!("https:{}", cover_url)
            } else {
                cover_url.clone()
            };
            let ir = state
                .http
                .get(&url)
                .header("Referer", BILI_REFERER)
                .timeout(Duration::from_secs(20))
                .send()
                .await
                .ok()?;
            let raw = ir.bytes().await.ok()?;
            encode_cover_jpeg(&raw, Some(600), true).ok()
        },
        fetch_bili_lyrics_text(&state.http, &title)
    );

    let ffmpeg_bin = state.config.ffmpeg_bin.clone();
    let tmp_c = tmp_path.clone();
    let title_c = title.clone();
    let author_c = author.clone();

    let final_bytes = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
        let _ = remux_audio_file(&tmp_c, &ffmpeg_bin);
        let _ = write_audio_tags(
            &tmp_c,
            Some(&title_c),
            Some(&author_c),
            Some("Bilibili"),
            Some(&author_c),
            if bili_lyrics.trim().is_empty() { None } else { Some(&bili_lyrics) },
        );
        if let Some(ref cov) = cover_jpeg {
            let _ = write_audio_cover(&tmp_c, cov);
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

    let filename = format!("{} - {}.m4a", sanitize_bili_filename(&title), sanitize_bili_filename(&author));
    let encoded = utf8_percent_encode(&filename, NON_ALPHANUMERIC).to_string();
    let mut out = Response::new(Body::from(bytes));
    *out.status_mut() = StatusCode::OK;
    let h = out.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("audio/mp4"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename*=UTF-8''{}", encoded)) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    out
}
