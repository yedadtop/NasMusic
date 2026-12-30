use crate::config::{Config, ProxyRule};
use crate::db::DbPool;
use crate::routes::playback::PlaybackHub;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Instant;
use tokio::sync::Mutex;

#[derive(Clone, Debug)]
pub struct RuntimeAuth {
    pub initialized: bool,
    pub token: String,
    pub locked_by_cli: bool,
}

#[derive(Clone)]
pub struct CacheEntry {
    pub value: Value,
    pub expires_at: Instant,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub db: DbPool,
    pub runtime_auth: Arc<RwLock<RuntimeAuth>>,
    pub hub: Arc<PlaybackHub>,
    pub http: reqwest::Client,
    /// 无共享 Cookie 池的 HTTP 客户端（用于网易云与第三方音源，避免不同账号/源互相污染 Cookie）
    pub http_stateless: reqwest::Client,
    pub proxy_rules: Arc<Vec<ProxyRule>>,
    /// 防止 Bilibili WBI 密钥并发重复刷新
    pub wbi_cache: Arc<Mutex<Option<(String, String, Instant)>>>,
    /// 发现页/歌单/专辑/歌词内存缓存
    pub discover_cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
    /// 播放地址解析结果短时缓存
    pub playurl_cache: Arc<Mutex<HashMap<String, CacheEntry>>>,
}

impl AppState {
    pub fn new(config: Config, db: DbPool) -> Self {
        let runtime_auth = load_initial_auth(&config, &db);
        let proxy_rules = config.parsed_proxy_rules();
        // 构建 HTTP 客户端（不走系统代理，避免内网 frp 代理干扰 B 站/QQ 音乐等请求）
        let http = reqwest::Client::builder()
            .no_proxy()
            .cookie_store(true)
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .expect("failed to build reqwest client");

        let http_stateless = reqwest::Client::builder()
            .no_proxy()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36")
            .timeout(std::time::Duration::from_secs(20))
            .build()
            .expect("failed to build stateless reqwest client");

        Self {
            config: Arc::new(config),
            db,
            runtime_auth: Arc::new(RwLock::new(runtime_auth)),
            hub: Arc::new(PlaybackHub::new()),
            http,
            http_stateless,
            proxy_rules: Arc::new(proxy_rules),
            wbi_cache: Arc::new(Mutex::new(None)),
            discover_cache: Arc::new(Mutex::new(HashMap::new())),
            playurl_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn get_cached(
        cache: &Arc<Mutex<HashMap<String, CacheEntry>>>,
        key: &str,
    ) -> Option<Value> {
        let map = cache.lock().await;
        if let Some(entry) = map.get(key) {
            if entry.expires_at > Instant::now() {
                return Some(entry.value.clone());
            }
        }
        None
    }

    pub async fn set_cached(
        cache: &Arc<Mutex<HashMap<String, CacheEntry>>>,
        key: String,
        value: Value,
        ttl_secs: u64,
    ) {
        let mut map = cache.lock().await;
        if map.len() > 500 {
            let now = Instant::now();
            map.retain(|_, v| v.expires_at > now);
        }
        map.insert(
            key,
            CacheEntry {
                value,
                expires_at: Instant::now() + std::time::Duration::from_secs(ttl_secs),
            },
        );
    }

    pub fn auth_snapshot(&self) -> RuntimeAuth {
        self.runtime_auth
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub async fn clear_discover_cache(&self) {
        self.discover_cache.lock().await.clear();
        self.playurl_cache.lock().await.clear();
    }
}

fn load_initial_auth(config: &Config, db: &DbPool) -> RuntimeAuth {
    if let Some(cli_token) = &config.api_token {
        return RuntimeAuth {
            initialized: true,
            token: cli_token.clone(),
            locked_by_cli: true,
        };
    }

    let Ok(conn) = db.get() else {
        return RuntimeAuth {
            initialized: false,
            token: String::new(),
            locked_by_cli: false,
        };
    };

    let setup_done: Option<String> = conn
        .query_row(
            "SELECT value FROM scanner_systemconfig WHERE key = 'setup_completed'",
            [],
            |r| r.get(0),
        )
        .ok();

    if setup_done.as_deref() == Some("1") {
        let db_token: String = conn
            .query_row(
                "SELECT value FROM scanner_systemconfig WHERE key = 'api_token'",
                [],
                |r| r.get(0),
            )
            .unwrap_or_default();
        return RuntimeAuth {
            initialized: true,
            token: db_token,
            locked_by_cli: false,
        };
    }

    RuntimeAuth {
        initialized: false,
        token: String::new(),
        locked_by_cli: false,
    }
}
