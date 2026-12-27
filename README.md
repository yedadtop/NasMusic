# NasMusic

**单二进制的本地音乐服务器**——Rust + Axum + 内嵌 Vue 3 SPA + SQLite，一个约 9.5 MB 的静态可执行文件搞定前端托管、REST API、原生 Range 流媒体、标签读写、音乐发现与多源在线播放、以及多设备同步播放。

不需要 Python 环境、不需要 uwsgi、不需要 Nginx。`./nasmusic` 跑起来就是完整服务。

除网页端外，另有**纯原生 Android TV 客户端**，专为 10 英尺观看距离和遥控器操作设计。

---

## 项目截图

<p align="center">
  <img src="screenshot/1.png" width="420" />
  <img src="screenshot/2.png" width="420" />
  <br />
  <img src="screenshot/3.png" width="420" />
  <img src="screenshot/4.png" width="420" />
  <br />
  <img src="screenshot/5.png" width="420" />
  <img src="screenshot/6.png" width="420" />
  <br />
  <img src="screenshot/9.png" width="420" />
  <img src="screenshot/10.png" width="420" />
  <br />
  <img src="screenshot/7.png" width="200" />
  <img src="screenshot/8.png" width="360" />
</p>

---

## 为什么是单二进制

| | 传统 Django 部署 | 本版本 |
|---|---|---|
| 运行时依赖 | Python + venv + 依赖包 | 无（musl 静态链接） |
| 进程模型 | uwsgi/gunicorn + 线程调优 | tokio 单进程 |
| 反向代理 | Nginx 托管静态 + 代理 API + X-Accel-Redirect | 内建，直接监听 80 |
| 内存占用 | 约 200 MB（3 个 uwsgi 进程） | **10~25 MB** |
| 冷启动 | 数秒 | **< 1 秒** |
| 部署动作 | 建环境、装依赖、迁移、配 Nginx | `scp` 一个文件 + `systemctl start` |

---

## 功能特性

- **单文件运行**：Vue 3 构建产物经 `rust-embed` 编译进二进制，SPA 深链回落、`/assets/` 长缓存、`/media/` 封面、`/stream/` 流媒体全部内建
- **原生 Range 流媒体**：`/stream/{id}` 支持 `Range` 断点续传与拖动定位，`/stream/{id}/download` 直接下载，不经过任何中间层
- **音乐发现与聚合搜索**：搜索页内建推荐歌单、新碟上架、热门榜单（飙升/新歌/热歌）、推荐新歌与歌单/专辑详情页；输入关键词聚合检索本地曲库、在线精准曲库与 Bilibili 原生视频
- **纯 Rust 多源在线播放与一键入库**：不依赖 Node.js，纯 Rust 实现网易云 EAPI（支持扫码登录与手动填 Cookie 解锁每日推荐）及多平台替源（波点 / 酷我 / 酷狗 / 咪咕 / GD 聚合 / Bilibili）按优先级自动降级；命中本地曲库自动优先直放无损；支持播放页手动切换音源、原版双语歌词，以及一键下载并写入标准标题/歌手/专辑/高清封面/LRC 歌词入库 NAS
- **在线音源与 B 站自定义过滤**：设置页提供「在线音源」面板，支持开关与调整各播放源顺序，并可配置 B 站搜索附加关键词（无结果自动回落）、排除关键词（如单曲循环、合集）与最大视频时长上限
- **派对模式（多设备同步）**：SSE 实时广播 + NTP 校时，多台设备同一时刻起播/暂停，播放中每 2.5 秒温和追平进度
- **纯 Rust 标签读写**：基于 `lofty`，支持 MP3 (ID3)、FLAC、M4A/MP4、OGG/Opus 的文本标签、内嵌歌词与封面读写，改完标签直接写回音频文件
- **扫描入库**：`walkdir` 遍历音乐目录，多歌手智能拆分，自动提取内嵌封面
- **封面 / 歌词刮削**：单首与批量刮削，含 Bilibili 音源搜索、歌词解析与下载，可选 `ffmpeg` 做 m4a `moov` 前置 remux
- **分片上传**：1 MB 分片 + 断点续传，`/api/upload/*` 四件套
- **回收站**：删除只移入 `.trash`，支持恢复与彻底删除
- **内置反向代理**：`--proxy /alist=http://127.0.0.1:5244` 可把内网其他服务挂在同一端口下
- **令牌鉴权**：写操作（POST/PUT/PATCH/DELETE）需 `Authorization: Bearer <token>`，读接口与流播放放行

---

## 快速开始

### 1. 拿到二进制

从 [Releases](../../releases) 下载，或自行编译（见下方[编译](#编译)）。产物是静态链接的 musl 二进制，`ldd` 无任何依赖。

### 2. 放好数据，直接跑

推荐**二进制、数据库、封面放同一个目录**，最省心：

```
/opt/nasmusic/
├── nasmusic            # 可执行文件
├── db.sqlite3          # SQLite 数据库（旁边会有 -wal / -shm）
└── media/covers/       # 封面目录
```

```bash
chmod +x nasmusic

# 最简：监听 8000，用当前目录的 db.sqlite3 与 media/
./nasmusic

# 完整参数
./nasmusic \
  --bind 0.0.0.0:80 \
  --db-path /opt/nasmusic/db.sqlite3 \
  --media-dir /opt/nasmusic/media \
  --api-token "换成你自己的令牌" \
  --ffmpeg-bin /usr/bin/ffmpeg
```

浏览器打开 `http://<服务器IP>` 即可。**不需要 Nginx，不需要任何反向代理。**

### 3. 命令行参数

| 参数 | 环境变量 | 默认值 | 说明 |
|---|---|---|---|
| `--bind` | `NASMUSIC_BIND` | `0.0.0.0:8000` | 监听地址与端口 |
| `--db-path` | `NASMUSIC_DB_PATH` | `db.sqlite3` | SQLite 数据库路径 |
| `--media-dir` | `NASMUSIC_MEDIA_DIR` | `media` | 封面等媒体目录 |
| `--web-dir` | `NASMUSIC_WEB_DIR` | *(内置)* | 可选：外置前端目录，改前端不必重新编译 |
| `--api-token` | `NASMUSIC_API_TOKEN` | `change_me` | 写操作令牌，**部署时务必改掉**；设为空字符串则停用鉴权 |
| `--ffmpeg-bin` | `NASMUSIC_FFMPEG_BIN` | `ffmpeg` | B 站 m4a remux 用（可选） |
| `--proxy` | `NASMUSIC_PROXY` | *(无)* | 通用反向代理，如 `--proxy /alist=http://127.0.0.1:5244` |

### 4. systemd（开机自启）

`nasmusic-rust/nasmusic.service` 是现成模板，改掉路径与令牌即可：

```bash
sudo cp nasmusic-rust/nasmusic.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now nasmusic
journalctl -u nasmusic -f
```

> 若用非 root 用户监听 80 端口，需要 `AmbientCapabilities=CAP_NET_BIND_SERVICE`（模板里已含）。
> 派对模式的 SSE 连接不会主动断开，建议设 `TimeoutStopSec=15` + `KillMode=mixed`，否则重启会一直等到 systemd 超时兜底。

---

## 从 Python 版迁移

数据格式完全兼容，不需要导出导入：

1. 停掉 Python 后端（**先停**，避免两个进程同时写一个库）
2. 把 `backend/db.sqlite3` 与 `backend/media/` 复制到目标目录
3. 把 `nasmusic` 二进制放到同一目录，按上面的参数启动
4. 前端与 Android TV 客户端**无需任何改动**

> ⚠️ **备份方式变了**。Rust 版会把库切成 WAL 模式，`db.sqlite3` 旁边常驻 `-wal` / `-shm`，
> 只拷主文件会丢最近写入的数据。正确做法：
>
> ```bash
> sqlite3 /opt/nasmusic/db.sqlite3 ".backup '/backup/nasmusic_$(date +%Y%m%d).sqlite3'"
> ```

---

## 编译

### Windows 本地调试

```powershell
cd nasmusic-rust
cargo run -- --db-path ..\backend\db.sqlite3 --media-dir ..\backend\media
```

### 交叉编译 Linux x86_64 静态二进制（Windows 上一条命令）

```powershell
# 首次准备
choco install zig -y
cargo install cargo-zigbuild

# 一键构建：先打包前端，再编译 musl 静态产物
cd nasmusic-rust
.\build-linux.ps1
```

产物：`nasmusic-rust/target/x86_64-unknown-linux-musl/release/nasmusic`

Linux 上编译用 `nasmusic-rust/build.sh`。二者都会先跑前端构建，把 `frontned/dist` 打进去再编译，所以**改完前端必须重新编译二进制**（或用 `--web-dir` 指外置目录）。

---

## 项目结构

```
NasMusic/
├── nasmusic-rust/          # ★ Rust 版（当前主推）
│   ├── src/
│   │   ├── main.rs         # 入口：路由装配、优雅关闭
│   │   ├── config.rs       # clap 参数 / 环境变量
│   │   ├── db.rs           # SQLite 连接池（r2d2）与查询
│   │   ├── auth.rs         # 写操作令牌校验
│   │   ├── state.rs        # 全局状态、缓存、派对模式会话
│   │   ├── online_config.rs# 在线音源优先级、Cookie 与 B 站过滤配置
│   │   ├── netease.rs      # 纯 Rust 网易云 EAPI（发现/搜索/歌词/扫码登录）
│   │   ├── providers.rs    # 多平台播放源自动降级引擎
│   │   ├── audio_tags.rs   # lofty 标签读写
│   │   ├── web.rs          # rust-embed 内嵌 SPA + SPA 回落
│   │   └── routes/         # library / stream / upload / scanner / discover
│   │                       # scraper / bilibili / playback / auth
│   ├── build-linux.ps1     # Windows 交叉编译
│   ├── build.sh            # Linux 原生编译
│   └── nasmusic.service    # systemd 模板
├── frontned/               # Vue 3 前端（目录名拼写就是 frontned）
├── nasmusic-tv/            # Android TV 原生客户端（Java + Gradle）
├── backend/                # Python / Django 旧版后端（保留，见其 README）
├── screenshot/             # 项目截图
├── 接口.txt                # REST API 文档
└── README.md
```

---

## 客户端

| 端 | 技术 | 说明 |
|---|---|---|
| Web | Vue 3 + Vite + Tailwind CSS | 随二进制内置，手机 / 平板 / 桌面响应式 |
| Android TV | 纯原生 Java | 只依赖 REST API，不套 WebView |

TV 端是独立原生应用，构建与遥控器操作说明见 [`nasmusic-tv/README.md`](nasmusic-tv/README.md)。

---

## 技术栈

**服务端**

- axum 0.8 + tokio（HTTP 与异步任务）
- rusqlite（bundled SQLite）+ r2d2 连接池
- lofty 0.22（音频标签）、image（封面处理）
- rust-embed（编译期嵌入前端）、tower-http（CORS / gzip / trace）
- reqwest + rustls（刮削、网易云、多平台音源与 B 站接口）
- aes + ecb + md-5 + qrcode（纯 Rust EAPI 加密与扫码登录 SVG 生成）

**前端**

- Vue 3.5 + Vue Router + Pinia + Vite 8
- Tailwind CSS 4 + Element Plus
- 构建目标 Chromium 99+（`frontned/src/style.css` 内做了 oklch 等特性的降级）

**Android TV**

- 纯原生 Java，界面全部自绘，依赖仅 RecyclerView + ZXing core
- minSdk 26 / targetSdk 28，适配 Android 9 机顶盒

---

## 关于 Python 版

仓库的 `backend/` 目录是**已被取代的 Django 实现**——最初版本，功能完整但部署链条长（Python 环境 + uwsgi + Nginx + 单进程约束）。

它现在只作参考保留：遇到「Rust 版某个接口行为和以前不一样」时，可以对照原实现排查。部署说明、架构细节与全部历史配置都在 [`backend/README.md`](backend/README.md)，**新部署请直接用 Rust 版**。

---

## API 文档

完整的 REST API 说明见 [`接口.txt`](接口.txt)。Rust 版与 Python 版接口路径一致，客户端可直接互换。

---

## 许可证

MIT License
