use crate::state::AppState;
use axum::{
    body::Body,
    extract::{Request, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use rust_embed::Embed;
use std::path::PathBuf;

/// 编译期将 Vue 3 构建产物（frontned/dist）直接嵌入二进制
#[derive(Embed)]
#[folder = "../frontned/dist"]
struct FrontendAssets;

/// 兜底处理：
/// 1. 优先匹配用户配置的自定义反向代理规则（--proxy /prefix=http://target）
/// 2. 未命中 /api/ /stream/ /media/ 时，托管前端静态资源（支持 --web-dir 外置覆盖，默认内置）
/// 3. SPA 回落到 index.html
pub async fn fallback_handler(State(state): State<AppState>, req: Request) -> Response {
    let path = req.uri().path().to_string();

    // 1. 自定义反向代理规则
    for rule in state.proxy_rules.iter() {
        if path == rule.prefix || path.starts_with(&format!("{}/", rule.prefix.trim_end_matches('/'))) {
            return reverse_proxy(&state, &rule.target, &rule.prefix, req).await;
        }
    }

    // 2. API/Stream/Media 明确未匹配到路由时返回 404，不要回落到 index.html
    if path.starts_with("/api/") || path.starts_with("/stream/") || path.starts_with("/media/") {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "detail": "Not found." })),
        )
            .into_response();
    }

    let trimmed = path.trim_start_matches('/');

    // 3. 如果配置了外置前端目录，优先从外置目录读取
    if let Some(web_dir) = &state.config.web_dir {
        return serve_external_spa(web_dir, trimmed).await;
    }

    // 4. 默认从编译进二进制的内置前端提供服务
    serve_embedded_spa(trimmed)
}

fn serve_embedded_spa(rel_path: &str) -> Response {
    let target = if rel_path.is_empty() {
        "index.html"
    } else {
        rel_path
    };

    if let Some(file) = FrontendAssets::get(target) {
        let mime = mime_guess::from_path(target).first_or_octet_stream();
        let cache = cache_control_for(target);
        return build_asset_response(file.data.into_owned(), mime.as_ref(), cache);
    }

    // SPA 路由回落到 index.html
    if let Some(index) = FrontendAssets::get("index.html") {
        return build_asset_response(
            index.data.into_owned(),
            "text/html; charset=utf-8",
            "no-cache, must-revalidate",
        );
    }

    (
        StatusCode::NOT_FOUND,
        "Frontend assets not embedded. Please run `npm run build` in frontned/ before building.",
    )
        .into_response()
}

async fn serve_external_spa(web_dir: &PathBuf, rel_path: &str) -> Response {
    // 防止目录穿越
    let clean: PathBuf = PathBuf::from(rel_path)
        .components()
        .filter(|c| matches!(c, std::path::Component::Normal(_)))
        .collect();

    let candidate = if clean.as_os_str().is_empty() {
        web_dir.join("index.html")
    } else {
        web_dir.join(&clean)
    };

    if candidate.is_file() {
        if let Ok(bytes) = tokio::fs::read(&candidate).await {
            let rel_str = clean.to_string_lossy();
            let mime = mime_guess::from_path(&candidate).first_or_octet_stream();
            return build_asset_response(bytes, mime.as_ref(), cache_control_for(&rel_str));
        }
    }

    let index_path = web_dir.join("index.html");
    if let Ok(bytes) = tokio::fs::read(&index_path).await {
        return build_asset_response(
            bytes,
            "text/html; charset=utf-8",
            "no-cache, must-revalidate",
        );
    }

    (StatusCode::NOT_FOUND, "index.html not found").into_response()
}

fn cache_control_for(path: &str) -> &'static str {
    if path == "index.html" || path.is_empty() {
        "no-cache, must-revalidate"
    } else if path.starts_with("assets/") {
        "public, max-age=2592000, immutable"
    } else {
        "public, max-age=3600"
    }
}

fn build_asset_response(bytes: Vec<u8>, content_type: &str, cache_control: &str) -> Response {
    let mut resp = Response::new(Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    if let Ok(v) = HeaderValue::from_str(content_type) {
        resp.headers_mut().insert(header::CONTENT_TYPE, v);
    }
    if let Ok(v) = HeaderValue::from_str(cache_control) {
        resp.headers_mut().insert(header::CACHE_CONTROL, v);
    }
    resp
}

/// 轻量内置通用 HTTP 反向代理（流式转发，支持 Range 与 SSE）
async fn reverse_proxy(
    state: &AppState,
    target_base: &str,
    prefix: &str,
    req: Request,
) -> Response {
    let method = req.method().clone();
    let orig_uri = req.uri().clone();
    let suffix = orig_uri
        .path()
        .strip_prefix(prefix.trim_end_matches('/'))
        .unwrap_or(orig_uri.path());
    let mut upstream_url = format!("{}{}", target_base, if suffix.is_empty() { "/" } else { suffix });
    if let Some(q) = orig_uri.query() {
        upstream_url.push('?');
        upstream_url.push_str(q);
    }

    let mut builder = state.http.request(method, &upstream_url);
    for (name, val) in req.headers() {
        if matches!(
            *name,
            header::HOST | header::CONNECTION | header::TRANSFER_ENCODING
        ) {
            continue;
        }
        builder = builder.header(name, val);
    }

    let body_stream = req.into_body().into_data_stream();
    builder = builder.body(reqwest::Body::wrap_stream(body_stream));

    match builder.send().await {
        Ok(upstream) => {
            let status = upstream.status();
            let headers = upstream.headers().clone();
            let stream = upstream.bytes_stream();
            let mut resp = Response::new(Body::from_stream(stream));
            *resp.status_mut() = status;
            for (k, v) in headers {
                if let Some(name) = k {
                    if matches!(name, header::TRANSFER_ENCODING | header::CONNECTION) {
                        continue;
                    }
                    resp.headers_mut().append(name, v);
                }
            }
            resp
        }
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            format!("Reverse proxy error: {}", e),
        )
            .into_response(),
    }
}
