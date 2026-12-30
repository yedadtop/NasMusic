mod audio_tags;
mod auth;
mod config;
mod db;
mod netease;
mod online_config;
mod providers;
mod routes;
mod state;
mod web;

use clap::Parser;
use config::Config;
use state::AppState;
use std::fs;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(!cfg!(windows))
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cfg = Config::parse();

    // 确保媒体目录存在
    fs::create_dir_all(cfg.media_dir.join("covers").join("tracks"))?;

    let db_pool = db::init_db(&cfg.db_path)?;
    let bind_addr = cfg.bind.clone();
    let browser_url = cfg.browser_url();
    #[cfg(windows)]
    let auto_open = !cfg.no_open;
    let proxy_rules = cfg.parsed_proxy_rules();
    let db_display = cfg.db_path.display().to_string();
    let media_display = cfg.media_dir.display().to_string();
    let web_dir_display = cfg.web_dir.as_ref().map(|d| d.display().to_string());

    let state = AppState::new(cfg, db_pool);
    let auth_state = state.auth_snapshot();

    tracing::info!("==================================================");
    tracing::info!("  NasMusic (Rust Single-Binary Server)");
    tracing::info!("  URL    : {} (bind: {})", browser_url, bind_addr);
    tracing::info!("  SQLite : {}", db_display);
    tracing::info!("  Media  : {}", media_display);
    match &web_dir_display {
        Some(d) => tracing::info!("  Web UI : external ({})", d),
        None => tracing::info!("  Web UI : embedded (built-in Vue SPA)"),
    }
    tracing::info!(
        "  Auth   : {}",
        if !auth_state.initialized {
            "PENDING FIRST-TIME SETUP (open web UI to initialize)"
        } else if auth_state.token.is_empty() {
            "DISABLED"
        } else if auth_state.locked_by_cli {
            "ENABLED (CLI/env token)"
        } else {
            "ENABLED (configured via setup)"
        }
    );
    for r in &proxy_rules {
        tracing::info!("  Proxy  : {} -> {}", r.prefix, r.target);
    }
    tracing::info!("==================================================");

    routes::backup::spawn_maintenance_task(state.clone());
    let app = routes::build_router(state);
    // 在路由匹配前统一去掉尾部斜杠（兼容 Django 风格的 /api/tracks/ 与 /api/tracks）
    let service = tower::Layer::layer(
        &tower_http::normalize_path::NormalizePathLayer::trim_trailing_slash(),
        app,
    );

    let listener = tokio::net::TcpListener::bind(&bind_addr).await?;

    #[cfg(windows)]
    if auto_open {
        let open_url = browser_url.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
            let _ = std::process::Command::new("cmd")
                .args(["/C", "start", "", &open_url])
                .spawn();
        });
    }

    axum::serve(listener, axum::ServiceExt::<axum::extract::Request>::into_make_service(service))
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
    tracing::info!("Shutting down NasMusic server...");
}
