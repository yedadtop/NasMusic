use crate::audio_tags::{encode_cover_jpeg, read_embedded_lyrics, write_audio_cover, write_audio_tags};
use crate::db::now_str;
use crate::netease;
use crate::state::AppState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use base64::Engine;
use regex::Regex;
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;
use zhconv::{zhconv, Variant};

const MIN_MATCH_SCORE: f64 = 0.5;
const MIN_LYRIC_LENGTH: usize = 50;
const SYNCED_BONUS: f64 = 0.05;

const NOISE_WORDS: &[&str] = &[
    "完整版", "滚动歌词", "动态歌词", "歌词版", "无损", "高音质", "纯享", "原唱", "翻唱", "伴奏",
    "现场版", "官方", "MV", "音频", "合集",
];

pub fn to_simplified(text: &str) -> String {
    zhconv(text, Variant::ZhHans)
}

fn normalize_text(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    static BRACKET_RE: OnceLock<Regex> = OnceLock::new();
    static NON_WORD_RE: OnceLock<Regex> = OnceLock::new();

    let s = to_simplified(text).to_lowercase();
    let s = BRACKET_RE
        .get_or_init(|| Regex::new(r"[\(（\[【][^\)）\]】]*[\)）\]】]").unwrap())
        .replace_all(&s, "");
    NON_WORD_RE
        .get_or_init(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap())
        .replace_all(&s, "")
        .to_string()
}

/// 类似 Python difflib.SequenceMatcher.ratio() 的序列相似度（基于 LCS，准确且无外部依赖）
fn similarity_ratio(a: &str, b: &str) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let (m, n) = (ca.len(), cb.len());
    if m == 0 || n == 0 {
        return 0.0;
    }
    let mut prev = vec![0usize; n + 1];
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        for j in 1..=n {
            if ca[i - 1] == cb[j - 1] {
                curr[j] = prev[j - 1] + 1;
            } else {
                curr[j] = prev[j].max(curr[j - 1]);
            }
        }
        std::mem::swap(&mut prev, &mut curr);
        curr.fill(0);
    }
    let lcs = prev[n];
    (2.0 * lcs as f64) / ((m + n) as f64)
}

fn artist_ratio(artist: &str, candidate: &str) -> f64 {
    if artist.is_empty() || candidate.is_empty() {
        return 0.0;
    }
    static SPLIT_RE: OnceLock<Regex> = OnceLock::new();
    let want = normalize_text(artist);
    let re = SPLIT_RE.get_or_init(|| Regex::new(r"(?i)[/、,，&;；]|\bfeat\.?\b|\bft\.?\b").unwrap());
    re.split(candidate)
        .map(normalize_text)
        .filter(|p| !p.is_empty())
        .map(|p| similarity_ratio(&want, &p))
        .fold(0.0f64, f64::max)
}

fn score_candidate(title: &str, artist: &str, cand_title: &str, cand_artist: &str, synced: bool) -> f64 {
    let ts = similarity_ratio(&normalize_text(title), &normalize_text(cand_title));
    let mut score = if !artist.is_empty() && !cand_artist.is_empty() {
        ts * 0.65 + artist_ratio(artist, cand_artist) * 0.35
    } else {
        ts
    };
    if synced {
        score += SYNCED_BONUS;
    }
    score.min(1.0)
}

#[derive(Debug, Clone)]
pub struct ParsedBiliTitle {
    pub song_name: String,
    pub artist_name: String,
    pub original_title: String,
}

/// 完整对齐原 Python clean_bilibili_title
pub fn clean_bilibili_title(title: &str) -> ParsedBiliTitle {
    let original_title = title.trim().to_string();
    if original_title.is_empty() {
        return ParsedBiliTitle {
            song_name: String::new(),
            artist_name: String::new(),
            original_title,
        };
    }

    static RE_BRACKET1: OnceLock<Regex> = OnceLock::new();
    static RE_BRACKET2: OnceLock<Regex> = OnceLock::new();
    static RE_QUOTE_EN: OnceLock<Regex> = OnceLock::new();
    static RE_QUOTE_CN: OnceLock<Regex> = OnceLock::new();
    static RE_GUHAO: OnceLock<Regex> = OnceLock::new();
    static RE_DASH: OnceLock<Regex> = OnceLock::new();
    static RE_DASH_SPLIT: OnceLock<Regex> = OnceLock::new();
    static RE_SPACES: OnceLock<Regex> = OnceLock::new();

    let first_line = original_title.lines().next().unwrap_or("").trim();
    let cleaned = RE_BRACKET1
        .get_or_init(|| Regex::new(r"【[^】]*】").unwrap())
        .replace_all(first_line, "");
    let cleaned = RE_BRACKET2
        .get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap())
        .replace_all(&cleaned, "");
    let cleaned = RE_QUOTE_EN
        .get_or_init(|| Regex::new(r#""[^"]*""#).unwrap())
        .replace_all(&cleaned, "");
    let cleaned = RE_QUOTE_CN
        .get_or_init(|| Regex::new(r"[‘“「『][^’”」』]*[’”」』]").unwrap())
        .replace_all(&cleaned, "");
    let cleaned = cleaned.trim().to_string();

    let mut song_name = String::new();
    let mut artist_name = String::new();

    let possible_tags = [
        "无损音质", "4K", "高清", "HQ", "SQ", "flac", "mp3", "wav", "录音", "现场", "live", "LIVE",
        "翻唱", "cover", "COVER",
    ];

    if let Some(caps) = RE_GUHAO
        .get_or_init(|| Regex::new(r"《([^》]+)》").unwrap())
        .captures(&cleaned)
    {
        if let (Some(full), Some(inner)) = (caps.get(0), caps.get(1)) {
            song_name = inner.as_str().trim().to_string();
            let before = cleaned[..full.start()].trim();
            let after = cleaned[full.end()..].trim();

            if !after.is_empty() {
                if let Some(dc) = RE_DASH
                    .get_or_init(|| Regex::new(r"^[-–—~]\s*(.+)$").unwrap())
                    .captures(after)
                {
                    if let Some(cand_m) = dc.get(1) {
                        let cand = cand_m.as_str().trim();
                        if !possible_tags.iter().any(|t| cand.contains(t)) {
                            artist_name = cand.to_string();
                        }
                    }
                } else if !possible_tags.iter().any(|t| after.contains(t))
                    && (before.is_empty() || after.chars().count() > 3)
                {
                    artist_name = after.to_string();
                }
            }

            if !artist_name.is_empty() && NOISE_WORDS.iter().any(|w| artist_name.contains(w)) {
                artist_name.clear();
            }
            if artist_name.is_empty() && !before.is_empty() {
                artist_name = before.to_string();
            }
        }
    }

    if song_name.is_empty() {
        let parts: Vec<&str> = RE_DASH_SPLIT
            .get_or_init(|| Regex::new(r"[-–—~]").unwrap())
            .split(&cleaned)
            .collect();
        if parts.len() >= 2 {
            song_name = parts[0].trim().trim_matches('"').to_string();
            artist_name = parts[1..].join("-").trim().to_string();
        } else {
            song_name = cleaned;
        }
    }

    let sp = RE_SPACES.get_or_init(|| Regex::new(r"\s+").unwrap());
    song_name = sp
        .replace_all(&song_name, " ")
        .trim()
        .trim_matches(&[' ', '｜', '|', '·', ',', '，', '、'][..])
        .to_string();
    artist_name = sp
        .replace_all(&artist_name, " ")
        .trim()
        .trim_matches(&[' ', '-', '–', '—', '~', '｜', '|', '·', ',', '，', '、', '\'', '"', '‘', '’', '“', '”'][..])
        .to_string();

    if !artist_name.is_empty() && NOISE_WORDS.iter().any(|w| artist_name.contains(w)) {
        artist_name.clear();
    }

    ParsedBiliTitle {
        song_name,
        artist_name,
        original_title,
    }
}

#[derive(Debug, Clone)]
pub struct LyricFetchResult {
    pub success: bool,
    pub lyrics: String,
    pub message: String,
    pub source: Option<String>,
    pub matched_track: Option<String>,
    pub matched_artist: Option<String>,
    pub album: Option<String>,
}

async fn fetch_lyrics_qq(http: &reqwest::Client, track_name: &str, artist_name: &str) -> LyricFetchResult {
    let keyword = format!("{} {}", track_name, artist_name).trim().to_string();
    let resp = http
        .get("https://c.y.qq.com/soso/fcgi-bin/client_search_cp")
        .header("Referer", "https://y.qq.com/")
        .query(&[
            ("w", keyword.as_str()),
            ("format", "json"),
            ("p", "1"),
            ("n", "10"),
        ])
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;

    let Ok(r) = resp else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐请求失败".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };
    let Ok(data) = r.json::<Value>().await else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐响应解析失败".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };

    let songs = data
        .pointer("/data/song/list")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut best: Option<(String, String, String, String, f64)> = None;
    for s in songs {
        let mid = s.get("songmid").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let title = s.get("songname").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let album = s.get("albumname").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let artist = s
            .get("singer")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.get("name").and_then(|n| n.as_str()))
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_default();
        let sc = score_candidate(track_name, artist_name, &title, &artist, true);
        if best.as_ref().map(|b| sc > b.4).unwrap_or(true) {
            best = Some((mid, title, artist, album, sc));
        }
    }

    let Some((songmid, m_title, m_artist, m_album, sc)) = best else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐未找到匹配结果".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };

    if sc < MIN_MATCH_SCORE || songmid.is_empty() {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐匹配度过低".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    }

    let lyr_resp = http
        .get("https://c.y.qq.com/lyric/fcgi-bin/fcg_query_lyric_new.fcg")
        .header("Referer", "https://y.qq.com/")
        .query(&[
            ("songmid", songmid.as_str()),
            ("format", "json"),
            ("nobase64", "1"),
            ("g_tk", "5381"),
        ])
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;

    let Ok(lr) = lyr_resp else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐歌词请求失败".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };
    let Ok(ldata) = lr.json::<Value>().await else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐歌词解析失败".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };

    let mut lyric = ldata
        .get("lyric")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    if !lyric.is_empty() && !lyric.starts_with('[') {
        if let Ok(decoded_bytes) = base64::engine::general_purpose::STANDARD.decode(&lyric) {
            if let Ok(decoded) = String::from_utf8(decoded_bytes) {
                if decoded.trim().starts_with('[') {
                    lyric = decoded.trim().to_string();
                }
            }
        }
    }

    if lyric.chars().count() < MIN_LYRIC_LENGTH {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "QQ音乐歌词内容无效".to_string(),
            source: Some("qq".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    }

    LyricFetchResult {
        success: true,
        lyrics: to_simplified(&lyric),
        message: "成功获取歌词".to_string(),
        source: Some("qq".to_string()),
        matched_track: Some(m_title),
        matched_artist: Some(m_artist),
        album: Some(m_album),
    }
}

async fn fetch_lyrics_lrclib(http: &reqwest::Client, track_name: &str, artist_name: &str) -> LyricFetchResult {
    let mut query = vec![("track_name", track_name)];
    if !artist_name.is_empty() {
        query.push(("artist_name", artist_name));
    }

    let resp = http
        .get("https://lrclib.net/api/search")
        .query(&query)
        .timeout(std::time::Duration::from_secs(10))
        .send()
        .await;

    let Ok(r) = resp else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "请求歌词接口失败".to_string(),
            source: Some("lrclib".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };
    let Ok(items) = r.json::<Vec<Value>>().await else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "未找到匹配的歌词".to_string(),
            source: Some("lrclib".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };

    let mut best: Option<(String, String, String, String, f64)> = None;
    for item in items {
        let synced = item.get("syncedLyrics").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
        let plain = item.get("plainLyrics").and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty());
        let Some(raw) = synced.or(plain) else {
            continue;
        };
        let title = item.get("trackName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let artist = item.get("artistName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let album = item.get("albumName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let sc = score_candidate(track_name, artist_name, &title, &artist, synced.is_some());
        if best.as_ref().map(|b| sc > b.4).unwrap_or(true) {
            best = Some((raw.to_string(), title, artist, album, sc));
        }
    }

    let Some((raw_lyr, m_title, m_artist, m_album, sc)) = best else {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "未找到匹配的歌词".to_string(),
            source: Some("lrclib".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    };

    if sc < MIN_MATCH_SCORE || raw_lyr.trim().chars().count() < MIN_LYRIC_LENGTH {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "未找到匹配的歌词".to_string(),
            source: Some("lrclib".to_string()),
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    }

    LyricFetchResult {
        success: true,
        lyrics: to_simplified(&raw_lyr),
        message: "成功获取歌词".to_string(),
        source: Some("lrclib".to_string()),
        matched_track: Some(m_title),
        matched_artist: Some(m_artist),
        album: Some(m_album),
    }
}

pub async fn fetch_lyrics_unified(http: &reqwest::Client, track_name: &str, artist_name: &str) -> LyricFetchResult {
    if track_name.trim().is_empty() {
        return LyricFetchResult {
            success: false,
            lyrics: String::new(),
            message: "歌曲名称不能为空".to_string(),
            source: None,
            matched_track: None,
            matched_artist: None,
            album: None,
        };
    }
    let qq = fetch_lyrics_qq(http, track_name, artist_name).await;
    if qq.success {
        return qq;
    }
    fetch_lyrics_lrclib(http, track_name, artist_name).await
}

/// 单曲封面刮削核心逻辑（iTunes 1000x1000）
async fn scrape_cover_for_track(state: &AppState, track_id: i64) -> (bool, String) {
    let info: Option<(String, String, String, Option<String>)> = {
        let Ok(conn) = state.db.get() else {
            return (false, "数据库错误".to_string());
        };
        conn.query_row(
            "SELECT t.title, a.name, t.file_path, t.cover_thumbnail
             FROM library_track t JOIN library_artist a ON t.artist_id = a.id
             WHERE t.id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten()
    };

    let Some((title, artist_name, file_path, cover_thumb)) = info else {
        return (false, "歌曲不存在".to_string());
    };
    if cover_thumb.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
        return (false, "歌曲已有封面，已跳过刮削。".to_string());
    }

    let term = format!("{} {}", title, artist_name).trim().to_string();
    let resp = state
        .http
        .get("https://itunes.apple.com/search")
        .query(&[
            ("term", term.as_str()),
            ("media", "music"),
            ("entity", "song"),
            ("limit", "1"),
        ])
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await;

    let Ok(r) = resp else {
        return (false, "iTunes 接口请求失败".to_string());
    };
    let Ok(data) = r.json::<Value>().await else {
        return (false, "iTunes 响应解析失败".to_string());
    };

    let Some(artwork) = data
        .pointer("/results/0/artworkUrl100")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        return (false, "iTunes 未找到匹配的封面。".to_string());
    };

    let high_res = artwork.replace("100x100bb.jpg", "1000x1000bb.jpg");
    let Ok(img_resp) = state
        .http
        .get(&high_res)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    else {
        return (false, "封面图片下载失败".to_string());
    };
    let Ok(bytes) = img_resp.bytes().await else {
        return (false, "封面图片读取失败".to_string());
    };

    let media_dir = state.config.media_dir.clone();
    let db = state.db.clone();
    let img_vec = bytes.to_vec();
    let fp = PathBuf::from(file_path);

    let res = tokio::task::spawn_blocking(move || -> Result<(), String> {
        let covers_dir = media_dir.join("covers").join("tracks");
        let _ = fs::create_dir_all(&covers_dir);
        let rel = format!("covers/tracks/track_{}_cover.jpg", track_id);
        fs::write(media_dir.join(&rel), &img_vec).map_err(|e| e.to_string())?;
        if let Ok(conn) = db.get() {
            let _ = conn.execute(
                "UPDATE library_track SET cover_thumbnail = ?1 WHERE id = ?2",
                params![rel, track_id],
            );
        }
        if fp.is_file() {
            let _ = write_audio_cover(&fp, &img_vec);
        }
        Ok(())
    })
    .await;

    match res {
        Ok(Ok(())) => (true, "成功通过 iTunes 获取并原图嵌入高清封面！".to_string()),
        Ok(Err(e)) => (false, format!("保存封面失败: {}", e)),
        Err(e) => (false, format!("任务异常: {}", e)),
    }
}

/// 单曲歌词刮削核心逻辑（本地内嵌优先 → QQ 音乐 → LRCLIB）
async fn scrape_lyrics_for_track(state: &AppState, track_id: i64) -> (bool, String, Option<String>) {
    let info: Option<(String, String, String, Option<String>)> = {
        let Ok(conn) = state.db.get() else {
            return (false, "数据库错误".to_string(), None);
        };
        conn.query_row(
            "SELECT t.title, a.name, t.file_path, t.lyrics
             FROM library_track t JOIN library_artist a ON t.artist_id = a.id
             WHERE t.id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()
        .ok()
        .flatten()
    };

    let Some((raw_title, raw_artist, file_path, cur_lyrics)) = info else {
        return (false, "歌曲不存在".to_string(), None);
    };

    if cur_lyrics.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
        return (false, "歌曲已有歌词，已跳过刮削。".to_string(), None);
    }

    // 1. 先尝试从本地物理音频文件恢复内嵌歌词
    let fp_clone = PathBuf::from(&file_path);
    let local_lyr = tokio::task::spawn_blocking(move || read_embedded_lyrics(&fp_clone))
        .await
        .ok()
        .flatten();
    if let Some(l) = local_lyr {
        let simp = to_simplified(&l);
        if let Ok(conn) = state.db.get() {
            let _ = conn.execute(
                "UPDATE library_track SET lyrics = ?1 WHERE id = ?2",
                params![simp, track_id],
            );
        }
        return (true, "已从本地物理文件恢复歌词".to_string(), Some("local".to_string()));
    }

    // 2. B 站标题清洗
    static BILI_RE: OnceLock<Regex> = OnceLock::new();
    let mut title = raw_title.trim().to_string();
    let mut artist = raw_artist.trim().to_string();
    if BILI_RE
        .get_or_init(|| Regex::new(r"[《》【】｜]").unwrap())
        .is_match(&title)
    {
        let parsed = clean_bilibili_title(&title);
        if !parsed.song_name.is_empty() {
            title = parsed.song_name;
            if !parsed.artist_name.is_empty() {
                artist = parsed.artist_name;
            }
        }
    }

    if title.is_empty() {
        return (false, "歌曲缺少标题，无法进行搜索。".to_string(), None);
    }

    // 3. 在线查询（QQ 音乐优先，LRCLIB 兜底）
    let res = fetch_lyrics_unified(&state.http, &title, &artist).await;
    if !res.success {
        return (false, res.message, None);
    }

    if let Ok(conn) = state.db.get() {
        let _ = conn.execute(
            "UPDATE library_track SET lyrics = ?1 WHERE id = ?2",
            params![res.lyrics, track_id],
        );
    }

    // 回写音频文件
    let fp = PathBuf::from(file_path);
    let lyr_copy = res.lyrics.clone();
    let _ = tokio::task::spawn_blocking(move || {
        if fp.is_file() {
            let _ = write_audio_tags(&fp, None, None, None, None, Some(&lyr_copy));
        }
    })
    .await;

    (true, "成功刮削并嵌入歌词！".to_string(), res.source)
}

/// GET /api/scraper/track/{id}/scrape/
pub async fn get_track_cover_status(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT title, cover_thumbnail FROM library_track WHERE id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((title, cov)) = row else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };
    let cover_url = cov
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("/media/{}", s.trim_start_matches('/')));
    let has_cover = cover_url.is_some();
    Json(json!({
        "track_id": track_id,
        "track_title": title,
        "has_cover": has_cover,
        "cover_url": cover_url
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct SingleScrapeBody {
    /// true 时强制重新刮削且不写入文件/数据库，仅返回预览数据供前端确认后再保存
    pub preview: Option<bool>,
    pub title: Option<String>,
    pub artist_name: Option<String>,
}

fn clean_query_title_artist(raw_title: &str, raw_artist: &str) -> (String, String) {
    static BILI_RE: OnceLock<Regex> = OnceLock::new();
    let mut title = raw_title.trim().to_string();
    let mut artist = raw_artist.trim().to_string();
    if BILI_RE
        .get_or_init(|| Regex::new(r"[《》【】｜]").unwrap())
        .is_match(&title)
    {
        let parsed = clean_bilibili_title(&title);
        if !parsed.song_name.is_empty() {
            title = parsed.song_name;
            if !parsed.artist_name.is_empty() {
                artist = parsed.artist_name;
            }
        }
    }
    (title, artist)
}

/// 预览模式抓取多张高清候选封面（iTunes 1000x1000 + 网易云 800x800），绝不写盘/写库
async fn preview_cover_candidates(
    state: &AppState,
    raw_title: &str,
    raw_artist: &str,
) -> Vec<Value> {
    let (title, artist) = clean_query_title_artist(raw_title, raw_artist);
    if title.is_empty() {
        return Vec::new();
    }
    let term = format!("{} {}", title, artist).trim().to_string();

    // 并发查 iTunes 与网易云候选封面链接
    let (itunes_urls, netease_urls) = tokio::join!(
        async {
            let mut list: Vec<(String, String, String)> = Vec::new();
            let Ok(resp) = state
                .http
                .get("https://itunes.apple.com/search")
                .query(&[
                    ("term", term.as_str()),
                    ("media", "music"),
                    ("entity", "song"),
                    ("limit", "5"),
                ])
                .timeout(std::time::Duration::from_secs(8))
                .send()
                .await
            else {
                return list;
            };
            let Ok(data) = resp.json::<Value>().await else {
                return list;
            };
            if let Some(arr) = data.get("results").and_then(|v| v.as_array()) {
                for item in arr {
                    let Some(art) = item
                        .get("artworkUrl100")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let hi = art.replace("100x100bb.jpg", "1000x1000bb.jpg");
                    if list.iter().any(|x| x.0 == hi) {
                        continue;
                    }
                    let cname = item
                        .get("collectionName")
                        .or_else(|| item.get("trackName"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    list.push((hi, "iTunes".to_string(), cname));
                    if list.len() >= 3 {
                        break;
                    }
                }
            }
            list
        },
        async {
            let mut list: Vec<(String, String, String)> = Vec::new();
            let Ok(res) = netease::search_songs(state, &term, 1, 5).await else {
                return list;
            };
            let Some(songs) = res.get("results").and_then(|v| v.as_array()) else {
                return list;
            };
            for s in songs {
                let cov = s
                    .get("track_cover")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if cov.is_empty() {
                    continue;
                }
                let hi = if cov.contains('?') {
                    cov
                } else {
                    format!("{}?param=800y800", cov)
                };
                if list.iter().any(|x| x.0 == hi) {
                    continue;
                }
                let album = s.get("album_title").and_then(|v| v.as_str()).unwrap_or("");
                let stitle = s.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let label = if !album.is_empty() { album } else { stitle }.to_string();
                list.push((hi, "网易云".to_string(), label));
                if list.len() >= 2 {
                    break;
                }
            }
            list
        }
    );

    // 合并候选（优先 iTunes 高清，辅以网易云，最多 4 张），并发拉取并转为 base64 供前端无跨域直览
    let mut targets: Vec<(String, String, String)> = Vec::new();
    for item in itunes_urls.into_iter().chain(netease_urls.into_iter()) {
        if targets.len() >= 4 {
            break;
        }
        if !targets.iter().any(|x| x.0 == item.0) {
            targets.push(item);
        }
    }

    let mut handles = Vec::new();
    for (url, source, label) in targets {
        let http = state.http_stateless.clone();
        handles.push(tokio::spawn(async move {
            let resp = http
                .get(&url)
                .timeout(std::time::Duration::from_secs(12))
                .send()
                .await
                .ok()?;
            if !resp.status().is_success() {
                return None;
            }
            let raw = resp.bytes().await.ok()?.to_vec();
            if raw.len() < 1024 {
                return None;
            }
            let jpeg = tokio::task::spawn_blocking(move || encode_cover_jpeg(&raw, Some(800), true))
                .await
                .ok()?
                .ok()?;
            let b64 = base64::engine::general_purpose::STANDARD.encode(&jpeg);
            Some(json!({
                "data_url": format!("data:image/jpeg;base64,{}", b64),
                "source": source,
                "label": label,
                "size_kb": (jpeg.len() + 1023) / 1024
            }))
        }));
    }

    let mut out = Vec::new();
    for h in handles {
        if let Ok(Some(v)) = h.await {
            out.push(v);
        }
    }
    out
}

/// POST /api/scraper/track/{id}/scrape/
pub async fn post_track_scrape_cover(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
    payload: Option<Json<SingleScrapeBody>>,
) -> Response {
    let req_body = payload.map(|j| j.0).unwrap_or_default();
    let is_preview = req_body.preview.unwrap_or(false);

    let before: Option<(String, String, bool)> = state.db.get().ok().and_then(|conn| {
        conn.query_row(
            "SELECT t.title, a.name, t.cover_thumbnail
             FROM library_track t JOIN library_artist a ON t.artist_id = a.id
             WHERE t.id = ?1",
            params![track_id],
            |r| {
                let t: String = r.get(0)?;
                let a: String = r.get(1)?;
                let c: Option<String> = r.get(2)?;
                Ok((t, a, c.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)))
            },
        )
        .optional()
        .ok()
        .flatten()
    });
    let Some((db_title, db_artist, had_before)) = before else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };

    if is_preview {
        let q_title = req_body
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&db_title);
        let q_artist = req_body
            .artist_name
            .as_deref()
            .map(str::trim)
            .unwrap_or(&db_artist);

        let candidates = preview_cover_candidates(&state, q_title, q_artist).await;
        if candidates.is_empty() {
            return Json(json!({
                "track_id": track_id,
                "preview": true,
                "success": false,
                "message": "未找到匹配的在线封面，可尝试微调歌名或歌手后重试",
                "candidates": []
            }))
            .into_response();
        }
        return Json(json!({
            "track_id": track_id,
            "preview": true,
            "success": true,
            "message": format!("已找到 {} 张候选封面，确认后点击保存即可生效", candidates.len()),
            "cover_data_url": candidates[0]["data_url"],
            "candidates": candidates
        }))
        .into_response();
    }

    let (success, message) = scrape_cover_for_track(&state, track_id).await;
    let has_after: bool = state
        .db
        .get()
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT cover_thumbnail FROM library_track WHERE id = ?1",
                params![track_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
        })
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);

    let body = json!({
        "track_id": track_id,
        "track_title": db_title,
        "success": success,
        "message": message,
        "had_cover_before": had_before,
        "has_cover_after": has_after
    });
    if success {
        (StatusCode::OK, Json(body)).into_response()
    } else {
        (StatusCode::NOT_FOUND, Json(body)).into_response()
    }
}

#[derive(Deserialize)]
pub struct BatchScrapeBody {
    pub task_id: Option<i64>,
    pub mode: Option<String>,
}

/// POST /api/scraper/batch/scrape/
pub async fn batch_scrape_cover(
    State(state): State<AppState>,
    Json(body): Json<BatchScrapeBody>,
) -> Response {
    let Some(mut task_id) = body.task_id else {
        return (StatusCode::BAD_REQUEST, Json(json!({"message": "缺少 task_id 参数"}))).into_response();
    };
    let mode = body.mode.unwrap_or_else(|| "incremental".to_string());
    if mode != "full" && mode != "incremental" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"message": "mode 参数必须是 'full' 或 'incremental'"})),
        )
            .into_response();
    }

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let status_opt: Option<String> = conn
        .query_row(
            "SELECT status FROM scanner_scantask WHERE id = ?1",
            params![task_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(st) = status_opt else {
        return (StatusCode::NOT_FOUND, Json(json!({"message": "任务不存在"}))).into_response();
    };

    if st == "pending" || st == "running" {
        let existing: Option<String> = conn
            .query_row(
                "SELECT status FROM scanner_scantask WHERE target_path LIKE 'scrape_cover_%' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if matches!(existing.as_deref(), Some("pending") | Some("running")) {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"message": "补全封面任务已在运行中，请等待完成"})),
            )
                .into_response();
        }
        let now = now_str();
        let _ = conn.execute(
            "INSERT INTO scanner_scantask (status, target_path, total_files, processed_files, added_count, updated_count, deleted_count, current_file, error_message, result_summary, created_at, updated_at)
             VALUES ('pending', ?1, 0, 0, 0, 0, 0, '', '', NULL, ?2, ?2)",
            params![format!("scrape_cover_{}", task_id), now],
        );
        task_id = conn.last_insert_rowid();
    }

    let state_c = state.clone();
    let mode_c = mode.clone();
    tokio::spawn(async move {
        let rows: Vec<(i64, String, String, Option<String>)> = state_c
            .db
            .get()
            .ok()
            .and_then(|conn| {
                let sql = if mode_c == "incremental" {
                    "SELECT id, title, file_path, cover_thumbnail FROM library_track WHERE cover_thumbnail IS NULL OR cover_thumbnail = ''"
                } else {
                    "SELECT id, title, file_path, cover_thumbnail FROM library_track"
                };
                conn.prepare(sql).ok().and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                        .ok()
                        .map(|rs| rs.flatten().collect())
                })
            })
            .unwrap_or_default();

        let mut to_scrape = Vec::new();
        let mut skipped_cover = 0usize;
        let mut skipped_missing = 0usize;

        for (id, title, fp, cov) in rows {
            if cov.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                skipped_cover += 1;
                continue;
            }
            if !std::path::Path::new(&fp).is_file() {
                skipped_missing += 1;
                continue;
            }
            to_scrape.push((id, title, fp));
        }

        if let Ok(conn) = state_c.db.get() {
            let _ = conn.execute(
                "UPDATE scanner_scantask SET total_files = ?1, processed_files = 0, status = 'running', updated_at = ?2 WHERE id = ?3",
                params![to_scrape.len() as i64, now_str(), task_id],
            );
        }

        let mut success_list = Vec::new();
        let mut failed_list = Vec::new();

        for (id, title, fp) in &to_scrape {
            if let Ok(conn) = state_c.db.get() {
                let _ = conn.execute(
                    "UPDATE scanner_scantask SET current_file = ?1, updated_at = ?2 WHERE id = ?3",
                    params![fp, now_str(), task_id],
                );
            }
            let (ok, msg) = scrape_cover_for_track(&state_c, *id).await;
            if ok {
                success_list.push(json!({"track_id": id, "title": title, "message": msg}));
            } else {
                failed_list.push(json!({"track_id": id, "title": title, "message": msg}));
            }
            if let Ok(conn) = state_c.db.get() {
                let _ = conn.execute(
                    "UPDATE scanner_scantask SET processed_files = ?1, updated_at = ?2 WHERE id = ?3",
                    params![(success_list.len() + failed_list.len()) as i64, now_str(), task_id],
                );
            }
        }

        let summary = json!({
            "mode": mode_c,
            "total": to_scrape.len(),
            "success_count": success_list.len(),
            "failed_count": failed_list.len(),
            "skipped_cover": skipped_cover,
            "skipped_file_not_exist": skipped_missing,
            "success_list": success_list,
            "failed_list": failed_list
        });

        if let Ok(conn) = state_c.db.get() {
            let _ = conn.execute(
                "UPDATE scanner_scantask SET status = 'completed', current_file = '', result_summary = ?1, updated_at = ?2 WHERE id = ?3",
                params![summary.to_string(), now_str(), task_id],
            );
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(json!({
            "message": format!("批量刮削任务已在后台启动 (模式: {})", if mode == "full" { "全量" } else { "增量" }),
            "task_id": task_id,
            "mode": mode
        })),
    )
        .into_response()
}

/// GET /api/scraper/track/{id}/scrape_lyrics/
pub async fn get_track_lyrics_status(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
) -> Response {
    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"detail": "DB error"}))).into_response();
    };
    let row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT title, lyrics FROM library_track WHERE id = ?1",
            params![track_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .ok()
        .flatten();
    let Some((title, lyr)) = row else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };
    let len = lyr.as_deref().map(|s| s.chars().count()).unwrap_or(0);
    let has = lyr.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    Json(json!({
        "track_id": track_id,
        "track_title": title,
        "has_lyrics": has,
        "lyrics_length": len
    }))
    .into_response()
}

/// POST /api/scraper/track/{id}/scrape_lyrics/
pub async fn post_track_scrape_lyrics(
    State(state): State<AppState>,
    Path(track_id): Path<i64>,
    payload: Option<Json<SingleScrapeBody>>,
) -> Response {
    let req_body = payload.map(|j| j.0).unwrap_or_default();
    let is_preview = req_body.preview.unwrap_or(false);

    let before: Option<(String, String, bool)> = state.db.get().ok().and_then(|conn| {
        conn.query_row(
            "SELECT t.title, a.name, t.lyrics
             FROM library_track t JOIN library_artist a ON t.artist_id = a.id
             WHERE t.id = ?1",
            params![track_id],
            |r| {
                let t: String = r.get(0)?;
                let a: String = r.get(1)?;
                let l: Option<String> = r.get(2)?;
                Ok((t, a, l.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false)))
            },
        )
        .optional()
        .ok()
        .flatten()
    });
    let Some((db_title, db_artist, had_before)) = before else {
        return (StatusCode::NOT_FOUND, Json(json!({"detail": "Not found."}))).into_response();
    };

    if is_preview {
        let raw_t = req_body
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&db_title);
        let raw_a = req_body
            .artist_name
            .as_deref()
            .map(str::trim)
            .unwrap_or(&db_artist);
        let (title, artist) = clean_query_title_artist(raw_t, raw_a);
        if title.is_empty() {
            return Json(json!({
                "track_id": track_id,
                "preview": true,
                "success": false,
                "message": "歌曲标题为空，无法刮削歌词",
                "lyrics": ""
            }))
            .into_response();
        }
        let res = fetch_lyrics_unified(&state.http, &title, &artist).await;
        return Json(json!({
            "track_id": track_id,
            "preview": true,
            "success": res.success,
            "message": res.message,
            "lyrics": res.lyrics,
            "source": res.source,
            "matched_track": res.matched_track,
            "matched_artist": res.matched_artist,
            "album": res.album
        }))
        .into_response();
    }

    let (success, message, source) = scrape_lyrics_for_track(&state, track_id).await;
    let after_lyr: Option<String> = state
        .db
        .get()
        .ok()
        .and_then(|conn| {
            conn.query_row(
                "SELECT lyrics FROM library_track WHERE id = ?1",
                params![track_id],
                |r| r.get(0),
            )
            .ok()
            .flatten()
        });
    let has_after = after_lyr.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false);
    let len = after_lyr.as_deref().map(|s| s.chars().count()).unwrap_or(0);

    Json(json!({
        "track_id": track_id,
        "track_title": db_title,
        "success": success,
        "message": message,
        "source": source,
        "had_lyrics_before": had_before,
        "has_lyrics_after": has_after,
        "lyrics_length": len
    }))
    .into_response()
}

/// POST /api/scraper/batch/scrape_lyrics/
pub async fn batch_scrape_lyrics(
    State(state): State<AppState>,
    Json(body): Json<BatchScrapeBody>,
) -> Response {
    let Some(mut task_id) = body.task_id else {
        return (StatusCode::BAD_REQUEST, Json(json!({"message": "缺少 task_id 参数"}))).into_response();
    };
    let mode = body.mode.unwrap_or_else(|| "incremental".to_string());
    if mode != "full" && mode != "incremental" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"message": "mode 参数必须是 'full' 或 'incremental'"})),
        )
            .into_response();
    }

    let Ok(conn) = state.db.get() else {
        return (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({"message": "DB error"}))).into_response();
    };
    let status_opt: Option<String> = conn
        .query_row(
            "SELECT status FROM scanner_scantask WHERE id = ?1",
            params![task_id],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    let Some(st) = status_opt else {
        return (StatusCode::NOT_FOUND, Json(json!({"message": "任务不存在"}))).into_response();
    };

    if st == "pending" || st == "running" {
        let existing: Option<String> = conn
            .query_row(
                "SELECT status FROM scanner_scantask WHERE target_path LIKE 'scrape_lyrics_%' ORDER BY id DESC LIMIT 1",
                [],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten();
        if matches!(existing.as_deref(), Some("pending") | Some("running")) {
            return (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({"message": "补全歌词任务已在运行中，请等待完成"})),
            )
                .into_response();
        }
        let now = now_str();
        let _ = conn.execute(
            "INSERT INTO scanner_scantask (status, target_path, total_files, processed_files, added_count, updated_count, deleted_count, current_file, error_message, result_summary, created_at, updated_at)
             VALUES ('pending', ?1, 0, 0, 0, 0, 0, '', '', NULL, ?2, ?2)",
            params![format!("scrape_lyrics_{}", task_id), now],
        );
        task_id = conn.last_insert_rowid();
    }

    let state_c = state.clone();
    let mode_c = mode.clone();
    tokio::spawn(async move {
        let rows: Vec<(i64, String, String, Option<String>)> = state_c
            .db
            .get()
            .ok()
            .and_then(|conn| {
                let sql = if mode_c == "incremental" {
                    "SELECT id, title, file_path, lyrics FROM library_track WHERE lyrics IS NULL OR lyrics = ''"
                } else {
                    "SELECT id, title, file_path, lyrics FROM library_track"
                };
                conn.prepare(sql).ok().and_then(|mut s| {
                    s.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                        .ok()
                        .map(|rs| rs.flatten().collect())
                })
            })
            .unwrap_or_default();

        let mut to_scrape = Vec::new();
        let mut skipped_lyrics = 0usize;
        let mut skipped_missing = 0usize;

        for (id, title, fp, lyr) in rows {
            if lyr.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false) {
                skipped_lyrics += 1;
                continue;
            }
            if !std::path::Path::new(&fp).is_file() {
                skipped_missing += 1;
                continue;
            }
            to_scrape.push((id, title, fp));
        }

        if let Ok(conn) = state_c.db.get() {
            let _ = conn.execute(
                "UPDATE scanner_scantask SET total_files = ?1, processed_files = 0, status = 'running', updated_at = ?2 WHERE id = ?3",
                params![to_scrape.len() as i64, now_str(), task_id],
            );
        }

        let mut success_list = Vec::new();
        let mut failed_list = Vec::new();

        for (id, title, fp) in &to_scrape {
            if let Ok(conn) = state_c.db.get() {
                let _ = conn.execute(
                    "UPDATE scanner_scantask SET current_file = ?1, updated_at = ?2 WHERE id = ?3",
                    params![fp, now_str(), task_id],
                );
            }
            let (ok, msg, src) = scrape_lyrics_for_track(&state_c, *id).await;
            if ok {
                success_list.push(json!({"track_id": id, "title": title, "message": msg, "source": src}));
            } else {
                failed_list.push(json!({"track_id": id, "title": title, "message": msg}));
            }
            if let Ok(conn) = state_c.db.get() {
                let _ = conn.execute(
                    "UPDATE scanner_scantask SET processed_files = ?1, updated_at = ?2 WHERE id = ?3",
                    params![(success_list.len() + failed_list.len()) as i64, now_str(), task_id],
                );
            }
        }

        let summary = json!({
            "mode": mode_c,
            "total": to_scrape.len(),
            "success_count": success_list.len(),
            "failed_count": failed_list.len(),
            "skipped_lyrics": skipped_lyrics,
            "skipped_file_not_exist": skipped_missing,
            "success_list": success_list,
            "failed_list": failed_list
        });

        if let Ok(conn) = state_c.db.get() {
            let _ = conn.execute(
                "UPDATE scanner_scantask SET status = 'completed', current_file = '', result_summary = ?1, updated_at = ?2 WHERE id = ?3",
                params![summary.to_string(), now_str(), task_id],
            );
        }
    });

    (
        StatusCode::ACCEPTED,
        Json(json!({
            "message": format!("批量歌词刮削任务已在后台启动 (模式: {})", if mode == "full" { "全量" } else { "增量" }),
            "task_id": task_id,
            "mode": mode
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
pub struct LyricsSearchQuery {
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
}

/// GET /api/scraper/lyrics/search/
pub async fn lyrics_search(
    State(state): State<AppState>,
    Query(q): Query<LyricsSearchQuery>,
) -> Response {
    let track_name = q.track_name.unwrap_or_default().trim().to_string();
    let artist_name = q.artist_name.unwrap_or_default().trim().to_string();
    if track_name.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "缺少必需参数: track_name" })),
        )
            .into_response();
    }
    let res = fetch_lyrics_unified(&state.http, &track_name, &artist_name).await;
    Json(json!({
        "track_name": track_name,
        "artist_name": artist_name,
        "success": res.success,
        "message": res.message,
        "lyrics": res.lyrics,
        "source": res.source,
        "matched_track": res.matched_track,
        "matched_artist": res.matched_artist,
        "album": res.album
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BiliTitleBody {
    pub title: Option<String>,
}

/// POST /api/scraper/lyrics/bilibili/parse/
pub async fn bilibili_title_parse(Json(body): Json<BiliTitleBody>) -> Response {
    let title = body.title.unwrap_or_default();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "缺少必需参数: title" })),
        )
            .into_response();
    }
    let parsed = clean_bilibili_title(&title);
    Json(json!({
        "original_title": parsed.original_title,
        "song_name": parsed.song_name,
        "artist_name": parsed.artist_name,
        "message": "解析成功"
    }))
    .into_response()
}

/// POST /api/scraper/lyrics/bilibili/ （无需令牌）
pub async fn bilibili_lyrics(
    State(state): State<AppState>,
    Json(body): Json<BiliTitleBody>,
) -> Response {
    let title = body.title.unwrap_or_default();
    if title.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "message": "缺少必需参数: title" })),
        )
            .into_response();
    }
    let parsed = clean_bilibili_title(&title);
    if parsed.song_name.is_empty() {
        return Json(json!({
            "success": false,
            "message": "无法从标题中提取歌名",
            "original_title": parsed.original_title,
            "song_name": "",
            "artist_name": "",
            "lyrics": ""
        }))
        .into_response();
    }

    let res = fetch_lyrics_unified(&state.http, &parsed.song_name, &parsed.artist_name).await;
    Json(json!({
        "success": res.success,
        "message": res.message,
        "original_title": parsed.original_title,
        "parsed_song_name": parsed.song_name,
        "parsed_artist_name": parsed.artist_name,
        "lyrics": res.lyrics,
        "source": res.source,
        "matched_track": res.matched_track,
        "matched_artist": res.matched_artist,
        "album": res.album
    }))
    .into_response()
}

/// 供导出/下载复用的统一歌词抓取（QQ 音乐优先 + LRCLIB 兜底）
pub async fn fetch_lyrics_for_track(http: &reqwest::Client, title: &str, artist: &str) -> String {
    let t = title.trim();
    if t.is_empty() {
        return String::new();
    }
    let res = fetch_lyrics_unified(http, t, artist.trim()).await;
    if res.success {
        res.lyrics
    } else {
        String::new()
    }
}

/// 供 B 站下载/导出复用的歌词抓取（先清洗 B 站视频标题，再走统一歌词引擎）
pub async fn fetch_bili_lyrics_text(http: &reqwest::Client, raw_title: &str) -> String {
    let parsed = clean_bilibili_title(raw_title);
    if parsed.song_name.is_empty() {
        return String::new();
    }
    let res = fetch_lyrics_unified(http, &parsed.song_name, &parsed.artist_name).await;
    if res.success {
        res.lyrics
    } else {
        String::new()
    }
}
