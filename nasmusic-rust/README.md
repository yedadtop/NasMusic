# NasMusic (Rust 单二进制版)

> 本文件是 `nasmusic-rust/` 子目录的快速参考。项目总览、部署与迁移请见仓库根目录 [`../README.md`](../README.md)。
> **安全提示**：本项目仅对写操作启用令牌鉴权，绝大多数读接口（曲库、播放列表、音频流/下载等）均无需鉴权，**请在个人内网/家庭局域网环境下使用，切勿直接暴露至公网**。

基于 **Rust + Axum + SQLite (bundled) + lofty + 内嵌 Vue 3 SPA** 重构的单文件音乐服务器，彻底告别 Python 虚拟环境、Gunicorn 进程调优和 Nginx 反向代理配置。

## 核心特性

- **真正单文件运行**：内置 Vue 3 前端静态资源（`rust-embed`）与 SQLite 引擎，直接提供 SPA 路由回落、`/media/` 封面、`/stream/` 原生 Range 流媒体与下载、`/api/` 全部接口。
- **100% 兼容旧客户端与数据**：
  - Web 前端与原生 Android TV 客户端**无需任何修改**。
  - 直接兼容原 Django 的 `db.sqlite3` 表结构与 `media/` 目录，拷过来即可无缝热迁移。
- **原生低延迟派对模式**：基于 Tokio 异步任务 + SSE（自动跳过 Gzip 缓冲），内存占用仅 15~30MB。
- **纯 Rust 全格式音频标签读写**：基于 `lofty`，支持 MP3 (ID3)、FLAC、M4A/MP4、OGG/Opus 的文本标签、内嵌歌词与封面读写。
- **纯 Rust 发现推荐与多平台音源引擎**：内建网易云 EAPI（支持扫码/Cookie 登录、发现页推荐、精准搜索与双语歌词）以及波点/酷我/酷狗/咪咕/GD 聚合/B 站多源自动降级、安全 Range 流代理、一键规范入库与 B 站关键词/时长过滤。
- **内置可选反向代理**：支持通过 `--proxy` 把指定路径转发到内网其他服务。

---

## 快速运行（Linux x86_64）

```bash
chmod +x nasmusic

# 最简启动（监听 8000 端口，使用当前目录的 db.sqlite3 与 media/）
./nasmusic

# 完整参数示例（支持命令行参数或环境变量）
./nasmusic \
  --bind 0.0.0.0:80 \
  --db-path /opt/nasmusic/db.sqlite3 \
  --media-dir /opt/nasmusic/media \
  --api-token "your_secret_token" \
  --ffmpeg-bin /usr/bin/ffmpeg
```

### 命令行参数 / 环境变量一览

| 参数 | 环境变量 | 默认值 | 说明 |
| :--- | :--- | :--- | :--- |
| `--bind` | `NASMUSIC_BIND` | `0.0.0.0:8000` | 监听地址与端口 |
| `--db-path` | `NASMUSIC_DB_PATH` | `db.sqlite3` | SQLite 数据库路径（可直接复用旧版） |
| `--media-dir` | `NASMUSIC_MEDIA_DIR` | `media` | 封面图等媒体目录 |
| `--web-dir` | `NASMUSIC_WEB_DIR` | *(无，使用内置)* | 可选：外置前端静态目录，方便不重新编译热更新前端 |
| `--api-token` | `NASMUSIC_API_TOKEN` | *(向导设置)* | 写操作访问令牌（显式指定优先，空字符串停用鉴权，不传则由首次初始化向导设置并持久化到 SQLite） |
| `--ffmpeg-bin` | `NASMUSIC_FFMPEG_BIN` | `ffmpeg` | 用于 B 站 m4a `moov` 前置 remux（可选） |
| `--proxy` | `NASMUSIC_PROXY` | *(无)* | 可选通用反向代理规则，如 `--proxy /alist=http://127.0.0.1:5244` |

---

## 迁移原 Python 数据

1. 把原 `backend/db.sqlite3` 和 `backend/media/` 复制到 Linux 服务器的 `/opt/nasmusic/` 目录。
2. 把编译好的 Linux x64 `nasmusic` 二进制放到 `/opt/nasmusic/nasmusic`。
3. 如使用 systemd 开机自启，参考本目录下的 `nasmusic.service`：
   ```bash
   sudo cp nasmusic.service /etc/systemd/system/
   sudo systemctl daemon-reload
   sudo systemctl enable --now nasmusic
   ```
4. 浏览器直接打开 `http://<服务器IP>:8000` 即可，无需 Nginx！

---

## 编译指南

### 1. Windows 本地编译与测试
```powershell
cd nasmusic-rust
cargo run -- --db-path ..\backend\db.sqlite3 --media-dir ..\backend\media
```

### 2. 在 Windows 上一键交叉编译 Linux x86_64 静态二进制
```powershell
# 首次准备（只需执行一次）
choco install zig -y
cargo install cargo-zigbuild

# 一键构建（自动打包前端 + 编译 Linux x64 静态产物）
cd nasmusic-rust
.\build-linux.ps1
```
产物位于：`nasmusic-rust\target\x86_64-unknown-linux-musl\release\nasmusic`
