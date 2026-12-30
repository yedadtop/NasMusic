use crate::db::{get_music_path, now_str};
use crate::routes::scanner::spawn_scan_task;
use crate::state::AppState;
use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

/// POST /api/auth/verify/
/// 本身已由 token_auth_middleware 校验：能进到这里说明令牌有效或未启用校验
pub async fn verify_token(State(state): State<AppState>) -> Json<Value> {
    let auth = state.auth_snapshot();
    let configured = !auth.token.is_empty();
    Json(json!({
        "success": true,
        "token_configured": configured,
        "message": if configured {
            "令牌有效"
        } else {
            "后端未启用令牌校验（未设置访问令牌）"
        }
    }))
}

/// GET /api/system/setup-status/
/// 只读查询系统是否已完成首次初始化（不含任何敏感令牌明文）
pub async fn setup_status(State(state): State<AppState>) -> Json<Value> {
    let auth = state.auth_snapshot();
    let music_path = state
        .db
        .get()
        .ok()
        .and_then(|conn| get_music_path(&conn));

    Json(json!({
        "initialized": auth.initialized,
        "token_configured": auth.initialized && !auth.token.is_empty(),
        "locked_by_cli": auth.locked_by_cli,
        "has_music_path": music_path.is_some(),
        "music_path": music_path.unwrap_or_default(),
    }))
}

#[derive(Deserialize)]
pub struct SetupBody {
    #[serde(default)]
    pub api_token: Option<String>,
    #[serde(default)]
    pub disable_auth: bool,
    #[serde(default)]
    pub music_path: Option<String>,
    #[serde(default)]
    pub scan_now: bool,
}

/// POST /api/system/setup/
/// 一次性首次初始化接口：仅在系统尚未初始化时允许设置新访问令牌与音乐库路径
pub async fn complete_setup(
    State(state): State<AppState>,
    Json(body): Json<SetupBody>,
) -> Response {
    let music_path = body
        .music_path
        .unwrap_or_default()
        .trim()
        .to_string();

    if body.scan_now && music_path.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "detail": "请先填写音乐库访问路径再启动扫描" })),
        )
            .into_response();
    }

    let final_token = if body.disable_auth {
        String::new()
    } else {
        let t = body.api_token.unwrap_or_default().trim().to_string();
        if t.is_empty() {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "detail": "请设置一个访问令牌，或选择关闭令牌鉴权" })),
            )
                .into_response();
        }
        t
    };

    // 加写锁，保证一次性初始化的原子性，防止并发重复初始化
    let mut auth_guard = state
        .runtime_auth
        .write()
        .unwrap_or_else(|e| e.into_inner());
    if auth_guard.initialized {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "detail": "系统已完成初始化，无法重复设置" })),
        )
            .into_response();
    }

    let Ok(conn) = state.db.get() else {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": "数据库连接失败" })),
        )
            .into_response();
    };

    let now = now_str();
    if let Err(e) = conn.execute(
        "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
         VALUES ('api_token', ?1, '访问令牌', ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![final_token, now],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("保存访问令牌失败: {}", e) })),
        )
            .into_response();
    }

    if !music_path.is_empty() {
        if let Err(e) = conn.execute(
            "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
             VALUES ('music_path', ?1, '音乐文件路径', ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![music_path, now],
        ) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "detail": format!("保存音乐库路径失败: {}", e) })),
            )
                .into_response();
        }
    }

    if let Err(e) = conn.execute(
        "INSERT INTO scanner_systemconfig (key, value, description, updated_at)
         VALUES ('setup_completed', '1', '首次初始化已完成标记', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![now],
    ) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "detail": format!("保存初始化状态失败: {}", e) })),
        )
            .into_response();
    }

    // 内存态立即生效
    auth_guard.token = final_token.clone();
    auth_guard.initialized = true;
    drop(auth_guard);

    // 可选：立即启动后台扫描
    let mut scan_task_id: Option<i64> = None;
    if body.scan_now && !music_path.is_empty() {
        if conn
            .execute(
                "INSERT INTO scanner_scantask (status, target_path, total_files, processed_files, added_count, updated_count, deleted_count, current_file, error_message, result_summary, created_at, updated_at)
                 VALUES ('pending', ?1, 0, 0, 0, 0, 0, '', '', NULL, ?2, ?2)",
                params![music_path, now],
            )
            .is_ok()
        {
            let tid = conn.last_insert_rowid();
            spawn_scan_task(state.clone(), music_path.clone(), tid, false);
            scan_task_id = Some(tid);
        }
    }

    Json(json!({
        "success": true,
        "initialized": true,
        "token_configured": !final_token.is_empty(),
        "music_path": music_path,
        "scan_task_id": scan_task_id,
        "message": "系统初始化完成"
    }))
    .into_response()
}
