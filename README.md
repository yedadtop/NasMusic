# NasMusic

单二进制本地音乐服务器（Rust + Axum + 内嵌 Vue 3 + SQLite），零外部依赖，开箱即用，另提供纯原生 Android TV 客户端。

> [!IMPORTANT]
> **请在个人内网 / 家庭局域网环境下使用**：本项目为个人自托管设计，鉴权令牌仅保护修改、删除、上传、扫描等**写操作**；曲库列表、播放列表、封面、音频流与下载等**绝大多数读接口均无需鉴权**，开箱即可免登录收听。**请勿直接暴露至公网**；如需远程访问，建议通过 Tailscale / WireGuard 等内网组网或额外的前置身份认证网关访问。

---

## 界面预览

<p align="center">
  <img src="screenshot/播放列表.webp" alt="播放列表" width="420" />
  <img src="screenshot/播放详情.webp" alt="播放详情" width="420" />
  <br />
  <img src="screenshot/搜索页.webp" alt="发现与搜索" width="420" />
  <img src="screenshot/设置.webp" alt="设置" width="420" />
  <br />
  <img src="screenshot/手动歌词编辑页面.webp" alt="LRC 歌词编辑器（黑夜模式）" width="420" />
  <img src="screenshot/手机端横屏.webp" alt="手机端横屏" width="420" />
  <br />
  <img src="screenshot/手机端播放详情页面.webp" alt="手机端播放详情" width="210" />
</p>

---

## 功能特性

- **单二进制部署**：前端通过 `rust-embed` 内嵌进约 10 MB 静态可执行文件，自带静态托管、API 与音频流服务
- **iOS 风格界面、PWA 与黑夜模式**：支持浅色 / OLED 纯黑切换、PWA 添加到主屏幕独立运行，以及 MediaSession 锁屏与蓝牙耳机媒体控制，适配桌面端、手机竖屏与横屏
- **自定义播放列表（歌单）**：支持新建/编辑/删除播放列表、自动生成 2×2 四宫格拼图封面、任意本地歌曲 `•••` 菜单一键收藏（支持弹窗内快捷新建），支持按加入顺序与歌名排序
- **虚拟滚动与跨页定位**：本地曲库采用全量轻量拉取 + 虚拟滚动渲染，支持从搜索/歌单/专辑等任意页面一键跳回并精准定位当前歌曲，同时实现真·全曲库随机播放
- **自动热备与回收站维护**：基于 SQLite `VACUUM INTO` 每日自动热备数据库至 `<media>/backups/`（支持设置页立即备份与下载），支持回收站按天数自动清理过期文件
- **原生 Range 流媒体**：支持断点续传、拖动定位与直接下载
- **多设备同步播放**：Web Audio 硬件时钟预约起播、单调时钟 NTP 校时、全员就绪屏障、延迟微调与 1Hz 节拍校准
- **发现与聚合搜索**：内置推荐歌单、新碟、榜单与每日推荐，支持本地曲库、在线曲库与 Bilibili 聚合搜索
- **多源在线播放与导出**：纯 Rust 网易云 EAPI（扫码 / Cookie 登录）+ 多平台音源自动降级与手动切源，支持一键保存到 NAS 或直接下载（自动内嵌封面与歌词）
- **标签编辑与重刮预览**：基于 `lofty` 直接读写 MP3 / FLAC / M4A / OGG 标签、封面与歌词；支持已有封面/歌词重新刮削、多候选预览与保存生效
- **LRC 歌词打点编辑器**：内置逐行打点、倍速播放、偏移微调、双语翻译对齐与 LRC 导出
- **曲库管理**：目录递归扫描、多歌手拆分、批量封面/歌词刮削、1 MB 分片上传、回收站恢复
- **首次初始化与安全扩展**：未指定 `--api-token` 时首次打开网页弹出初始化向导，一键设置访问令牌与音乐库路径并自动锁定；写操作 Bearer Token 鉴权、内置通用反向代理（`--proxy`）、B 站搜索自定义过滤规则
- **Android TV 客户端**：纯原生 Java 实现，遥控器操作，详见 [`nasmusic-tv/README.md`](nasmusic-tv/README.md)

---

## 快速开始

### 1. 运行

从 [Releases](../../releases) 下载二进制，或自行编译后运行：

```bash
chmod +x nasmusic

# 默认监听 8000，使用当前目录的 db.sqlite3 与 media/
./nasmusic

# 生产示例
./nasmusic \
  --bind 0.0.0.0:80 \
  --db-path /opt/nasmusic/db.sqlite3 \
  --media-dir /opt/nasmusic/media \
  --api-token "your_secret_token" \
  --ffmpeg-bin /usr/bin/ffmpeg
```

### 2. 参数与环境变量

| 参数 | 环境变量 | 默认值 | 说明 |
|---|---|---|---|
| `--bind` | `NASMUSIC_BIND` | `0.0.0.0:8000` | 监听地址与端口 |
| `--db-path` | `NASMUSIC_DB_PATH` | `db.sqlite3` | SQLite 数据库路径 |
| `--media-dir` | `NASMUSIC_MEDIA_DIR` | `media` | 封面等媒体文件目录 |
| `--web-dir` | `NASMUSIC_WEB_DIR` | *(内置)* | 外置前端目录（可选） |
| `--api-token` | `NASMUSIC_API_TOKEN` | *(向导设置)* | 写操作令牌；显式指定优先，空字符串停用鉴权，不传则由首次初始化向导设置并存入 SQLite |
| `--ffmpeg-bin` | `NASMUSIC_FFMPEG_BIN` | `ffmpeg` | m4a remux 路径（可选） |
| `--proxy` | `NASMUSIC_PROXY` | *(无)* | 反向代理，如 `/alist=http://127.0.0.1:5244` |

### 3. systemd

模板位于 [`nasmusic-rust/nasmusic.service`](nasmusic-rust/nasmusic.service)：

```bash
sudo cp nasmusic-rust/nasmusic.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now nasmusic
```

> 数据库运行在 SQLite WAL 模式，备份请使用：
> `sqlite3 /opt/nasmusic/db.sqlite3 ".backup '/backup/nasmusic.sqlite3'"`

---

## 编译

```powershell
# Windows 交叉编译 Linux x86_64 静态二进制（需 zig + cargo-zigbuild）
cd nasmusic-rust
.\build-linux.ps1
```

Linux 原生编译运行 `nasmusic-rust/build.sh`。产物输出至 `nasmusic-rust/target/x86_64-unknown-linux-musl/release/nasmusic`。

---

## 目录结构

```
NasMusic/
├── nasmusic-rust/    # Rust 后端（主推）
├── frontned/         # Vue 3 + Vite + Tailwind CSS 前端
├── nasmusic-tv/      # Android TV 原生客户端
├── backend/          # 旧版 Django 后端（归档参考）
├── screenshot/       # 项目截图
└── 接口.txt           # REST API 文档
```

---

## 技术栈

- **服务端**：Rust · Axum 0.8 · Tokio · SQLite (rusqlite + r2d2) · lofty · reqwest · rust-embed
- **前端**：Vue 3 · Pinia · Vite 8 · Tailwind CSS 4 · Element Plus · Web Audio API（兼容 Chromium 99+）
- **TV 端**：Android 原生 Java（minSdk 26）

---

## 文档与许可

- REST API 说明：[`接口.txt`](接口.txt)
- 许可证：MIT License
