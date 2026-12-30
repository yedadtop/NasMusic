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

    /// 写操作访问令牌（可选：显式指定时优先使用；设为 "" 关闭鉴权；不指定时由首次访问向导设置并保存到 SQLite）
    #[arg(long, env = "NASMUSIC_API_TOKEN")]
    pub api_token: Option<String>,

    /// ffmpeg 可执行文件路径（用于 B 站 m4a faststart remux）
    #[arg(long, env = "NASMUSIC_FFMPEG_BIN", default_value = "ffmpeg")]
    pub ffmpeg_bin: String,

    /// 可选：额外反向代理规则，格式 "/prefix=http://127.0.0.1:9000"（可多次指定或用逗号分隔）
    #[arg(long, env = "NASMUSIC_PROXY", value_delimiter = ',')]
    pub proxy: Vec<String>,

    /// 禁止启动时自动打开浏览器（仅 Windows 默认自动打开）
    #[arg(long, env = "NASMUSIC_NO_OPEN", default_value_t = false)]
    pub no_open: bool,
}

#[derive(Debug, Clone)]
pub struct ProxyRule {
    pub prefix: String,
    pub target: String,
}

impl Config {
    /// 生成适合在浏览器中打开的本机访问地址（把 0.0.0.0 / [::] 转为 127.0.0.1）
    pub fn browser_url(&self) -> String {
        let addr = self.bind.trim();
        if let Some(port) = addr
            .strip_prefix("0.0.0.0:")
            .or_else(|| addr.strip_prefix("[::]:"))
            .or_else(|| addr.strip_prefix(":::"))
        {
            format!("http://127.0.0.1:{}", port)
        } else if addr.starts_with("http://") || addr.starts_with("https://") {
            addr.to_string()
        } else {
            format!("http://{}", addr)
        }
    }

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
