use crate::online_config::load_netease_cookie;
use crate::routes::scraper::to_simplified;
use crate::state::AppState;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyInit};
use anyhow::{anyhow, Result};
use md5::{Digest, Md5};
use qrcode::{render::svg, QrCode};
use rand::Rng;
use regex::Regex;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, COOKIE, REFERER, USER_AGENT};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;
use std::time::Duration;

type Aes128EcbEnc = ecb::Encryptor<aes::Aes128>;
type Aes128EcbDec = ecb::Decryptor<aes::Aes128>;

const EAPI_KEY: &[u8] = b"e82ckenh8dichen8";
const EAPI_DOMAIN: &str = "https://interface.music.163.com";

/// 固定榜单 ID：飙升榜、新歌榜、热歌榜
pub const TOPLISTS: &[(&str, &str)] = &[
    ("19723756", "飙升榜"),
    ("3779629", "新歌榜"),
    ("3778678", "热歌榜"),
];

fn device_id() -> &'static str {
    static DID: OnceLock<String> = OnceLock::new();
    DID.get_or_init(|| {
        let mut rng = rand::thread_rng();
        let bytes: Vec<u8> = (0..16).map(|_| rng.gen::<u8>()).collect();
        hex::encode_upper(bytes)
    })
}

fn random_hex(bytes: usize) -> String {
    let mut rng = rand::thread_rng();
    let b: Vec<u8> = (0..bytes).map(|_| rng.gen::<u8>()).collect();
    hex::encode(b)
}

fn parse_cookie_map(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for part in raw.split(';') {
        if let Some((k, v)) = part.trim().split_once('=') {
            let k = k.trim();
            let v = v.trim();
            if !k.is_empty() && !v.is_empty() {
                map.insert(k.to_string(), v.to_string());
            }
        }
    }
    map
}

fn merge_set_cookies(existing: &str, set_cookies: &[String]) -> String {
    let mut map = parse_cookie_map(existing);
    for sc in set_cookies {
        if let Some(first) = sc.split(';').next() {
            if let Some((k, v)) = first.trim().split_once('=') {
                let k = k.trim();
                let v = v.trim();
                if !k.is_empty() && !v.is_empty() {
                    map.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
    // 优先输出关键字段
    let mut parts: Vec<String> = Vec::new();
    for key in ["MUSIC_U", "__csrf", "NMTID", "MUSIC_A"] {
        if let Some(v) = map.remove(key) {
            parts.push(format!("{}={}", key, v));
        }
    }
    for (k, v) in map {
        if !matches!(
            k.to_lowercase().as_str(),
            "max-age" | "expires" | "path" | "domain" | "httponly" | "secure" | "samesite"
        ) {
            parts.push(format!("{}={}", k, v));
        }
    }
    parts.join("; ")
}

fn aes_ecb_encrypt_hex(plaintext: &[u8]) -> String {
    let cipher = Aes128EcbEnc::new(EAPI_KEY.into());
    let mut buf = vec![0u8; plaintext.len() + 16];
    buf[..plaintext.len()].copy_from_slice(plaintext);
    let ct = cipher
        .encrypt_padded_mut::<Pkcs7>(&mut buf, plaintext.len())
        .expect("aes-128-ecb pkcs7 encrypt");
    hex::encode_upper(ct)
}

fn aes_ecb_decrypt_bytes(ciphertext: &[u8]) -> Option<Vec<u8>> {
    let cipher = Aes128EcbDec::new(EAPI_KEY.into());
    let mut buf = ciphertext.to_vec();
    let pt = cipher.decrypt_padded_mut::<Pkcs7>(&mut buf).ok()?;
    Some(pt.to_vec())
}

fn eapi_encrypt(uri: &str, data: &Value) -> String {
    let text = serde_json::to_string(data).unwrap_or_else(|_| "{}".to_string());
    let message = format!("nobody{}use{}md5forencrypt", uri, text);
    let digest = format!("{:x}", Md5::digest(message.as_bytes()));
    let payload = format!("{}-36cd479b6b5-{}-36cd479b6b5-{}", uri, text, digest);
    aes_ecb_encrypt_hex(payload.as_bytes())
}

pub fn load_cookie_from_db(state: &AppState) -> String {
    state
        .db
        .get()
        .ok()
        .map(|conn| load_netease_cookie(&conn))
        .unwrap_or_default()
}

/// 发起网易云 EAPI 请求（返回 JSON 与 Set-Cookie 列表）
pub async fn eapi_request(
    state: &AppState,
    uri: &str,
    mut data: Value,
    cookie_override: Option<&str>,
) -> Result<(Value, Vec<String>)> {
    let cookie_raw = match cookie_override {
        Some(c) => c.to_string(),
        None => load_cookie_from_db(state),
    };
    let mut cookie_map = parse_cookie_map(&cookie_raw);
    let now_ms = chrono::Utc::now().timestamp_millis();
    let now_secs = (now_ms / 1000).to_string();
    let csrf = cookie_map.get("__csrf").cloned().unwrap_or_default();

    let mut header_obj = serde_json::Map::new();
    header_obj.insert("osver".to_string(), json!("Microsoft-Windows-10-Professional-build-19045-64bit"));
    header_obj.insert("deviceId".to_string(), json!(device_id()));
    header_obj.insert("os".to_string(), json!("pc"));
    header_obj.insert("appver".to_string(), json!("3.0.18.203152"));
    header_obj.insert("versioncode".to_string(), json!("140"));
    header_obj.insert("mobilename".to_string(), json!(""));
    header_obj.insert("buildver".to_string(), json!(now_secs));
    header_obj.insert("resolution".to_string(), json!("1920x1080"));
    header_obj.insert("__csrf".to_string(), json!(csrf.clone()));
    header_obj.insert("channel".to_string(), json!("netease"));
    header_obj.insert(
        "requestId".to_string(),
        json!(format!("{}_{:04}", now_ms, rand::random::<u16>() % 1000)),
    );

    if let Some(music_u) = cookie_map.get("MUSIC_U") {
        header_obj.insert("MUSIC_U".to_string(), json!(music_u));
    }
    if let Some(music_a) = cookie_map.get("MUSIC_A") {
        header_obj.insert("MUSIC_A".to_string(), json!(music_a));
    }

    if !uri.contains("login") {
        cookie_map
            .entry("NMTID".to_string())
            .or_insert_with(|| random_hex(8));
    }

    let mut cookie_parts: Vec<String> = Vec::new();
    for (k, v) in &header_obj {
        if let Some(s) = v.as_str() {
            if !s.is_empty() {
                cookie_parts.push(format!("{}={}", k, s));
            }
        }
    }
    for (k, v) in &cookie_map {
        if !header_obj.contains_key(k) {
            cookie_parts.push(format!("{}={}", k, v));
        }
    }
    let cookie_header = cookie_parts.join("; ");

    if let Some(obj) = data.as_object_mut() {
        obj.insert("header".to_string(), Value::Object(header_obj));
        obj.insert("e_r".to_string(), json!(false));
    }

    let params_hex = eapi_encrypt(uri, &data);
    let eapi_path = uri.replacen("/api/", "/eapi/", 1);
    let url = format!("{}{}", EAPI_DOMAIN, eapi_path);

    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; WOW64) AppleWebKit/537.36 (KHTML, like Gecko) Safari/537.36 Chrome/91.0.4472.164 NeteaseMusicDesktop/3.0.18.203152"),
    );
    headers.insert(REFERER, HeaderValue::from_static("https://music.163.com"));
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/x-www-form-urlencoded"),
    );
    if let Ok(hv) = HeaderValue::from_str(&cookie_header) {
        headers.insert(COOKIE, hv);
    }
    headers.insert("X-Real-IP", HeaderValue::from_static("118.88.80.88"));
    headers.insert("X-Forwarded-For", HeaderValue::from_static("118.88.80.88"));

    let resp = state
        .http_stateless
        .post(&url)
        .headers(headers)
        .body(format!("params={}", params_hex))
        .timeout(Duration::from_secs(12))
        .send()
        .await?;

    let set_cookies: Vec<String> = resp
        .headers()
        .get_all(reqwest::header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok().map(|s| s.to_string()))
        .collect();

    let bytes = resp.bytes().await?;
    // 优先明文 JSON，若服务端仍返回加密字节则尝试 EAPI 解密
    let body: Value = match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(_) => {
            if let Some(dec) = aes_ecb_decrypt_bytes(&bytes) {
                serde_json::from_slice(&dec)
                    .map_err(|e| anyhow!("解析网易云解密响应失败: {}", e))?
            } else {
                let text = String::from_utf8_lossy(&bytes);
                return Err(anyhow!(
                    "网易云返回非 JSON 响应: {}",
                    text.chars().take(200).collect::<String>()
                ));
            }
        }
    };

    Ok((body, set_cookies))
}

/// 规范化文本用于本地库曲目匹配
pub fn norm_match_key(s: &str) -> String {
    static BRACKET_RE: OnceLock<Regex> = OnceLock::new();
    static NON_ALNUM_RE: OnceLock<Regex> = OnceLock::new();
    let s = to_simplified(s).to_lowercase();
    let s = BRACKET_RE
        .get_or_init(|| Regex::new(r"[\(（\[【][^\)）\]】]*[\)）\]】]").unwrap())
        .replace_all(&s, "");
    NON_ALNUM_RE
        .get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap())
        .replace_all(&s, "")
        .to_string()
}

pub struct LocalTrackIndex {
    /// norm_title -> Vec<(id, norm_artist, format)>
    by_title: HashMap<String, Vec<(i64, String, String)>>,
}

impl LocalTrackIndex {
    pub fn build(state: &AppState) -> Self {
        let mut by_title: HashMap<String, Vec<(i64, String, String)>> = HashMap::new();
        let Ok(conn) = state.db.get() else {
            return Self { by_title };
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT t.id, t.title, a.name, t.format
             FROM library_track t
             JOIN library_artist a ON t.artist_id = a.id",
        ) else {
            return Self { by_title };
        };
        if let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        }) {
            for row in rows.flatten() {
                let nt = norm_match_key(&row.1);
                if nt.is_empty() {
                    continue;
                }
                let na = norm_match_key(&row.2);
                by_title.entry(nt).or_default().push((row.0, na, row.3));
            }
        }
        Self { by_title }
    }

    pub fn find(&self, title: &str, artist: &str) -> Option<(i64, String)> {
        let nt = norm_match_key(title);
        let cands = self.by_title.get(&nt)?;
        let want_artists: Vec<String> = artist
            .split(|c| matches!(c, '/' | '、' | ',' | '，' | '&'))
            .map(norm_match_key)
            .filter(|s| !s.is_empty())
            .collect();

        if want_artists.is_empty() {
            return cands.first().map(|(id, _, fmt)| (*id, fmt.clone()));
        }

        // 优先匹配任一歌手包含关系
        for (id, na, fmt) in cands {
            if !na.is_empty()
                && want_artists
                    .iter()
                    .any(|wa| na.contains(wa.as_str()) || wa.contains(na.as_str()))
            {
                return Some((*id, fmt.clone()));
            }
        }
        None
    }
}

fn ensure_https(u: &str) -> String {
    if let Some(rest) = u.strip_prefix("http://") {
        format!("https://{}", rest)
    } else {
        u.to_string()
    }
}

fn format_netease_track(raw: &Value, local_idx: &LocalTrackIndex) -> Option<Value> {
    let id = raw.get("id").and_then(|v| v.as_i64())?;
    let title = raw
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if title.is_empty() {
        return None;
    }

    let artists_arr = raw
        .get("ar")
        .or_else(|| raw.get("artists"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let artist_names: Vec<String> = artists_arr
        .iter()
        .filter_map(|a| a.get("name").and_then(|v| v.as_str()).map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    let artist_name = if artist_names.is_empty() {
        "未知歌手".to_string()
    } else {
        artist_names.join(" / ")
    };

    let album_obj = raw.get("al").or_else(|| raw.get("album"));
    let album_id = album_obj.and_then(|a| a.get("id")).and_then(|v| v.as_i64());
    let album_title = album_obj
        .and_then(|a| a.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let mut cover = album_obj
        .and_then(|a| a.get("picUrl"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if !cover.is_empty() {
        cover = ensure_https(&cover);
    }

    let duration_ms = raw
        .get("dt")
        .or_else(|| raw.get("duration"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let duration_sec = (duration_ms as f64) / 1000.0;

    let fee = raw.get("fee").and_then(|v| v.as_i64()).unwrap_or(0);
    let local_match = local_idx.find(&title, &artist_name);

    Some(json!({
        "id": format!("ncm_{}", id),
        "netease_id": id,
        "is_online": true,
        "source_platform": "netease",
        "title": title,
        "artist_name": artist_name,
        "artists": artist_names,
        "album_id": album_id,
        "album_title": album_title,
        "track_cover": cover,
        "duration": duration_sec,
        "duration_ms": duration_ms,
        "fee": fee,
        "local_track_id": local_match.as_ref().map(|(lid, _)| *lid),
        "local_format": local_match.as_ref().map(|(_, fmt)| fmt.clone()),
    }))
}

// ==================== 账号与扫码登录 ====================

pub async fn qr_create(state: &AppState) -> Result<Value> {
    let (body, _) = eapi_request(state, "/api/login/qrcode/unikey", json!({ "type": 3 }), Some("")).await?;
    let unikey = body
        .get("unikey")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow!("获取网易云二维码 key 失败: {}", body))?;

    let qr_url = format!("https://music.163.com/login?codekey={}", unikey);
    let code = QrCode::new(qr_url.as_bytes()).map_err(|e| anyhow!("生成二维码失败: {}", e))?;
    let qr_svg = code
        .render::<svg::Color>()
        .min_dimensions(200, 200)
        .dark_color(svg::Color("#1d1d1f"))
        .light_color(svg::Color("#ffffff"))
        .quiet_zone(true)
        .build();

    Ok(json!({
        "unikey": unikey,
        "qr_url": qr_url,
        "qr_svg": qr_svg,
    }))
}

pub async fn qr_check(state: &AppState, key: &str) -> Result<(Value, Option<String>)> {
    let (body, set_cookies) = eapi_request(
        state,
        "/api/login/qrcode/client/login",
        json!({ "key": key, "type": 3 }),
        Some(""),
    )
    .await?;

    let code = body.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
    let message = body
        .get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let merged_cookie = if code == 803 && !set_cookies.is_empty() {
        Some(merge_set_cookies("", &set_cookies))
    } else {
        None
    };

    Ok((
        json!({
            "code": code,
            "message": message,
            "nickname": body.get("nickname").and_then(|v| v.as_str()),
            "avatar": body.get("avatarUrl").and_then(|v| v.as_str()).map(ensure_https),
        }),
        merged_cookie,
    ))
}

pub async fn account_status(state: &AppState) -> Value {
    let cookie = load_cookie_from_db(state);
    if !cookie.contains("MUSIC_U=") {
        return json!({
            "logged_in": false,
            "has_cookie": !cookie.is_empty(),
        });
    }

    match eapi_request(state, "/api/nuser/account/get", json!({}), Some(&cookie)).await {
        Ok((body, _)) => {
            let profile = body.get("profile");
            let account = body.get("account");
            let logged_in = profile.map(|p| p.is_object()).unwrap_or(false);
            if !logged_in {
                return json!({
                    "logged_in": false,
                    "has_cookie": true,
                    "expired": true,
                });
            }
            let nickname = profile
                .and_then(|p| p.get("nickname"))
                .and_then(|v| v.as_str())
                .unwrap_or("网易云用户");
            let avatar = profile
                .and_then(|p| p.get("avatarUrl"))
                .and_then(|v| v.as_str())
                .map(ensure_https)
                .unwrap_or_default();
            let user_id = profile
                .and_then(|p| p.get("userId"))
                .and_then(|v| v.as_i64())
                .or_else(|| account.and_then(|a| a.get("id")).and_then(|v| v.as_i64()));
            let vip_type = profile
                .and_then(|p| p.get("vipType"))
                .and_then(|v| v.as_i64())
                .or_else(|| account.and_then(|a| a.get("vipType")).and_then(|v| v.as_i64()))
                .unwrap_or(0);
            json!({
                "logged_in": true,
                "has_cookie": true,
                "user_id": user_id,
                "nickname": nickname,
                "avatar": avatar,
                "vip_type": vip_type,
            })
        }
        Err(e) => {
            tracing::warn!("检查网易云账号状态失败: {}", e);
            json!({
                "logged_in": false,
                "has_cookie": true,
                "error": e.to_string(),
            })
        }
    }
}

// ==================== 发现页 / 详情 / 搜索 / 歌词 / 音频直链 ====================

async fn fetch_daily_songs(state: &AppState, local_idx: &LocalTrackIndex) -> Vec<Value> {
    let cookie = load_cookie_from_db(state);
    if !cookie.contains("MUSIC_U=") {
        return Vec::new();
    }
    match eapi_request(
        state,
        "/api/v3/discovery/recommend/songs",
        json!({}),
        Some(&cookie),
    )
    .await
    {
        Ok((body, _)) => body
            .pointer("/data/dailySongs")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(20)
                    .filter_map(|item| format_netease_track(item, local_idx))
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            tracing::warn!("获取每日推荐失败: {}", e);
            Vec::new()
        }
    }
}

async fn fetch_personalized_playlists(state: &AppState) -> Vec<Value> {
    match eapi_request(
        state,
        "/api/personalized/playlist",
        json!({ "limit": 12, "total": true, "n": 1000 }),
        None,
    )
    .await
    {
        Ok((body, _)) => body
            .get("result")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(12)
                    .filter_map(|p| {
                        let id = p.get("id")?.as_i64()?;
                        let name = p.get("name")?.as_str()?;
                        let cover = p
                            .get("picUrl")
                            .and_then(|v| v.as_str())
                            .map(ensure_https)
                            .unwrap_or_default();
                        let play_count = p.get("playCount").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
                        let track_count = p.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0);
                        Some(json!({
                            "id": id,
                            "name": name,
                            "cover": cover,
                            "play_count": play_count,
                            "track_count": track_count,
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            tracing::warn!("获取推荐歌单失败: {}", e);
            Vec::new()
        }
    }
}

async fn fetch_new_albums(state: &AppState) -> Vec<Value> {
    match eapi_request(
        state,
        "/api/album/new",
        json!({ "area": "ALL", "limit": 12, "offset": 0, "total": true }),
        None,
    )
    .await
    {
        Ok((body, _)) => body
            .get("albums")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(12)
                    .filter_map(|a| {
                        let id = a.get("id")?.as_i64()?;
                        let name = a.get("name")?.as_str()?;
                        let artist_name = a
                            .get("artist")
                            .and_then(|ar| ar.get("name"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("未知歌手");
                        let cover = a
                            .get("picUrl")
                            .and_then(|v| v.as_str())
                            .map(ensure_https)
                            .unwrap_or_default();
                        let publish_time = a.get("publishTime").and_then(|v| v.as_i64()).unwrap_or(0);
                        Some(json!({
                            "id": id,
                            "name": name,
                            "artist_name": artist_name,
                            "cover": cover,
                            "publish_time": publish_time,
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            tracing::warn!("获取新碟上架失败: {}", e);
            Vec::new()
        }
    }
}

async fn fetch_new_songs(state: &AppState, local_idx: &LocalTrackIndex) -> Vec<Value> {
    match eapi_request(
        state,
        "/api/v1/discovery/new/songs",
        json!({ "areaId": 0, "total": true }),
        None,
    )
    .await
    {
        Ok((body, _)) => body
            .get("data")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .take(15)
                    .filter_map(|s| format_netease_track(s, local_idx))
                    .collect()
            })
            .unwrap_or_default(),
        Err(e) => {
            tracing::warn!("获取推荐新歌失败: {}", e);
            Vec::new()
        }
    }
}

async fn fetch_playlist_tracks_raw(
    state: &AppState,
    playlist_id: i64,
    limit: usize,
) -> Result<(Value, Vec<Value>)> {
    let (body, _) = eapi_request(
        state,
        "/api/v6/playlist/detail",
        json!({ "id": playlist_id, "n": 100000, "s": 8 }),
        None,
    )
    .await?;

    let pl = body
        .get("playlist")
        .cloned()
        .ok_or_else(|| anyhow!("获取歌单详情失败"))?;

    let mut tracks = pl
        .get("tracks")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // 若 tracks 被截断（未登录时网易云常只返回前 10~20 首），通过 trackIds + song/detail 补全
    let track_ids: Vec<i64> = pl
        .get("trackIds")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|x| x.get("id").and_then(|v| v.as_i64()))
                .take(limit)
                .collect()
        })
        .unwrap_or_default();

    if track_ids.len() > tracks.len() && !track_ids.is_empty() {
        let c_param: Vec<Value> = track_ids.iter().map(|id| json!({ "id": id })).collect();
        if let Ok((detail_body, _)) = eapi_request(
            state,
            "/api/v3/song/detail",
            json!({ "c": serde_json::to_string(&c_param).unwrap_or_default() }),
            None,
        )
        .await
        {
            if let Some(songs) = detail_body.get("songs").and_then(|v| v.as_array()) {
                if songs.len() > tracks.len() {
                    tracks = songs.clone();
                }
            }
        }
    }

    tracks.truncate(limit);
    Ok((pl, tracks))
}

async fn fetch_toplists(state: &AppState, local_idx: &LocalTrackIndex) -> Vec<Value> {
    let futs = TOPLISTS.iter().map(|&(id_str, label)| async move {
        let id: i64 = id_str.parse().unwrap_or(0);
        match fetch_playlist_tracks_raw(state, id, 12).await {
            Ok((pl, raw_tracks)) => {
                let tracks: Vec<Value> = raw_tracks
                    .iter()
                    .filter_map(|t| format_netease_track(t, local_idx))
                    .collect();
                let cover = pl
                    .get("coverImgUrl")
                    .and_then(|v| v.as_str())
                    .map(ensure_https)
                    .unwrap_or_default();
                Some(json!({
                    "id": id,
                    "name": label,
                    "cover": cover,
                    "tracks": tracks,
                }))
            }
            Err(e) => {
                tracing::warn!("获取榜单 {} 失败: {}", label, e);
                None
            }
        }
    });
    futures::future::join_all(futs)
        .await
        .into_iter()
        .flatten()
        .collect()
}

/// 刷新列表中的本地曲目命中状态（避免使用缓存时丢失刚入库的新歌标记）
fn enrich_tracks_with_local(tracks: &mut [Value], local_idx: &LocalTrackIndex) {
    for t in tracks.iter_mut() {
        let title = t.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let artist = t.get("artist_name").and_then(|v| v.as_str()).unwrap_or("");
        if let Some((lid, fmt)) = local_idx.find(title, artist) {
            t["local_track_id"] = json!(lid);
            t["local_format"] = json!(fmt);
        } else {
            t["local_track_id"] = Value::Null;
            t["local_format"] = Value::Null;
        }
    }
}

pub async fn discover_home(state: &AppState) -> Value {
    let local_idx = LocalTrackIndex::build(state);
    let has_login = load_cookie_from_db(state).contains("MUSIC_U=");
    let cache_key = if has_login {
        "discover_home_auth"
    } else {
        "discover_home_anon"
    };

    if let Some(mut cached) = AppState::get_cached(&state.discover_cache, cache_key).await {
        // 每次返回前刷新本地库命中标记（耗时 < 1ms）
        if let Some(arr) = cached.get_mut("daily_songs").and_then(|v| v.as_array_mut()) {
            enrich_tracks_with_local(arr, &local_idx);
        }
        if let Some(arr) = cached.get_mut("new_songs").and_then(|v| v.as_array_mut()) {
            enrich_tracks_with_local(arr, &local_idx);
        }
        if let Some(lists) = cached.get_mut("toplists").and_then(|v| v.as_array_mut()) {
            for tl in lists.iter_mut() {
                if let Some(arr) = tl.get_mut("tracks").and_then(|v| v.as_array_mut()) {
                    enrich_tracks_with_local(arr, &local_idx);
                }
            }
        }
        return cached;
    }

    let (daily_songs, playlists, new_albums, toplists, new_songs) = tokio::join!(
        fetch_daily_songs(state, &local_idx),
        fetch_personalized_playlists(state),
        fetch_new_albums(state),
        fetch_toplists(state, &local_idx),
        fetch_new_songs(state, &local_idx),
    );

    let result = json!({
        "logged_in": has_login && !daily_songs.is_empty(),
        "daily_songs": daily_songs,
        "playlists": playlists,
        "new_albums": new_albums,
        "toplists": toplists,
        "new_songs": new_songs,
    });

    // 仅在至少拿到部分数据时写入 30 分钟缓存
    if !result["playlists"].as_array().map(|a| a.is_empty()).unwrap_or(true)
        || !result["new_songs"].as_array().map(|a| a.is_empty()).unwrap_or(true)
    {
        AppState::set_cached(&state.discover_cache, cache_key.to_string(), result.clone(), 1800)
            .await;
    }
    result
}

pub async fn playlist_detail(state: &AppState, playlist_id: i64) -> Result<Value> {
    let local_idx = LocalTrackIndex::build(state);
    let cache_key = format!("playlist_{}", playlist_id);
    if let Some(mut cached) = AppState::get_cached(&state.discover_cache, &cache_key).await {
        if let Some(arr) = cached.get_mut("tracks").and_then(|v| v.as_array_mut()) {
            enrich_tracks_with_local(arr, &local_idx);
        }
        return Ok(cached);
    }

    let (pl, raw_tracks) = fetch_playlist_tracks_raw(state, playlist_id, 100).await?;
    let tracks: Vec<Value> = raw_tracks
        .iter()
        .filter_map(|t| format_netease_track(t, &local_idx))
        .collect();

    let result = json!({
        "id": playlist_id,
        "type": "playlist",
        "name": pl.get("name").and_then(|v| v.as_str()).unwrap_or("未知歌单"),
        "description": pl.get("description").and_then(|v| v.as_str()).unwrap_or(""),
        "cover": pl.get("coverImgUrl").and_then(|v| v.as_str()).map(ensure_https).unwrap_or_default(),
        "creator": pl.pointer("/creator/nickname").and_then(|v| v.as_str()).unwrap_or(""),
        "play_count": pl.get("playCount").and_then(|v| v.as_i64()).unwrap_or(0),
        "track_count": pl.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(tracks.len() as i64),
        "tracks": tracks,
    });

    AppState::set_cached(&state.discover_cache, cache_key, result.clone(), 1800).await;
    Ok(result)
}

pub async fn album_detail(state: &AppState, album_id: i64) -> Result<Value> {
    let local_idx = LocalTrackIndex::build(state);
    let cache_key = format!("album_{}", album_id);
    if let Some(mut cached) = AppState::get_cached(&state.discover_cache, &cache_key).await {
        if let Some(arr) = cached.get_mut("tracks").and_then(|v| v.as_array_mut()) {
            enrich_tracks_with_local(arr, &local_idx);
        }
        return Ok(cached);
    }

    let uri = format!("/api/v1/album/{}", album_id);
    let (body, _) = eapi_request(state, &uri, json!({}), None).await?;
    let album = body
        .get("album")
        .ok_or_else(|| anyhow!("获取专辑详情失败"))?;
    let raw_songs = body
        .get("songs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let cover = album
        .get("picUrl")
        .and_then(|v| v.as_str())
        .map(ensure_https)
        .unwrap_or_default();

    let tracks: Vec<Value> = raw_songs
        .iter()
        .filter_map(|t| {
            let mut item = format_netease_track(t, &local_idx)?;
            if item.get("track_cover").and_then(|v| v.as_str()).unwrap_or("").is_empty() {
                item["track_cover"] = json!(cover);
            }
            Some(item)
        })
        .collect();

    let result = json!({
        "id": album_id,
        "type": "album",
        "name": album.get("name").and_then(|v| v.as_str()).unwrap_or("未知专辑"),
        "description": album.get("description").and_then(|v| v.as_str()).unwrap_or(""),
        "cover": cover,
        "artist_name": album.pointer("/artist/name").and_then(|v| v.as_str()).unwrap_or("未知歌手"),
        "publish_time": album.get("publishTime").and_then(|v| v.as_i64()).unwrap_or(0),
        "track_count": tracks.len(),
        "tracks": tracks,
    });

    AppState::set_cached(&state.discover_cache, cache_key, result.clone(), 1800).await;
    Ok(result)
}

pub async fn search_songs(state: &AppState, keyword: &str, page: u32, limit: u32) -> Result<Value> {
    let offset = page.saturating_sub(1) * limit;
    let (body, _) = eapi_request(
        state,
        "/api/cloudsearch/pc",
        json!({
            "s": keyword,
            "type": 1,
            "limit": limit,
            "offset": offset,
            "total": true
        }),
        None,
    )
    .await?;

    let local_idx = LocalTrackIndex::build(state);
    let raw_songs = body
        .pointer("/result/songs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let total = body
        .pointer("/result/songCount")
        .and_then(|v| v.as_i64())
        .unwrap_or(raw_songs.len() as i64);

    let results: Vec<Value> = raw_songs
        .iter()
        .filter_map(|s| format_netease_track(s, &local_idx))
        .collect();

    Ok(json!({
        "success": true,
        "keyword": keyword,
        "total": total,
        "page": page,
        "has_more": (offset as i64 + results.len() as i64) < total,
        "results": results,
    }))
}

/// 合并原歌词与翻译歌词（相同时间戳合并，适配 PlayerDetail.vue 的双语解析器）
fn merge_lrc_with_translation(main_lrc: &str, trans_lrc: &str) -> String {
    if trans_lrc.trim().is_empty() {
        return main_lrc.to_string();
    }
    static TAG_RE: OnceLock<Regex> = OnceLock::new();
    let re = TAG_RE.get_or_init(|| Regex::new(r"\[(\d{1,3}:\d{2}(?:[.:]\d{1,3})?)\]").unwrap());

    let mut by_ts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    let mut push_lines = |src: &str| {
        for line in src.lines() {
            let text = re.replace_all(line, "").trim().to_string();
            if text.is_empty() {
                continue;
            }
            for cap in re.captures_iter(line) {
                let ts = cap[1].to_string();
                if !by_ts.contains_key(&ts) {
                    order.push(ts.clone());
                }
                let list = by_ts.entry(ts).or_default();
                if !list.contains(&text) {
                    list.push(text.clone());
                }
            }
        }
    };

    push_lines(main_lrc);
    push_lines(trans_lrc);

    if order.is_empty() {
        return main_lrc.to_string();
    }

    let mut out = Vec::new();
    for ts in order {
        if let Some(lines) = by_ts.get(&ts) {
            for t in lines {
                out.push(format!("[{}]{}", ts, t));
            }
        }
    }
    out.join("\n")
}

pub async fn fetch_lyrics(state: &AppState, song_id: i64) -> Result<String> {
    let cache_key = format!("lyrics_{}", song_id);
    if let Some(cached) = AppState::get_cached(&state.discover_cache, &cache_key).await {
        if let Some(s) = cached.as_str() {
            return Ok(s.to_string());
        }
    }

    let (body, _) = eapi_request(
        state,
        "/api/song/lyric",
        json!({
            "id": song_id,
            "cp": false,
            "tv": 0,
            "lv": 0,
            "rv": 0,
            "kv": 0,
            "yv": 0,
            "ytv": 0,
            "yrv": 0
        }),
        None,
    )
    .await?;

    let main_lrc = body
        .pointer("/lrc/lyric")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let trans_lrc = body
        .pointer("/tlyric/lyric")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let merged = merge_lrc_with_translation(main_lrc, trans_lrc);

    AppState::set_cached(&state.discover_cache, cache_key, json!(merged), 3600).await;
    Ok(merged)
}

/// 网易云官方音频直链（严格排除试听片段）
pub async fn fetch_official_song_url(
    state: &AppState,
    song_id: i64,
    prefer_flac: bool,
) -> Option<(String, String, String)> {
    let level = if prefer_flac { "lossless" } else { "exhigh" };
    let (body, _) = eapi_request(
        state,
        "/api/song/enhance/player/url/v1",
        json!({
            "ids": format!("[{}]", song_id),
            "level": level,
            "encodeType": "flac"
        }),
        None,
    )
    .await
    .ok()?;

    let item = body.get("data")?.as_array()?.first()?;
    // 跳过 30 秒试听片段
    if item
        .get("freeTrialInfo")
        .map(|v| !v.is_null())
        .unwrap_or(false)
    {
        return None;
    }
    let url = item.get("url").and_then(|v| v.as_str())?;
    if url.is_empty() {
        return None;
    }
    let br = item.get("br").and_then(|v| v.as_i64()).unwrap_or(0);
    let ext = item
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("mp3")
        .to_lowercase();
    let quality = if ext == "flac" || br >= 700_000 {
        format!("无损 {}k", br / 1000)
    } else if br > 0 {
        format!("{}k", br / 1000)
    } else {
        "标准".to_string()
    };
    Some((ensure_https(url), quality, ext))
}
