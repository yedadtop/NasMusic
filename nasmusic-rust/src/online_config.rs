use crate::db::now_str;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const KEY_ONLINE_CONFIG: &str = "online_config";
pub const KEY_NETEASE_COOKIE: &str = "netease_cookie";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceItem {
    pub id: String,
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OnlineConfig {
    pub sources: Vec<SourceItem>,
    pub prefer_flac: bool,
    pub local_first: bool,
    pub bili_append_keyword: String,
    pub bili_append_fallback: bool,
    pub bili_exclude_keywords: Vec<String>,
    pub bili_max_duration_min: u32,
}

pub fn default_sources() -> Vec<SourceItem> {
    vec![
        SourceItem {
            id: "netease".to_string(),
            name: "网易云直链".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "bodian".to_string(),
            name: "波点音乐".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "kuwo".to_string(),
            name: "酷我音乐".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "kugou".to_string(),
            name: "酷狗音乐".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "migu".to_string(),
            name: "咪咕音乐".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "pyncmd".to_string(),
            name: "GD聚合源".to_string(),
            enabled: true,
        },
        SourceItem {
            id: "bilibili".to_string(),
            name: "Bilibili".to_string(),
            enabled: true,
        },
    ]
}

impl Default for OnlineConfig {
    fn default() -> Self {
        Self {
            sources: default_sources(),
            prefer_flac: true,
            local_first: true,
            bili_append_keyword: String::new(),
            bili_append_fallback: true,
            bili_exclude_keywords: vec![
                "单曲循环".to_string(),
                "一小时".to_string(),
                "1小时".to_string(),
                "合集".to_string(),
                "串烧".to_string(),
            ],
            bili_max_duration_min: 15,
        }
    }
}

impl OnlineConfig {
    /// 补齐新增默认源、去掉未知源并保持用户已保存的顺序与开关状态
    pub fn normalized(mut self) -> Self {
        let defaults = default_sources();
        let mut out = Vec::new();
        for s in self.sources {
            if let Some(def) = defaults.iter().find(|d| d.id == s.id) {
                if !out.iter().any(|x: &SourceItem| x.id == s.id) {
                    out.push(SourceItem {
                        id: def.id.clone(),
                        name: def.name.clone(),
                        enabled: s.enabled,
                    });
                }
            }
        }
        for def in defaults {
            if !out.iter().any(|x| x.id == def.id) {
                out.push(def);
            }
        }
        self.sources = out;
        self.bili_append_keyword = self.bili_append_keyword.trim().to_string();
        self.bili_exclude_keywords = self
            .bili_exclude_keywords
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        self
    }

    pub fn enabled_source_ids(&self) -> Vec<String> {
        self.sources
            .iter()
            .filter(|s| s.enabled)
            .map(|s| s.id.clone())
            .collect()
    }
}

pub fn get_config_value(conn: &Connection, key: &str) -> Option<String> {
    conn.query_row(
        "SELECT value FROM scanner_systemconfig WHERE key = ?1",
        params![key],
        |row| row.get::<_, String>(0),
    )
    .optional()
    .ok()
    .flatten()
}

pub fn set_config_value(conn: &Connection, key: &str, value: &str, desc: &str) -> rusqlite::Result<()> {
    let now = now_str();
    let updated = conn.execute(
        "UPDATE scanner_systemconfig SET value = ?1, description = ?2, updated_at = ?3 WHERE key = ?4",
        params![value, desc, now, key],
    )?;
    if updated == 0 {
        conn.execute(
            "INSERT INTO scanner_systemconfig (key, value, description, updated_at) VALUES (?1, ?2, ?3, ?4)",
            params![key, value, desc, now],
        )?;
    }
    Ok(())
}

pub fn load_online_config(conn: &Connection) -> OnlineConfig {
    get_config_value(conn, KEY_ONLINE_CONFIG)
        .and_then(|raw| serde_json::from_str::<OnlineConfig>(&raw).ok())
        .map(OnlineConfig::normalized)
        .unwrap_or_default()
}

pub fn save_online_config(conn: &Connection, cfg: &OnlineConfig) -> rusqlite::Result<()> {
    let norm = cfg.clone().normalized();
    let raw = serde_json::to_string(&norm).unwrap_or_else(|_| "{}".to_string());
    set_config_value(conn, KEY_ONLINE_CONFIG, &raw, "在线音源与B站过滤配置")
}

pub fn load_netease_cookie(conn: &Connection) -> String {
    get_config_value(conn, KEY_NETEASE_COOKIE)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

pub fn save_netease_cookie(conn: &Connection, cookie: &str) -> rusqlite::Result<()> {
    set_config_value(
        conn,
        KEY_NETEASE_COOKIE,
        cookie.trim(),
        "网易云音乐账号 Cookie",
    )
}
