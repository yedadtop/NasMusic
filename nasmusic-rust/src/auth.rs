use crate::state::AppState;
use axum::{
    extract::{Request, State},
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use subtle::ConstantTimeEq;

/// 从 Authorization 头或 ?token= 查询参数中提取令牌
pub fn extract_token(req: &Request) -> Option<String> {
    if let Some(auth) = req
        .headers()
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(rest) = auth.strip_prefix("Bearer ").or_else(|| auth.strip_prefix("Token ")) {
            let t = rest.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    if let Some(query) = req.uri().query() {
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if k == "token" && !v.is_empty() {
                    return Some(
                        percent_encoding::percent_decode_str(v)
                            .decode_utf8_lossy()
                            .to_string(),
                    );
                }
            }
        }
    }
    None
}

/// 恒定时间比对令牌
pub fn token_matches(expected: &str, provided: Option<&str>) -> bool {
    if expected.is_empty() {
        return true;
    }
    let Some(p) = provided else {
        return false;
    };
    let a = expected.as_bytes();
    let b = p.as_bytes();
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

/// 写操作鉴权中间件：GET/HEAD 放行（除数据库备份等敏感只读接口）；特定只读 POST 接口豁免
pub async fn token_auth_middleware(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    let method = req.method();
    if *method == Method::OPTIONS {
        return next.run(req).await;
    }

    let path = req.uri().path();
    // 只对 /api/ 下的接口启用鉴权（反代路径等透传）
    if !path.starts_with("/api/") {
        return next.run(req).await;
    }

    let normalized = path.trim_end_matches('/');
    let is_sensitive_get = normalized == "/api/system/backups"
        || normalized.starts_with("/api/system/backups/");
    if matches!(*method, Method::GET | Method::HEAD) && !is_sensitive_get {
        return next.run(req).await;
    }

    // 豁免：B 站歌曲歌词查询（POST 但纯只读）、多设备同步缓冲就绪回执（只听设备无令牌也需上报就绪）、一次性首次初始化接口（由 handler 自行加锁校验仅允许执行一次）
    if normalized == "/api/scraper/lyrics/bilibili"
        || normalized == "/api/playback/ready"
        || normalized == "/api/system/setup"
    {
        return next.run(req).await;
    }

    let auth = state.auth_snapshot();
    if !auth.initialized {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "detail": "系统尚未完成首次初始化，请先设置访问令牌与音乐库路径",
                "needs_setup": true
            })),
        )
            .into_response();
    }

    let provided = extract_token(&req);
    if token_matches(&auth.token, provided.as_deref()) {
        return next.run(req).await;
    }

    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "detail": "访问令牌缺失或无效，请前往「设置」填写访问令牌"
        })),
    )
        .into_response()
}
