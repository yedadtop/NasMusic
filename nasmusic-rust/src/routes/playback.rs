use crate::state::AppState;
use axum::{
    extract::{Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{
        sse::{Event, Sse},
        IntoResponse, Response,
    },
    Json,
};
use futures::stream::Stream;
use regex::Regex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

const MAX_CLIENTS: usize = 64;
/// 所有设备就绪后统一起播的提前量（秒）：多机 180ms 覆盖局域网投递与硬件调度；单机 30ms 零延迟感且不吞前奏
const GO_LEAD_MULTI_SECS: f64 = 0.18;
const GO_LEAD_SINGLE_SECS: f64 = 0.03;
/// 多设备同步暂停提前量（秒）
const PAUSE_LEAD_SECS: f64 = 0.12;
/// 切歌准备阶段最长等待超时（毫秒）：给手机解码大体积 FLAC 留足余量，全员就绪会提前触发
const PREPARE_TRACK_TIMEOUT_MS: u64 = 5000;
/// 同曲 Seek / 续播准备阶段最长等待超时（毫秒）：Web Audio 已在内存，通常 <20ms 即全员就绪
const PREPARE_TRANSPORT_TIMEOUT_MS: u64 = 900;

/// 服务端单调时钟（秒）：免疫系统 NTP 校时回拨/跳变，提供微秒级稳定时间基准
pub fn mono_now_f64() -> f64 {
    static BOOT: OnceLock<Instant> = OnceLock::new();
    BOOT.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[derive(Clone, Debug)]
struct ClientEntry {
    conn_id: u64,
    joined_at: f64,
}

#[derive(Clone, Debug)]
struct HubInner {
    track: Value,
    /// 由发起端解析后的相对流地址（如 /stream/12/ 或 /api/online/proxy?...），确保多端拉取同一份音频字节
    stream_url: Value,
    playlist: Value,
    index: Value,
    play_mode: Value,
    shuffle_order: Value,
    shuffle_pos: Value,
    is_playing: bool,
    /// 会话阶段：idle | preparing | playing | paused
    phase: String,
    position: f64,
    position_at: f64,
    seq: u64,
    roster_version: u64,
    last_kind: String,
    /// 当前准备阶段对应的 seq 与已就绪客户端集合
    prepare_seq: u64,
    ready_clients: HashSet<String>,
    /// 本次 prepare 是否由全量 state 指令发起（决定推送载荷是否带 playlist 等大字段）
    prepare_is_full: bool,
    clients: HashMap<String, ClientEntry>,
    conns: HashMap<u64, String>,
    conn_seq: u64,
}

pub struct PlaybackHub {
    inner: Mutex<HubInner>,
    notify: Notify,
}

impl PlaybackHub {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(HubInner {
                track: Value::Null,
                stream_url: Value::Null,
                playlist: json!([]),
                index: json!(-1),
                play_mode: json!("sequential"),
                shuffle_order: json!([]),
                shuffle_pos: json!(0),
                is_playing: false,
                phase: "idle".to_string(),
                position: 0.0,
                position_at: mono_now_f64(),
                seq: 0,
                roster_version: 0,
                last_kind: "state".to_string(),
                prepare_seq: 0,
                ready_clients: HashSet::new(),
                prepare_is_full: false,
                clients: HashMap::new(),
                conns: HashMap::new(),
                conn_seq: 0,
            }),
            notify: Notify::new(),
        }
    }

    pub fn subscribe(&self, client_id: &str) -> Result<u64, ()> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if !g.clients.contains_key(client_id) && g.clients.len() >= MAX_CLIENTS {
            return Err(());
        }
        let prev_at = g.clients.get(client_id).map(|c| c.joined_at);
        g.conn_seq += 1;
        let conn = g.conn_seq;
        g.clients.insert(
            client_id.to_string(),
            ClientEntry {
                conn_id: conn,
                joined_at: prev_at.unwrap_or_else(mono_now_f64),
            },
        );
        g.conns.insert(conn, client_id.to_string());
        g.roster_version += 1;
        drop(g);
        self.notify.notify_waiters();
        Ok(conn)
    }

    pub fn unsubscribe(&self, conn: u64) {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cid) = g.conns.remove(&conn) {
            if let Some(cur) = g.clients.get(&cid) {
                if cur.conn_id == conn {
                    g.clients.remove(&cid);
                    g.ready_clients.remove(&cid);
                    g.roster_version += 1;
                    // 若正在等待全员就绪，掉线后剩余设备已全部就绪则立刻放行起播
                    if g.phase == "preparing" && !g.clients.is_empty() && Self::all_ready_locked(&g) {
                        Self::transition_to_go_locked(&mut g);
                    }
                }
            }
        }
        drop(g);
        self.notify.notify_waiters();
    }

    /// 处理播放指令：多设备起播/切歌/Seek 自动走「prepare → 全员 ready → go」两阶段屏障
    pub fn apply_command(
        self: &Arc<Self>,
        kind: &str,
        payload: &Value,
    ) -> Result<Value, &'static str> {
        if kind != "state" && kind != "transport" {
            return Err("kind 必须为 state 或 transport");
        }

        let mut spawn_timeout: Option<(u64, u64)> = None;
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            let old_fp = track_fingerprint(&g.track);
            let old_playing = g.is_playing;
            let keep_timeline = payload
                .get("keep_timeline")
                .and_then(|x| x.as_bool())
                .unwrap_or(false);

            if kind == "state" {
                if let Some(v) = payload.get("track") {
                    g.track = v.clone();
                }
                if let Some(v) = payload.get("stream_url") {
                    g.stream_url = v.clone();
                } else if track_fingerprint(&g.track) != old_fp {
                    g.stream_url = Value::Null;
                }
                if let Some(v) = payload.get("playlist") {
                    g.playlist = v.clone();
                }
                if let Some(v) = payload.get("index") {
                    g.index = v.clone();
                }
                if let Some(v) = payload.get("play_mode") {
                    g.play_mode = v.clone();
                }
                if let Some(v) = payload.get("shuffle_order") {
                    g.shuffle_order = v.clone();
                }
                if let Some(v) = payload.get("shuffle_pos") {
                    g.shuffle_pos = v.clone();
                }
            } else if let Some(v) = payload.get("stream_url") {
                g.stream_url = v.clone();
            }

            let new_fp = track_fingerprint(&g.track);
            let track_changed = new_fp != old_fp;

            // 仅切换播放模式/队列元数据且曲目未变：保持时间轴不动，不打断正在同步播放的音频
            if keep_timeline && !track_changed && g.phase == "playing" {
                g.seq += 1;
                g.last_kind = "state".to_string();
                Self::snapshot_locked(&g)
            } else {
                if let Some(v) = payload.get("is_playing").and_then(|x| x.as_bool()) {
                    g.is_playing = v;
                }
                if let Some(v) = payload.get("position").and_then(|x| x.as_f64()) {
                    g.position = v.max(0.0);
                }

                let now = mono_now_f64();
                let online = g.clients.len();

                if !g.is_playing || g.track.is_null() {
                    g.phase = if g.track.is_null() {
                        "idle".to_string()
                    } else {
                        "paused".to_string()
                    };
                    g.ready_clients.clear();
                    let lead = if online >= 2 && old_playing && !track_changed {
                        PAUSE_LEAD_SECS
                    } else {
                        0.0
                    };
                    g.position_at = now + lead;
                    g.seq += 1;
                    g.last_kind = kind.to_string();
                } else if online == 0 {
                    // 无 SSE 订阅者（如外部脚本调试）：直接记录播放态
                    g.phase = "playing".to_string();
                    g.ready_clients.clear();
                    g.position_at = now;
                    g.seq += 1;
                    g.last_kind = kind.to_string();
                } else {
                    // 1 台或多台设备在线：统一走「prepare → 全员 ready → go」屏障，
                    // 单机也能在解码完成后从 0.000s 完整起播且不吞前奏，多机则严格同毫秒齐发
                    g.phase = "preparing".to_string();
                    g.ready_clients.clear();
                    g.position_at = now;
                    g.seq += 1;
                    g.prepare_seq = g.seq;
                    g.prepare_is_full = kind == "state";
                    g.last_kind = "prepare".to_string();
                    let timeout_ms = if track_changed || kind == "state" {
                        PREPARE_TRACK_TIMEOUT_MS
                    } else {
                        PREPARE_TRANSPORT_TIMEOUT_MS
                    };
                    spawn_timeout = Some((g.prepare_seq, timeout_ms));
                }

                Self::snapshot_locked(&g)
            }
        };

        self.notify.notify_waiters();

        if let Some((target_seq, timeout_ms)) = spawn_timeout {
            let hub = Arc::clone(self);
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(timeout_ms)).await;
                hub.fire_go_if_preparing(target_seq);
            });
        }

        Ok(snap)
    }

    /// 客户端上报当前 prepare_seq 已完成音频解码/缓冲与定位
    pub fn mark_ready(&self, client_id: &str, seq: u64) -> Result<Value, &'static str> {
        let mut fired = false;
        let snap = {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if !g.clients.contains_key(client_id) {
                return Err("客户端未连接");
            }
            if g.phase == "preparing" && g.prepare_seq == seq {
                g.ready_clients.insert(client_id.to_string());
                if Self::all_ready_locked(&g) {
                    Self::transition_to_go_locked(&mut g);
                    fired = true;
                }
            }
            Self::snapshot_locked(&g)
        };
        if fired {
            self.notify.notify_waiters();
        }
        Ok(snap)
    }

    fn fire_go_if_preparing(&self, target_seq: u64) {
        let mut fired = false;
        {
            let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.phase == "preparing" && g.prepare_seq == target_seq {
                Self::transition_to_go_locked(&mut g);
                fired = true;
            }
        }
        if fired {
            self.notify.notify_waiters();
        }
    }

    fn all_ready_locked(g: &HubInner) -> bool {
        !g.clients.is_empty() && g.clients.keys().all(|cid| g.ready_clients.contains(cid))
    }

    fn transition_to_go_locked(g: &mut HubInner) {
        let lead = if g.clients.len() >= 2 {
            GO_LEAD_MULTI_SECS
        } else {
            GO_LEAD_SINGLE_SECS
        };
        g.phase = "playing".to_string();
        g.position_at = mono_now_f64() + lead;
        g.seq += 1;
        g.last_kind = "go".to_string();
        g.ready_clients.clear();
    }

    pub fn snapshot(&self) -> Value {
        let g = self.inner.lock().unwrap();
        Self::snapshot_locked(&g)
    }

    pub async fn wait_change(
        &self,
        last_seq: u64,
        last_roster: u64,
        timeout: Duration,
    ) -> Option<Value> {
        let notified = self.notify.notified();
        {
            let g = self.inner.lock().unwrap();
            if g.seq != last_seq || g.roster_version != last_roster {
                return Some(Self::snapshot_locked(&g));
            }
        }
        let _ = tokio::time::timeout(timeout, notified).await;
        let g = self.inner.lock().unwrap();
        if g.seq != last_seq || g.roster_version != last_roster {
            Some(Self::snapshot_locked(&g))
        } else {
            None
        }
    }

    fn snapshot_locked(g: &HubInner) -> Value {
        let leader = g
            .clients
            .iter()
            .min_by(|a, b| a.1.joined_at.total_cmp(&b.1.joined_at))
            .map(|(k, _)| Value::String(k.clone()))
            .unwrap_or(Value::Null);

        json!({
            "track": g.track,
            "stream_url": g.stream_url,
            "playlist": g.playlist,
            "index": g.index,
            "play_mode": g.play_mode,
            "shuffle_order": g.shuffle_order,
            "shuffle_pos": g.shuffle_pos,
            "is_playing": g.is_playing,
            "phase": g.phase,
            "position": g.position,
            "position_at": g.position_at,
            "seq": g.seq,
            "roster_version": g.roster_version,
            "last_kind": g.last_kind,
            "prepare_is_full": g.prepare_is_full,
            "server_time": mono_now_f64(),
            "leader_id": leader,
            "online": g.clients.len(),
        })
    }
}

fn value_id_str(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn track_fingerprint(track: &Value) -> Value {
    let Some(obj) = track.as_object() else {
        return Value::Null;
    };
    if obj.get("is_online").and_then(|v| v.as_bool()).unwrap_or(false) {
        if let Some(id) = obj.get("netease_id").and_then(value_id_str) {
            return Value::String(format!("n{}", id));
        }
        if let Some(id) = obj.get("id").and_then(value_id_str) {
            return Value::String(format!("n{}", id));
        }
        return Value::Null;
    }
    if obj.get("is_bilibili").and_then(|v| v.as_bool()).unwrap_or(false) {
        let bvid = obj.get("bvid").and_then(|v| v.as_str()).unwrap_or("");
        return Value::String(format!("b{}", bvid));
    }
    if let Some(id) = obj.get("id").and_then(value_id_str) {
        Value::String(format!("t{}", id))
    } else {
        Value::Null
    }
}

fn format_sse_envelope(kind: &str, snap: &Value) -> String {
    let mut env = json!({
        "kind": kind,
        "server_time": snap["server_time"],
        "leader_id": snap["leader_id"],
        "online": snap["online"],
    });
    if let Some(obj) = env.as_object_mut() {
        if kind != "roster" {
            obj.insert("seq".to_string(), snap["seq"].clone());
        }
    }
    let Some(obj) = env.as_object_mut() else {
        return env.to_string();
    };
    match kind {
        "state" => {
            for k in [
                "track",
                "stream_url",
                "playlist",
                "index",
                "play_mode",
                "shuffle_order",
                "shuffle_pos",
                "is_playing",
                "phase",
                "position",
                "position_at",
            ] {
                obj.insert(k.to_string(), snap[k].clone());
            }
        }
        "prepare" => {
            let full = snap["prepare_is_full"].as_bool().unwrap_or(true);
            obj.insert("track_fp".to_string(), track_fingerprint(&snap["track"]));
            obj.insert("track".to_string(), snap["track"].clone());
            obj.insert("stream_url".to_string(), snap["stream_url"].clone());
            obj.insert("is_playing".to_string(), snap["is_playing"].clone());
            obj.insert("phase".to_string(), snap["phase"].clone());
            obj.insert("position".to_string(), snap["position"].clone());
            obj.insert("position_at".to_string(), snap["position_at"].clone());
            if full {
                for k in ["playlist", "index", "play_mode", "shuffle_order", "shuffle_pos"] {
                    obj.insert(k.to_string(), snap[k].clone());
                }
            }
        }
        "go" | "transport" => {
            obj.insert("track_fp".to_string(), track_fingerprint(&snap["track"]));
            obj.insert("stream_url".to_string(), snap["stream_url"].clone());
            obj.insert("is_playing".to_string(), snap["is_playing"].clone());
            obj.insert("phase".to_string(), snap["phase"].clone());
            obj.insert("position".to_string(), snap["position"].clone());
            obj.insert("position_at".to_string(), snap["position_at"].clone());
        }
        _ => {}
    }
    serde_json::to_string(&env).unwrap_or_default()
}

struct SubGuard {
    hub: Arc<PlaybackHub>,
    conn: u64,
}

impl Drop for SubGuard {
    fn drop(&mut self) {
        self.hub.unsubscribe(self.conn);
    }
}

#[derive(Deserialize)]
pub struct StreamQuery {
    pub client_id: Option<String>,
}

/// GET /api/playback/stream/?client_id=...
pub async fn playback_stream(
    State(state): State<AppState>,
    Query(q): Query<StreamQuery>,
) -> Response {
    static CLIENT_RE: OnceLock<Regex> = OnceLock::new();
    let re = CLIENT_RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9_-]{1,64}$").unwrap());
    let cid = q.client_id.unwrap_or_default();
    if !re.is_match(&cid) {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }

    let hub = state.hub.clone();
    let conn = match hub.subscribe(&cid) {
        Ok(c) => c,
        Err(()) => {
            let err_stream = futures::stream::once(async {
                Ok::<Event, Infallible>(
                    Event::default()
                        .event("error")
                        .data(r#"{"message": "在线设备数已达上限"}"#),
                )
            });
            return Sse::new(err_stream).into_response();
        }
    };

    let guard = SubGuard {
        hub: hub.clone(),
        conn,
    };

    let stream = async_stream(hub, guard);
    let mut resp = Sse::new(stream).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    resp.headers_mut().insert(
        header::HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    resp
}

fn async_stream(
    hub: Arc<PlaybackHub>,
    guard: SubGuard,
) -> impl Stream<Item = Result<Event, Infallible>> {
    let (tx, rx) = tokio::sync::mpsc::channel::<Result<Event, Infallible>>(16);
    tokio::spawn(async move {
        let _guard = guard;
        let snap = hub.snapshot();
        let mut last_seq = snap["seq"].as_u64().unwrap_or(0);
        let mut last_roster = snap["roster_version"].as_u64().unwrap_or(0);

        let first = Event::default()
            .retry(Duration::from_millis(5000))
            .data(format_sse_envelope("state", &snap));
        if tx.send(Ok(first)).await.is_err() {
            return;
        }

        loop {
            match hub
                .wait_change(last_seq, last_roster, Duration::from_secs(3))
                .await
            {
                None => {
                    let ping = json!({
                        "kind": "ping",
                        "server_time": mono_now_f64()
                    });
                    let ev = Event::default().comment("ping").data(ping.to_string());
                    if tx.send(Ok(ev)).await.is_err() {
                        break;
                    }
                }
                Some(snap) => {
                    let new_seq = snap["seq"].as_u64().unwrap_or(0);
                    let new_roster = snap["roster_version"].as_u64().unwrap_or(0);
                    let kind = if new_seq != last_seq {
                        snap["last_kind"].as_str().unwrap_or("state")
                    } else {
                        "roster"
                    };
                    let ev = Event::default().data(format_sse_envelope(kind, &snap));
                    if tx.send(Ok(ev)).await.is_err() {
                        break;
                    }
                    last_seq = new_seq;
                    last_roster = new_roster;
                }
            }
        }
    });

    tokio_stream::wrappers::ReceiverStream::new(rx)
}

/// POST /api/playback/command/
pub async fn playback_command(
    State(state): State<AppState>,
    Json(payload): Json<Value>,
) -> Response {
    let kind = payload.get("kind").and_then(|v| v.as_str()).unwrap_or("");
    match state.hub.apply_command(kind, &payload) {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "message": msg }))).into_response(),
    }
}

#[derive(Deserialize)]
pub struct ReadyPayload {
    pub client_id: String,
    pub seq: u64,
}

/// POST /api/playback/ready/ — 客户端缓冲/解码就绪回执（免鉴权，仅校验 client_id 在线）
pub async fn playback_ready(
    State(state): State<AppState>,
    Json(body): Json<ReadyPayload>,
) -> Response {
    match state.hub.mark_ready(&body.client_id, body.seq) {
        Ok(snap) => (StatusCode::OK, Json(snap)).into_response(),
        Err(msg) => (StatusCode::BAD_REQUEST, Json(json!({ "message": msg }))).into_response(),
    }
}

/// GET /api/playback/state/
pub async fn playback_state(State(state): State<AppState>) -> Json<Value> {
    Json(state.hub.snapshot())
}

/// GET /api/playback/time/ — 极轻量单调时钟 NTP 校时端点（无锁、无缓存，供客户端测算精确 RTT 与时钟偏移）
pub async fn playback_time() -> Response {
    let body = format!("{{\"server_time\":{:.6}}}", mono_now_f64());
    let mut resp = (StatusCode::OK, body).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-store, no-cache"),
    );
    resp
}
