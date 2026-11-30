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
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

const MAX_CLIENTS: usize = 64;

fn now_unix_f64() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

#[derive(Clone, Debug)]
struct ClientEntry {
    conn_id: u64,
    joined_at: f64,
}

#[derive(Clone, Debug)]
struct HubInner {
    track: Value,
    playlist: Value,
    index: Value,
    play_mode: Value,
    shuffle_order: Value,
    shuffle_pos: Value,
    is_playing: bool,
    position: f64,
    position_at: f64,
    seq: u64,
    roster_version: u64,
    last_kind: String,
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
                playlist: json!([]),
                index: json!(-1),
                play_mode: json!("sequential"),
                shuffle_order: json!([]),
                shuffle_pos: json!(0),
                is_playing: false,
                position: 0.0,
                position_at: now_unix_f64(),
                seq: 0,
                roster_version: 0,
                last_kind: "state".to_string(),
                clients: HashMap::new(),
                conns: HashMap::new(),
                conn_seq: 0,
            }),
            notify: Notify::new(),
        }
    }

    pub fn subscribe(&self, client_id: &str) -> Result<u64, ()> {
        let mut g = self.inner.lock().unwrap();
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
                joined_at: prev_at.unwrap_or_else(now_unix_f64),
            },
        );
        g.conns.insert(conn, client_id.to_string());
        g.roster_version += 1;
        drop(g);
        self.notify.notify_waiters();
        Ok(conn)
    }

    pub fn unsubscribe(&self, conn: u64) {
        let mut g = self.inner.lock().unwrap();
        if let Some(cid) = g.conns.remove(&conn) {
            if let Some(cur) = g.clients.get(&cid) {
                if cur.conn_id == conn {
                    g.clients.remove(&cid);
                    g.roster_version += 1;
                }
            }
        }
        drop(g);
        self.notify.notify_waiters();
    }

    pub fn apply_command(&self, kind: &str, payload: &Value) -> Result<Value, &'static str> {
        if kind != "state" && kind != "transport" {
            return Err("kind 必须为 state 或 transport");
        }
        let mut g = self.inner.lock().unwrap();
        if kind == "state" {
            if let Some(v) = payload.get("track") {
                g.track = v.clone();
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
        }
        if let Some(v) = payload.get("is_playing").and_then(|x| x.as_bool()) {
            g.is_playing = v;
        }
        if let Some(v) = payload.get("position").and_then(|x| x.as_f64()) {
            g.position = v.max(0.0);
        }
        // 预约时刻同步（Scheduled Start / Pause）：
        // 多台设备在线时，给所有设备留出统一提前量（起播 250ms / 暂停 100ms），
        // 让发起端与从动端在同一个服务器毫秒时刻齐刷刷出声或静音；单设备在线时零延迟。
        let now = now_unix_f64();
        let lead = if g.clients.len() >= 2 {
            if g.is_playing { 0.25 } else { 0.10 }
        } else {
            0.0
        };
        g.position_at = now + lead;
        g.seq += 1;
        g.last_kind = kind.to_string();
        let snap = Self::snapshot_locked(&g);
        drop(g);
        self.notify.notify_waiters();
        Ok(snap)
    }

    pub fn snapshot(&self) -> Value {
        let g = self.inner.lock().unwrap();
        Self::snapshot_locked(&g)
    }

    pub async fn wait_change(&self, last_seq: u64, last_roster: u64, timeout: Duration) -> Option<Value> {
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
            "playlist": g.playlist,
            "index": g.index,
            "play_mode": g.play_mode,
            "shuffle_order": g.shuffle_order,
            "shuffle_pos": g.shuffle_pos,
            "is_playing": g.is_playing,
            "position": g.position,
            "position_at": g.position_at,
            "seq": g.seq,
            "roster_version": g.roster_version,
            "last_kind": g.last_kind,
            "server_time": now_unix_f64(),
            "leader_id": leader,
            "online": g.clients.len(),
        })
    }
}

fn track_fingerprint(track: &Value) -> Value {
    let Some(obj) = track.as_object() else {
        return Value::Null;
    };
    if obj.get("is_bilibili").and_then(|v| v.as_bool()).unwrap_or(false) {
        let bvid = obj.get("bvid").and_then(|v| v.as_str()).unwrap_or("");
        Value::String(format!("b{}", bvid))
    } else if let Some(id) = obj.get("id") {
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
    let obj = env.as_object_mut().unwrap();
    if kind != "roster" {
        obj.insert("seq".to_string(), snap["seq"].clone());
    }
    if kind == "state" {
        for k in [
            "track",
            "playlist",
            "index",
            "play_mode",
            "shuffle_order",
            "shuffle_pos",
            "is_playing",
            "position",
            "position_at",
        ] {
            obj.insert(k.to_string(), snap[k].clone());
        }
    } else if kind == "transport" {
        obj.insert("track_fp".to_string(), track_fingerprint(&snap["track"]));
        obj.insert("is_playing".to_string(), snap["is_playing"].clone());
        obj.insert("position".to_string(), snap["position"].clone());
        obj.insert("position_at".to_string(), snap["position_at"].clone());
    }
    serde_json::to_string(&env).unwrap_or_default()
}

struct SubGuard {
    hub: std::sync::Arc<PlaybackHub>,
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

    let guard = SubGuard { hub: hub.clone(), conn };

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
    hub: std::sync::Arc<PlaybackHub>,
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
            match hub.wait_change(last_seq, last_roster, Duration::from_secs(3)).await {
                None => {
                    let ping = json!({
                        "kind": "ping",
                        "server_time": now_unix_f64()
                    });
                    let ev = Event::default()
                        .comment("ping")
                        .data(ping.to_string());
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

/// GET /api/playback/state/
pub async fn playback_state(State(state): State<AppState>) -> Json<Value> {
    Json(state.hub.snapshot())
}

/// GET /api/playback/time/ — 极轻量 NTP 校时端点（无锁、无缓存，供客户端测算精确 RTT 与时钟偏移）
pub async fn playback_time() -> Response {
    let body = format!("{{\"server_time\":{:.6}}}", now_unix_f64());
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
