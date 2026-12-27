use crate::netease::{self, norm_match_key};
use crate::online_config::{default_sources, OnlineConfig};
use crate::routes::bilibili::{resolve_bvid_audio, search_bili_filtered};
use crate::state::AppState;
use md5::{Digest, Md5};
use rand::Rng;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE, REFERER, USER_AGENT};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct TrackQuery {
    pub netease_id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedAudio {
    pub source: String,
    pub source_name: String,
    pub url: String,
    pub quality: String,
    pub ext: String,
    pub referer: String,
    pub user_agent: String,
}

pub fn source_display_name(id: &str) -> String {
    default_sources()
        .into_iter()
        .find(|s| s.id == id)
        .map(|s| s.name)
        .unwrap_or_else(|| id.to_string())
}

fn bodian_device_id() -> &'static str {
    static DEV: OnceLock<String> = OnceLock::new();
    DEV.get_or_init(|| {
        let mut rng = rand::thread_rng();
        let n: u64 = rng.gen_range(10_000_000_000..99_999_999_999);
        n.to_string()
    })
}

/// 候选歌曲打分（歌名 + 歌手 + 时长综合匹配）
fn score_match(
    want_title: &str,
    want_artist: &str,
    want_dur_ms: i64,
    cand_title: &str,
    cand_artist: &str,
    cand_dur_ms: i64,
) -> f64 {
    let wt = norm_match_key(want_title);
    let ct = norm_match_key(cand_title);
    if wt.is_empty() || ct.is_empty() {
        return 0.0;
    }

    let title_score = if wt == ct {
        1.0
    } else if ct.contains(&wt) || wt.contains(&ct) {
        0.82
    } else {
        // 字符交集粗匹配
        let wset: HashSet<char> = wt.chars().collect();
        let cset: HashSet<char> = ct.chars().collect();
        let inter = wset.intersection(&cset).count() as f64;
        let denom = wset.len().max(cset.len()).max(1) as f64;
        (inter / denom) * 0.7
    };

    let artist_score = if want_artist.is_empty() || cand_artist.is_empty() {
        0.5
    } else {
        let ca = norm_match_key(cand_artist);
        let want_parts: Vec<String> = want_artist
            .split(|c| matches!(c, '/' | '、' | ',' | '，' | '&'))
            .map(norm_match_key)
            .filter(|s| !s.is_empty())
            .collect();
        if want_parts
            .iter()
            .any(|wa| ca == *wa || ca.contains(wa.as_str()) || wa.contains(ca.as_str()))
        {
            1.0
        } else {
            0.15
        }
    };

    let mut score = title_score * 0.65 + artist_score * 0.35;

    // 时长偏差惩罚（超过 15 秒大幅降权，防止匹配到 30s 片段或 1 小时循环）
    if want_dur_ms > 0 && cand_dur_ms > 0 {
        let diff_sec = (want_dur_ms - cand_dur_ms).abs() / 1000;
        if diff_sec <= 5 {
            score += 0.08;
        } else if diff_sec > 25 {
            score -= 0.25;
        }
    }

    score
}

fn infer_ext_from_url(url: &str, fallback: &str) -> String {
    let path = url.split('?').next().unwrap_or(url).to_lowercase();
    for ext in ["flac", "m4a", "mp3", "ogg", "aac", "wav"] {
        if path.ends_with(&format!(".{}", ext)) {
            return ext.to_string();
        }
    }
    fallback.to_string()
}

// ==================== 1. 网易云官方直链 ====================

async fn resolve_netease(
    state: &AppState,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    let id = q.netease_id?;
    let (url, quality, ext) = netease::fetch_official_song_url(state, id, prefer_flac).await?;
    Some(ResolvedAudio {
        source: "netease".to_string(),
        source_name: source_display_name("netease"),
        url,
        quality,
        ext,
        referer: "https://music.163.com/".to_string(),
        user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36".to_string(),
    })
}

// ==================== 2. 酷我搜索（波点 + 酷我共用） ====================

async fn search_kuwo_rid(state: &AppState, q: &TrackQuery) -> Option<String> {
    let kw = format!("{} {}", q.title, q.artist).trim().to_string();
    let url = format!(
        "http://search.kuwo.cn/r.s?&correct=1&vipver=1&stype=comprehensive&encoding=utf8&rformat=json&mobi=1&show_copyright_off=1&searchapi=6&all={}",
        percent_encoding::utf8_percent_encode(&kw, percent_encoding::NON_ALPHANUMERIC)
    );
    let resp = state
        .http_stateless
        .get(&url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?;
    let body: Value = resp.json().await.ok()?;
    let list = body
        .get("content")?
        .as_array()?
        .get(1)?
        .get("musicpage")?
        .get("abslist")?
        .as_array()?;

    let mut best: Option<(f64, String)> = None;
    for item in list.iter().take(12) {
        let rid_raw = item.get("MUSICRID").and_then(|v| v.as_str()).unwrap_or("");
        let rid = rid_raw.rsplit('_').next().unwrap_or("").to_string();
        if rid.is_empty() {
            continue;
        }
        let name = item.get("SONGNAME").and_then(|v| v.as_str()).unwrap_or("");
        let artist = item.get("ARTIST").and_then(|v| v.as_str()).unwrap_or("");
        let dur_ms = item
            .get("DURATION")
            .and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok()))
            })
            .unwrap_or(0)
            * 1000;
        let sc = score_match(&q.title, &q.artist, q.duration_ms, name, artist, dur_ms);
        if sc >= 0.45 && best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, rid));
        }
    }
    best.map(|(_, rid)| rid)
}

// ==================== 2a. 波点音乐 (bodian) ====================

fn bodian_sign_url(base_url: &str) -> String {
    let ts = chrono::Utc::now().timestamp_millis();
    let with_ts = format!("{}&timestamp={}", base_url, ts);
    let parsed = url::Url::parse(&with_ts).ok();
    let pathname = parsed.as_ref().map(|u| u.path()).unwrap_or("");
    let query_part = with_ts.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut chars: Vec<char> = query_part
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    chars.sort();
    let sorted: String = chars.into_iter().collect();
    let data = format!("kuwotest{}{}", sorted, pathname);
    let sign = format!("{:x}", Md5::digest(data.as_bytes()));
    format!("{}&sign={}", with_ts, sign)
}

async fn resolve_bodian(
    state: &AppState,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    let rid = search_kuwo_rid(state, q).await?;
    let devid = bodian_device_id();

    // 触发免广告标记（对照 UNM bodian.js）
    let mut ad_headers = HeaderMap::new();
    ad_headers.insert(USER_AGENT, HeaderValue::from_static("Dart/2.19 (dart:io)"));
    ad_headers.insert("plat", HeaderValue::from_static("ar"));
    ad_headers.insert("channel", HeaderValue::from_static("aliopen"));
    if let Ok(v) = HeaderValue::from_str(devid) {
        ad_headers.insert("devid", v);
    }
    ad_headers.insert("ver", HeaderValue::from_static("3.9.0"));
    ad_headers.insert(
        "qimei36",
        HeaderValue::from_static("1e9970cbcdc20a031dee9f37100017e1840e"),
    );
    ad_headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );

    let _ = state
        .http_stateless
        .post("http://bd-api.kuwo.cn/api/service/advert/watch?uid=-1&token=&timestamp=1724306124436&sign=15a676d66285117ad714e8c8371691da")
        .headers(ad_headers)
        .body(r#"{"type":5,"subType":5,"musicId":0,"adToken":""}"#)
        .timeout(Duration::from_secs(4))
        .send()
        .await;

    let br_candidates = if prefer_flac {
        vec![("2000kflac", "无损 FLAC", "flac"), ("320kmp3", "320k", "mp3")]
    } else {
        vec![("320kmp3", "320k", "mp3")]
    };

    for (br, label, def_ext) in br_candidates {
        let raw = format!(
            "http://bd-api.kuwo.cn/api/play/music/v2/audioUrl?&br={}&musicId={}",
            br, rid
        );
        let signed = bodian_sign_url(&raw);
        let mut h = HeaderMap::new();
        h.insert(USER_AGENT, HeaderValue::from_static("Dart/2.19 (dart:io)"));
        h.insert("plat", HeaderValue::from_static("ar"));
        h.insert("channel", HeaderValue::from_static("aliopen"));
        if let Ok(v) = HeaderValue::from_str(devid) {
            h.insert("devid", v);
        }
        h.insert("ver", HeaderValue::from_static("3.9.0"));
        h.insert("X-Forwarded-For", HeaderValue::from_static("1.0.1.114"));

        let Ok(resp) = state
            .http_stateless
            .get(&signed)
            .headers(h)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        let Ok(body) = resp.json::<Value>().await else {
            continue;
        };
        if body.get("code").and_then(|v| v.as_i64()) == Some(200) {
            if let Some(u) = body.pointer("/data/audioUrl").and_then(|v| v.as_str()) {
                if u.starts_with("http") {
                    let ext = infer_ext_from_url(u, def_ext);
                    return Some(ResolvedAudio {
                        source: "bodian".to_string(),
                        source_name: source_display_name("bodian"),
                        url: u.to_string(),
                        quality: label.to_string(),
                        ext,
                        referer: String::new(),
                        user_agent: "Dart/2.19 (dart:io)".to_string(),
                    });
                }
            }
        }
    }
    None
}

// ==================== 2b. 酷我音乐 (kuwo) ====================

async fn resolve_kuwo(state: &AppState, q: &TrackQuery) -> Option<ResolvedAudio> {
    let rid = search_kuwo_rid(state, q).await?;
    let url = format!(
        "http://antiserver.kuwo.cn/anti.s?type=convert_url&format=mp3&response=url&rid=MUSIC_{}",
        rid
    );
    let resp = state
        .http_stateless
        .get(&url)
        .header(USER_AGENT, "okhttp/3.10.0")
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    let text = resp.text().await.ok()?;
    let play_url = text
        .split_whitespace()
        .find(|s| s.starts_with("http"))?
        .trim_matches('"')
        .to_string();
    let ext = infer_ext_from_url(&play_url, "mp3");
    Some(ResolvedAudio {
        source: "kuwo".to_string(),
        source_name: source_display_name("kuwo"),
        url: play_url,
        quality: "标准 MP3".to_string(),
        ext,
        referer: String::new(),
        user_agent: "okhttp/3.10.0".to_string(),
    })
}

// ==================== 3. 酷狗音乐 (kugou) ====================

async fn resolve_kugou(
    state: &AppState,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    let kw = format!("{} {}", q.title, q.artist).trim().to_string();
    let search_url = format!(
        "http://mobilecdn.kugou.com/api/v3/search/song?keyword={}&page=1&pagesize=10",
        percent_encoding::utf8_percent_encode(&kw, percent_encoding::NON_ALPHANUMERIC)
    );
    let body: Value = state
        .http_stateless
        .get(&search_url)
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let list = body.pointer("/data/info")?.as_array()?;

    let mut best: Option<(f64, &Value)> = None;
    for item in list.iter().take(10) {
        let name = item.get("songname").and_then(|v| v.as_str()).unwrap_or("");
        let artist = item.get("singername").and_then(|v| v.as_str()).unwrap_or("");
        let dur_ms = item.get("duration").and_then(|v| v.as_i64()).unwrap_or(0) * 1000;
        let sc = score_match(&q.title, &q.artist, q.duration_ms, name, artist, dur_ms);
        if sc >= 0.45 && best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, item));
        }
    }
    let matched = best?.1;
    let album_id = matched
        .get("album_id")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let hashes: Vec<(&str, &str, &str)> = if prefer_flac {
        vec![("sqhash", "无损 FLAC", "flac"), ("320hash", "320k", "mp3"), ("hash", "128k", "mp3")]
    } else {
        vec![("320hash", "320k", "mp3"), ("hash", "128k", "mp3")]
    };

    for (field, label, def_ext) in hashes {
        let hash = matched.get(field).and_then(|v| v.as_str()).unwrap_or("");
        if hash.is_empty() {
            continue;
        }
        let key = format!("{:x}", Md5::digest(format!("{}kgcloudv2", hash).as_bytes()));
        let track_url = format!(
            "http://trackercdn.kugou.com/i/v2/?key={}&hash={}&appid=1005&pid=2&cmd=25&behavior=play&album_id={}",
            key, hash, album_id
        );
        let Ok(resp) = state
            .http_stateless
            .get(&track_url)
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        let Ok(jb) = resp.json::<Value>().await else {
            continue;
        };
        if let Some(u) = jb.pointer("/url/0").and_then(|v| v.as_str()) {
            if u.starts_with("http") {
                let ext = infer_ext_from_url(u, def_ext);
                return Some(ResolvedAudio {
                    source: "kugou".to_string(),
                    source_name: source_display_name("kugou"),
                    url: u.to_string(),
                    quality: label.to_string(),
                    ext,
                    referer: String::new(),
                    user_agent: "Mozilla/5.0".to_string(),
                });
            }
        }
    }
    None
}

// ==================== 4. 咪咕音乐 (migu) ====================

async fn resolve_migu(
    state: &AppState,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    let kw = format!("{} {}", q.title, q.artist).trim().to_string();
    let search_switch = r#"{"song":1,"album":0,"singer":0,"tagSong":1,"mvSong":0,"bestShow":1}"#;
    let mut headers = HeaderMap::new();
    headers.insert("origin", HeaderValue::from_static("https://h5.nf.migu.cn"));
    headers.insert(REFERER, HeaderValue::from_static("https://h5.nf.migu.cn/"));
    headers.insert("ua", HeaderValue::from_static("Android_migu"));
    headers.insert("version", HeaderValue::from_static("6.8.8"));
    headers.insert("channel", HeaderValue::from_static("014021I"));
    headers.insert("subchannel", HeaderValue::from_static("014021I"));

    let body: Value = state
        .http_stateless
        .get("https://c.musicapp.migu.cn/v1.0/content/search_all.do")
        .headers(headers)
        .query(&[
            ("text", kw.as_str()),
            ("pageNo", "1"),
            ("pageSize", "15"),
            ("isCopyright", "1"),
            ("sort", "1"),
            ("searchSwitch", search_switch),
        ])
        .timeout(Duration::from_secs(6))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;

    let list = body.pointer("/songResultData/result")?.as_array()?;
    let mut best: Option<(f64, String)> = None;
    for item in list.iter().take(12) {
        let id = item
            .get("id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let singers: Vec<&str> = item
            .get("singers")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|s| s.get("name").and_then(|v| v.as_str())).collect())
            .unwrap_or_default();
        let artist = singers.join("/");
        let sc = score_match(&q.title, &q.artist, q.duration_ms, name, &artist, 0);
        if sc >= 0.45 && best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, id));
        }
    }
    let song_id = best?.1;

    let formats: Vec<(&str, &str, &str)> = if prefer_flac {
        vec![("SQ", "无损 FLAC", "flac"), ("HQ", "320k", "mp3"), ("PQ", "128k", "mp3")]
    } else {
        vec![("HQ", "320k", "mp3"), ("PQ", "128k", "mp3")]
    };

    for (fmt, label, def_ext) in formats {
        let url = format!(
            "https://app.c.nf.migu.cn/MIGUM2.0/strategy/listen-url/v2.4?netType=01&resourceType=E&songId={}&toneFlag={}",
            song_id, fmt
        );
        let Ok(resp) = state
            .http_stateless
            .get(&url)
            .header("channel", "014000D")
            .header("token", "")
            .timeout(Duration::from_secs(5))
            .send()
            .await
        else {
            continue;
        };
        let Ok(jb) = resp.json::<Value>().await else {
            continue;
        };
        if let Some(u) = jb.pointer("/data/url").and_then(|v| v.as_str()) {
            if u.starts_with("http") {
                let ext = infer_ext_from_url(u, def_ext);
                return Some(ResolvedAudio {
                    source: "migu".to_string(),
                    source_name: source_display_name("migu"),
                    url: u.to_string(),
                    quality: label.to_string(),
                    ext,
                    referer: "https://h5.nf.migu.cn/".to_string(),
                    user_agent: "Mozilla/5.0".to_string(),
                });
            }
        }
    }
    None
}

// ==================== 5. GD Studio 聚合源 (pyncmd) ====================

async fn resolve_pyncmd(
    state: &AppState,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    let id = q.netease_id?;
    let brs = if prefer_flac {
        vec![("999", "无损", "flac"), ("320", "320k", "mp3")]
    } else {
        vec![("320", "320k", "mp3")]
    };
    for (br, label, def_ext) in brs {
        let url = format!(
            "https://music-api.gdstudio.xyz/api.php?types=url&source=netease&id={}&br={}",
            id, br
        );
        let Ok(resp) = state
            .http_stateless
            .get(&url)
            .timeout(Duration::from_secs(6))
            .send()
            .await
        else {
            continue;
        };
        let Ok(jb) = resp.json::<Value>().await else {
            continue;
        };
        let got_br = jb.get("br").and_then(|v| v.as_i64()).unwrap_or(0);
        if got_br > 0 {
            if let Some(u) = jb.get("url").and_then(|v| v.as_str()) {
                if u.starts_with("http") {
                    let ext = infer_ext_from_url(u, def_ext);
                    return Some(ResolvedAudio {
                        source: "pyncmd".to_string(),
                        source_name: source_display_name("pyncmd"),
                        url: u.to_string(),
                        quality: format!("{} ({}k)", label, got_br),
                        ext,
                        referer: String::new(),
                        user_agent: "Mozilla/5.0".to_string(),
                    });
                }
            }
        }
    }
    None
}

// ==================== 6. Bilibili（复用 WBI + 附加词/排除词/时长过滤） ====================

async fn resolve_bilibili(state: &AppState, q: &TrackQuery) -> Option<ResolvedAudio> {
    let kw = format!("{} {}", q.title, q.artist).trim().to_string();
    let outcome = search_bili_filtered(state, &kw, false).await.ok()?;
    let mut best: Option<(f64, String)> = None;
    for item in &outcome.results {
        let dur_ms = item.duration_secs.map(|s| (s as i64) * 1000).unwrap_or(0);
        let sc = score_match(
            &q.title,
            &q.artist,
            q.duration_ms,
            &item.title,
            &item.author,
            dur_ms,
        );
        if best.as_ref().map(|b| sc > b.0).unwrap_or(true) {
            best = Some((sc, item.bvid.clone()));
        }
    }
    let bvid = best?.1;
    let (audio_url, quality, _bitrate) = resolve_bvid_audio(state, &bvid).await.ok()?;
    Some(ResolvedAudio {
        source: "bilibili".to_string(),
        source_name: source_display_name("bilibili"),
        url: audio_url,
        quality,
        ext: "m4a".to_string(),
        referer: "https://www.bilibili.com/".to_string(),
        user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36".to_string(),
    })
}

async fn resolve_single_source(
    state: &AppState,
    source_id: &str,
    q: &TrackQuery,
    prefer_flac: bool,
) -> Option<ResolvedAudio> {
    match source_id {
        "netease" => resolve_netease(state, q, prefer_flac).await,
        "bodian" => resolve_bodian(state, q, prefer_flac).await,
        "kuwo" => resolve_kuwo(state, q).await,
        "kugou" => resolve_kugou(state, q, prefer_flac).await,
        "migu" => resolve_migu(state, q, prefer_flac).await,
        "pyncmd" => resolve_pyncmd(state, q, prefer_flac).await,
        "bilibili" => resolve_bilibili(state, q).await,
        _ => None,
    }
}

/// 按配置顺序解析可用音频源（支持 prefer_source 与 exclude 排除失败源）
pub async fn resolve_audio_chain(
    state: &AppState,
    cfg: &OnlineConfig,
    q: &TrackQuery,
    prefer_source: Option<&str>,
    exclude: &[String],
) -> (Option<ResolvedAudio>, Vec<String>) {
    let mut order: Vec<String> = Vec::new();
    if let Some(pref) = prefer_source {
        let p = pref.trim().to_lowercase();
        if !p.is_empty() && !exclude.iter().any(|e| e == &p) {
            order.push(p);
        }
    }
    for sid in cfg.enabled_source_ids() {
        if !exclude.iter().any(|e| e == &sid) && !order.contains(&sid) {
            order.push(sid);
        }
    }

    let mut tried = Vec::new();
    for sid in order {
        tried.push(sid.clone());
        let res = tokio::time::timeout(
            Duration::from_secs(9),
            resolve_single_source(state, &sid, q, cfg.prefer_flac),
        )
        .await
        .ok()
        .flatten();
        if let Some(found) = res {
            return (Some(found), tried);
        }
    }
    (None, tried)
}
