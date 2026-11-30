use crate::audio_tags::{
    encode_cover_jpeg, parse_artists, read_audio_metadata, remux_audio_file, write_audio_cover,
    write_audio_tags,
};
use crate::db::{
    build_search_text, get_music_path, get_or_create_album, get_or_create_artist, now_iso,
    set_track_artists,
};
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
}

/// GET /api/scraper/bili/search/?keyword=...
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

    let (img_key, sub_key) = match get_wbi_keys(&state).await {
        Ok(k) => k,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "message": format!("B站搜索失败: {}", e) })),
            )
                .into_response();
        }
    };

    let qs = sign_wbi_params(
        vec![
            ("search_type".to_string(), "video".to_string()),
            ("keyword".to_string(), keyword.clone()),
            ("page".to_string(), "1".to_string()),
        ],
        &img_key,
        &sub_key,
    );
    let url = format!("https://api.bilibili.com/x/web-interface/wbi/search/type?{}", qs);

    let resp = state
        .http
        .get(&url)
        .header("Referer", BILI_REFERER)
        .timeout(Duration::from_secs(12))
        .send()
        .await;

    let Ok(r) = resp else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "B站搜索失败: 网络请求异常" })),
        )
            .into_response();
    };
    let Ok(data) = r.json::<Value>().await else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": "B站搜索失败: 响应解析异常" })),
        )
            .into_response();
    };

    if data.get("code").and_then(|v| v.as_i64()).unwrap_or(-1) != 0 {
        let msg = data.get("message").and_then(|v| v.as_str()).unwrap_or("风控拦截");
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "message": format!("B站搜索失败: {}", msg) })),
        )
            .into_response();
    }

    let list = data
        .pointer("/data/result")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let results: Vec<Value> = list
        .into_iter()
        .take(20)
        .map(|item| {
            let mut pic = item.get("pic").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if pic.starts_with("//") {
                pic = format!("https:{}", pic);
            }
            json!({
                "bvid": item.get("bvid").and_then(|v| v.as_str()).unwrap_or(""),
                "title": strip_html_tags(item.get("title").and_then(|v| v.as_str()).unwrap_or("")),
                "author": item.get("author").and_then(|v| v.as_str()).unwrap_or(""),
                "track_cover": pic,
                "duration": item.get("duration").and_then(|v| v.as_str()).unwrap_or(""),
            })
        })
        .collect();

    Json(json!({
        "success": true,
        "keyword": keyword,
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
    let audio_codec = best
        .get("id")
        .or_else(|| best.get("codecid"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let bandwidth = best.get("bandwidth").and_then(|v| v.as_i64()).unwrap_or(0);
    let audio_size = best.get("size").and_then(|v| v.as_i64()).unwrap_or(bandwidth);
    let bitrate = if bandwidth > 0 { (bandwidth + 500) / 1000 } else { 0 };

    Json(json!({
        "success": true,
        "bvid": bvid,
        "cid": cid,
        "audio_url": audio_url,
        "quality_desc": quality_desc(audio_codec),
        "audio_size": audio_size,
        "audio_codecid": audio_codec,
        "bitrate": bitrate
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BiliProxyQuery {
    pub url: Option<String>,
}

/// GET /api/scraper/bili/proxy/?url=...
pub async fn bili_proxy_stream(
    State(state): State<AppState>,
    Query(q): Query<BiliProxyQuery>,
    headers: HeaderMap,
) -> Response {
    let url = q.url.unwrap_or_default().trim().to_string();
    if url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "url 参数不能为空" })),
        )
            .into_response();
    }
    if !url.starts_with("https://") {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "无效的媒体URL" })),
        )
            .into_response();
    }

    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("bytes=0-");

    let upstream = state
        .http
        .get(&url)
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
    let ct = up
        .headers()
        .get(header::CONTENT_TYPE)
        .cloned()
        .unwrap_or_else(|| HeaderValue::from_static("audio/mp4"));
    let cl = up.headers().get(header::CONTENT_LENGTH).cloned();
    let cr = up.headers().get(header::CONTENT_RANGE).cloned();

    let stream = up.bytes_stream();
    let mut resp = Response::new(Body::from_stream(stream));
    *resp.status_mut() = status;
    let h = resp.headers_mut();
    h.insert(header::CONTENT_TYPE, ct);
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

    // 下载封面（失败不影响保存）
    let mut cover_jpeg: Option<Vec<u8>> = None;
    if !cover_url.is_empty() {
        if cover_url.starts_with("//") {
            cover_url = format!("https:{}", cover_url);
        }
        if let Ok(ir) = state
            .http
            .get(&cover_url)
            .header("Referer", BILI_REFERER)
            .timeout(Duration::from_secs(20))
            .send()
            .await
        {
            if let Ok(raw) = ir.bytes().await {
                if let Ok(sq) = encode_cover_jpeg(&raw, None, true) {
                    cover_jpeg = Some(sq);
                }
            }
        }
    }

    // 阻塞任务：ffmpeg remux + 写入标签与封面 + 入库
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
            None,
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
             VALUES (?1, ?2, '', ?3, ?4, 'm4a', ?5, ?6, ?7, '')",
            params![title_c, fp_str, cover_rel, duration, now_iso(), album_id, primary_artist_id],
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
