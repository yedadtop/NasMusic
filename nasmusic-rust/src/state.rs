use crate::config::{Config, ProxyRule};
use crate::db::DbPool;
use crate::routes::playback::PlaybackHub;
use std::sync::Arc;
use tokio::sync::Mutex;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: DbPool,
    pub hub: Arc<PlaybackHub>,
    pub http: reqwest::Client,
    pub proxy_rules: Arc<Vec<ProxyRule>>,
    /// 防止 Bilibili WBI 密钥并发重复刷新
    pub wbi_cache: Arc<Mutex<Option<(String, String, std::time::Instant)>>>,
}

impl AppState {
    pub fn new(config: Config, db: DbPool) -> Self {
        let proxy_rules = config.parsed_proxy_rules();
        // 构建 HTTP 客户端（不走系统代理，避免内网 frp 代理干扰 B 站/QQ 音乐等请求）
        let http = reqwest::Client::builder()
            .no_proxy()
            .cookie_store(true)
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("failed to build reqwest client");

        Self {
            config: Arc::new(config),
            db,
            hub: Arc::new(PlaybackHub::new()),
            http,
            proxy_rules: Arc::new(proxy_rules),
            wbi_cache: Arc::new(Mutex::new(None)),
        }
    }
}
