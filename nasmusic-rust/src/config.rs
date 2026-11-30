use clap::Parser;
use std::path::PathBuf;

/// NasMusic 单二进制本地音乐服务器（内置前端 + 音频流 + 反向代理）
#[derive(Parser, Debug, Clone)]
#[command(name = "nasmusic", version, about)]
pub struct Config {
    /// 监听地址，如 0.0.0.0:8000 或 0.0.0.0:80
    #[arg(long, env = "NASMUSIC_BIND", default_value = "0.0.0.0:8000")]
    pub bind: String,

    /// SQLite 数据库路径（默认兼容原 Django db.sqlite3）
    #[arg(long, env = "NASMUSIC_DB_PATH", default_value = "db.sqlite3")]
    pub db_path: PathBuf,

    /// 媒体文件目录（存放 covers/tracks/ 等封面图）
    #[arg(long, env = "NASMUSIC_MEDIA_DIR", default_value = "media")]
    pub media_dir: PathBuf,

    /// 可选：外置前端静态目录（不设置时直接使用编译进二进制的内置前端）
    #[arg(long, env = "NASMUSIC_WEB_DIR")]
    pub web_dir: Option<PathBuf>,

    /// 写操作访问令牌（设为空字符串则关闭鉴权）
    #[arg(long, env = "NASMUSIC_API_TOKEN", default_value = "change_me")]
    pub api_token: String,

    /// ffmpeg 可执行文件路径（用于 B 站 m4a faststart remux）
    #[arg(long, env = "NASMUSIC_FFMPEG_BIN", default_value = "ffmpeg")]
    pub ffmpeg_bin: String,

    /// 可选：额外反向代理规则，格式 "/prefix=http://127.0.0.1:9000"（可多次指定或用逗号分隔）
    #[arg(long, env = "NASMUSIC_PROXY", value_delimiter = ',')]
    pub proxy: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ProxyRule {
    pub prefix: String,
    pub target: String,
}

impl Config {
    pub fn parsed_proxy_rules(&self) -> Vec<ProxyRule> {
        self.proxy
            .iter()
            .filter_map(|raw| {
                let s = raw.trim();
                let (prefix, target) = s.split_once('=')?;
                let mut p = prefix.trim().to_string();
                if !p.starts_with('/') {
                    p.insert(0, '/');
                }
                let t = target.trim().trim_end_matches('/').to_string();
                if p.len() > 1 && (t.starts_with("http://") || t.starts_with("https://")) {
                    Some(ProxyRule { prefix: p, target: t })
                } else {
                    None
                }
            })
            .collect()
    }
}
