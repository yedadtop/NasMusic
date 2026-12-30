pub mod auth;
pub mod backup;
pub mod bilibili;
pub mod discover;
pub mod library;
pub mod playback;
pub mod playlists;
pub mod scanner;
pub mod scraper;
pub mod stream;
pub mod upload;

use crate::auth::token_auth_middleware;
use crate::state::AppState;
use crate::web::fallback_handler;
use axum::{
    extract::DefaultBodyLimit,
    middleware,
    routing::{delete, get, post},
    Router,
};
use tower_http::compression::predicate::{NotForContentType, Predicate, SizeAbove};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{Any, CorsLayer};
use tower_http::services::ServeDir;

pub fn build_router(state: AppState) -> Router {
    let media_service = ServeDir::new(&state.config.media_dir);

    let api_router = Router::new()
        // 0. Auth & First-Time Setup & System Backups
        .route("/api/auth/verify", post(auth::verify_token))
        .route("/api/system/setup-status", get(auth::setup_status))
        .route("/api/system/setup", post(auth::complete_setup))
        .route(
            "/api/system/backups",
            get(backup::list_backups).post(backup::create_backup),
        )
        .route(
            "/api/system/backups/config",
            axum::routing::put(backup::update_backup_config),
        )
        .route(
            "/api/system/backups/{filename}",
            delete(backup::delete_backup),
        )
        .route(
            "/api/system/backups/{filename}/download",
            get(backup::download_backup),
        )
        // 1. Library: tracks / artists / albums
        .route("/api/tracks", get(library::list_tracks))
        .route("/api/tracks/random", get(library::random_track))
        .route(
            "/api/tracks/{id}",
            get(library::get_track)
                .put(library::update_track)
                .patch(library::update_track)
                .delete(library::delete_track),
        )
        .route("/api/artists", get(library::list_artists))
        .route("/api/artists/{id}", get(library::get_artist))
        .route("/api/albums", get(library::list_albums))
        .route("/api/albums/{id}", get(library::get_album))
        // 1b. Playlists
        .route(
            "/api/playlists",
            get(playlists::list_playlists).post(playlists::create_playlist),
        )
        .route(
            "/api/playlists/{id}",
            get(playlists::get_playlist)
                .put(playlists::update_playlist)
                .patch(playlists::update_playlist)
                .delete(playlists::delete_playlist),
        )
        .route(
            "/api/playlists/{id}/tracks",
            post(playlists::add_playlist_tracks),
        )
        .route(
            "/api/playlists/{id}/tracks/{track_id}",
            delete(playlists::remove_playlist_track),
        )
        // 2. Chunked upload
        .route("/api/upload/init", post(upload::upload_init))
        .route("/api/upload/upload_chunk", post(upload::upload_chunk))
        .route("/api/upload/complete", post(upload::upload_complete))
        .route("/api/upload/cancel", delete(upload::upload_cancel))
        .route("/api/upload/status", get(upload::upload_status))
        // 3. Scanner & Config & Trash
        .route("/api/scanner/run", post(scanner::run_scan))
        .route("/api/scanner/status", get(scanner::scan_status))
        .route(
            "/api/scanner/config",
            get(scanner::get_config).put(scanner::put_config),
        )
        .route(
            "/api/scanner/trash",
            get(scanner::get_trash)
                .post(scanner::restore_trash)
                .delete(scanner::delete_trash),
        )
        // 4. Playback (Party Mode SSE + REST + Ready Barrier + Monotonic NTP Time)
        .route("/api/playback/stream", get(playback::playback_stream))
        .route("/api/playback/command", post(playback::playback_command))
        .route("/api/playback/ready", post(playback::playback_ready))
        .route("/api/playback/state", get(playback::playback_state))
        .route("/api/playback/time", get(playback::playback_time))
        // 5. Scraper (Cover + Lyrics + Bilibili)
        .route(
            "/api/scraper/track/{id}/scrape",
            get(scraper::get_track_cover_status).post(scraper::post_track_scrape_cover),
        )
        .route("/api/scraper/batch/scrape", post(scraper::batch_scrape_cover))
        .route(
            "/api/scraper/track/{id}/scrape_lyrics",
            get(scraper::get_track_lyrics_status).post(scraper::post_track_scrape_lyrics),
        )
        .route(
            "/api/scraper/batch/scrape_lyrics",
            post(scraper::batch_scrape_lyrics),
        )
        .route("/api/scraper/lyrics/search", get(scraper::lyrics_search))
        .route(
            "/api/scraper/lyrics/bilibili/parse",
            post(scraper::bilibili_title_parse),
        )
        .route("/api/scraper/lyrics/bilibili", post(scraper::bilibili_lyrics))
        .route("/api/scraper/bili/search", get(bilibili::bili_search))
        .route("/api/scraper/bili/playurl", get(bilibili::bili_playurl))
        .route("/api/scraper/bili/proxy", get(bilibili::bili_proxy_stream))
        .route("/api/scraper/bili/download", post(bilibili::bili_download))
        .route("/api/scraper/bili/export", get(bilibili::bili_export))
        // 5b. Discover (NetEase) & Multi-source Online Playback / Config
        .route("/api/discover/home", get(discover::discover_home))
        .route("/api/discover/playlist/{id}", get(discover::discover_playlist))
        .route("/api/discover/album/{id}", get(discover::discover_album))
        .route("/api/discover/search", get(discover::discover_search))
        .route("/api/discover/lyrics/{id}", get(discover::discover_lyrics))
        .route(
            "/api/online/config",
            get(discover::get_online_config).put(discover::put_online_config),
        )
        .route(
            "/api/online/netease/account",
            get(discover::get_netease_account),
        )
        .route(
            "/api/online/netease/qr/create",
            post(discover::post_netease_qr_create),
        )
        .route(
            "/api/online/netease/qr/check",
            post(discover::post_netease_qr_check),
        )
        .route(
            "/api/online/netease/cookie",
            post(discover::post_netease_cookie).delete(discover::delete_netease_cookie),
        )
        .route("/api/online/playurl", get(discover::online_playurl))
        .route("/api/online/proxy", get(discover::online_proxy_stream))
        .route("/api/online/download", post(discover::online_download))
        .route("/api/online/export", get(discover::online_export))
        // 6. Audio Stream & Download (原生 Range，无需 Nginx)
        .route("/stream/{id}", get(stream::stream_audio))
        .route("/stream/{id}/download", get(stream::download_audio))
        // 7. Media covers
        .nest_service("/media", media_service)
        // 8. Embedded Vue SPA + Optional Reverse Proxy
        .fallback(fallback_handler)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            token_auth_middleware,
        ))
        // 放宽单次上传大小到 32MB（覆盖 1MB 分片 + multipart 头 + 封面上传）
        .layer(DefaultBodyLimit::max(32 * 1024 * 1024))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods(Any)
                .allow_headers(Any),
        )
        // Gzip 压缩：明确排除 SSE (text/event-stream) 与已压缩媒体流，保证派对模式零缓冲延迟
        .layer(
            CompressionLayer::new()
                .no_br()
                .no_deflate()
                .no_zstd()
                .compress_when(
                    SizeAbove::new(1024)
                        .and(NotForContentType::new("text/event-stream"))
                        .and(NotForContentType::new("audio/mpeg"))
                        .and(NotForContentType::new("audio/flac"))
                        .and(NotForContentType::new("audio/mp4"))
                        .and(NotForContentType::new("audio/ogg"))
                        .and(NotForContentType::IMAGES),
                ),
        )
        .with_state(state);

    api_router
}
