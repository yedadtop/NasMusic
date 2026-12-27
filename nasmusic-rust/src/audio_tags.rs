use anyhow::{anyhow, Result};
use image::ImageFormat;
use lofty::config::WriteOptions;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey, ItemValue, Tag, TagExt, TagItem};
use regex::Regex;
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;

pub const SUPPORTED_EXTENSIONS: &[&str] = &["mp3", "flac", "ogg", "m4a"];

#[derive(Debug, Clone)]
pub struct AudioMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub lyrics: String,
    pub duration: f64,
    pub format: String,
    pub cover_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Default)]
pub struct AudioTechInfo {
    pub file_size: Option<u64>,
    pub bitrate: Option<u32>,
    pub sample_rate: Option<u32>,
    pub bit_depth: Option<u8>,
    pub channels: Option<u8>,
}

/// 读取音频文件的大小与音频流技术参数（码率、采样率、位深、声道数）
pub fn read_audio_tech_info(file_path: &Path) -> AudioTechInfo {
    let file_size = fs::metadata(file_path).ok().map(|m| m.len());
    let mut info = AudioTechInfo {
        file_size,
        ..Default::default()
    };
    if let Ok(p) = Probe::open(file_path) {
        if let Ok(probe) = p.guess_file_type() {
            if let Ok(tagged) = probe.read() {
                let props = tagged.properties();
                info.bitrate = props.audio_bitrate().or_else(|| props.overall_bitrate());
                info.sample_rate = props.sample_rate();
                info.bit_depth = props.bit_depth();
                info.channels = props.channels();
            }
        }
    }
    info
}

/// 拆分多歌手字符串（完全对齐原 Python scanner/utils.py 的 parse_artists）
pub fn parse_artists(artist_string: &str) -> Vec<String> {
    if artist_string.trim().is_empty() {
        return vec!["Unknown Artist".to_string()];
    }

    static ASIAN_RE: OnceLock<Regex> = OnceLock::new();
    static SPLIT_ASIAN_RE: OnceLock<Regex> = OnceLock::new();
    static SPLIT_LATIN_RE: OnceLock<Regex> = OnceLock::new();

    let has_asian = ASIAN_RE
        .get_or_init(|| Regex::new(r"[\u4e00-\u9fff\u3040-\u30ff\uac00-\ud7af]").unwrap())
        .is_match(artist_string);

    // Rust regex 不支持 lookbehind，先处理 " - " 再按分隔符拆分，效果等价
    let re = if has_asian {
        SPLIT_ASIAN_RE.get_or_init(|| {
            Regex::new(r"(?i)[\s/,&\-　\u{00A0}、·・;；|+_]+|\s+(?:feat\.|ft\.)+\s*").unwrap()
        })
    } else {
        SPLIT_LATIN_RE.get_or_init(|| {
            Regex::new(r"(?i)[/,&\-、·・;；|+_]+|\s+(?:feat\.|ft\.)+\s*|\s+-\s+").unwrap()
        })
    };

    let artists: Vec<String> = re
        .split(artist_string)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect();

    if artists.is_empty() {
        vec!["Unknown Artist".to_string()]
    } else {
        artists
    }
}

/// 从物理音频文件读取全部标签、歌词、时长与封面（按真实内容探测，不受扩展名欺骗影响）
pub fn read_audio_metadata(file_path: &Path) -> Result<AudioMetadata> {
    let tagged_file = Probe::open(file_path)?
        .guess_file_type()?
        .read()?;

    let duration = tagged_file.properties().duration().as_secs_f64();
    let default_title = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown")
        .to_string();
    let format = file_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let tag = tagged_file
        .primary_tag()
        .or_else(|| tagged_file.first_tag());

    let mut title = default_title;
    let mut artist = "Unknown Artist".to_string();
    let mut album = "Unknown Album".to_string();
    let mut lyrics = String::new();
    let mut cover_bytes = None;

    if let Some(t) = tag {
        if let Some(v) = t.title() {
            let s = v.trim();
            if !s.is_empty() {
                title = s.to_string();
            }
        }
        // 多歌手字段可能存在多个 Artist Item，用 " / " 拼接
        let artists: Vec<String> = t
            .get_strings(&ItemKey::TrackArtist)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        if !artists.is_empty() {
            artist = artists.join(" / ");
        } else if let Some(v) = t.artist() {
            let s = v.trim();
            if !s.is_empty() {
                artist = s.to_string();
            }
        }
        if let Some(v) = t.album() {
            let s = v.trim();
            if !s.is_empty() {
                album = s.to_string();
            }
        }
        // 歌词
        if let Some(l) = t.get_string(&ItemKey::Lyrics) {
            lyrics = l.to_string();
        } else {
            for item in t.items() {
                if let ItemKey::Unknown(k) = item.key() {
                    let kl = k.to_lowercase();
                    if matches!(kl.as_str(), "lyrics" | "unsyncedlyrics" | "syncedlyrics" | "lyric") {
                        if let Some(txt) = item.value().text() {
                            lyrics = txt.to_string();
                            break;
                        }
                    }
                }
            }
        }
        // 封面
        if let Some(pic) = t
            .pictures()
            .iter()
            .find(|p| p.pic_type() == PictureType::CoverFront)
            .or_else(|| t.pictures().first())
        {
            if !pic.data().is_empty() {
                cover_bytes = Some(pic.data().to_vec());
            }
        }
    }

    Ok(AudioMetadata {
        title,
        artist,
        album,
        lyrics,
        duration,
        format,
        cover_bytes,
    })
}

/// 仅提取内嵌歌词
pub fn read_embedded_lyrics(file_path: &Path) -> Option<String> {
    let meta = read_audio_metadata(file_path).ok()?;
    let trimmed = meta.lyrics.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean = if trimmed.chars().take(15).collect::<String>().contains("||") {
        trimmed.split_once("||").map(|(_, r)| r).unwrap_or(trimmed)
    } else {
        trimmed
    };
    Some(clean.trim().to_string())
}

/// 仅提取内嵌封面
pub fn read_embedded_cover(file_path: &Path) -> Option<Vec<u8>> {
    read_audio_metadata(file_path).ok()?.cover_bytes
}

/// 向物理音频文件写入文本标签（title / artist / album / 可选 album_artist / 可选 lyrics）
pub fn write_audio_tags(
    file_path: &Path,
    title: Option<&str>,
    artist: Option<&str>,
    album: Option<&str>,
    album_artist: Option<&str>,
    lyrics: Option<&str>,
) -> Result<()> {
    let mut tagged_file = Probe::open(file_path)?
        .guess_file_type()?
        .read()?;

    let tag_type = tagged_file.primary_tag_type();
    if tagged_file.tag_mut(tag_type).is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged_file
        .tag_mut(tag_type)
        .ok_or_else(|| anyhow!("无法创建或获取音频标签"))?;

    if let Some(t) = title {
        tag.set_title(t.to_string());
    }
    if let Some(a) = artist {
        tag.set_artist(a.to_string());
    }
    if let Some(al) = album {
        tag.set_album(al.to_string());
    }
    if let Some(aa) = album_artist {
        tag.insert_text(ItemKey::AlbumArtist, aa.to_string());
    }
    if let Some(lyr) = lyrics {
        tag.remove_key(&ItemKey::Lyrics);
        tag.insert(TagItem::new(
            ItemKey::Lyrics,
            ItemValue::Text(lyr.to_string()),
        ));
    }

    tag.save_to_path(file_path, WriteOptions::default())?;
    Ok(())
}

/// 向物理音频文件写入封面图片（JPEG 字节）
pub fn write_audio_cover(file_path: &Path, jpeg_bytes: &[u8]) -> Result<()> {
    let mut tagged_file = Probe::open(file_path)?
        .guess_file_type()?
        .read()?;

    let tag_type = tagged_file.primary_tag_type();
    if tagged_file.tag_mut(tag_type).is_none() {
        tagged_file.insert_tag(Tag::new(tag_type));
    }
    let tag = tagged_file
        .tag_mut(tag_type)
        .ok_or_else(|| anyhow!("无法创建或获取音频标签"))?;

    // 清除原有封面并写入新封面
    let pic_count = tag.picture_count();
    for _ in 0..pic_count {
        tag.remove_picture(0);
    }

    let pic = Picture::new_unchecked(
        PictureType::CoverFront,
        Some(MimeType::Jpeg),
        Some("Cover".to_string()),
        jpeg_bytes.to_vec(),
    );
    tag.push_picture(pic);

    tag.save_to_path(file_path, WriteOptions::default())?;
    Ok(())
}

/// 将任意图片字节转为 JPEG（可选缩放最大边长，可选居中裁剪为正方形）
pub fn encode_cover_jpeg(
    raw_bytes: &[u8],
    max_dim: Option<u32>,
    crop_square: bool,
) -> Result<Vec<u8>> {
    let mut img = image::load_from_memory(raw_bytes)?;
    if crop_square {
        let w = img.width();
        let h = img.height();
        let side = w.min(h);
        let left = (w - side) / 2;
        let top = (h - side) / 2;
        img = img.crop_imm(left, top, side, side);
    }
    if let Some(dim) = max_dim {
        if img.width() > dim || img.height() > dim {
            img = img.thumbnail(dim, dim);
        }
    }
    let rgb = img.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(rgb).write_to(&mut out, ImageFormat::Jpeg)?;
    Ok(out.into_inner())
}

/// 检测 MP4/M4A 是否需要 remux（moov 在 mdat 之后，或存在 moof/styp 分片标记）
pub fn mp4_needs_remux(file_path: &Path) -> bool {
    const SCAN_BYTES: u64 = 4 * 1024 * 1024;
    let Ok(mut f) = File::open(file_path) else {
        return false;
    };

    // 先检查前 8 字节是否像 ISO BMFF (ftyp / styp / moov / mdat / free / wide)
    let mut first_hdr = [0u8; 8];
    if f.read_exact(&mut first_hdr).is_err() {
        return false;
    }
    let first_type = &first_hdr[4..8];
    if !matches!(
        first_type,
        b"ftyp" | b"styp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip"
    ) {
        return false;
    }
    if f.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }

    let mut remaining = SCAN_BYTES;
    let mut saw_moov = false;
    let mut hdr = [0u8; 8];

    while remaining >= 8 {
        if f.read_exact(&mut hdr).is_err() {
            break;
        }
        let mut size = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
        let atom_type = &hdr[4..8];

        if size == 0 {
            return !saw_moov;
        }
        let mut header_len = 8u64;
        if size == 1 {
            let mut ext = [0u8; 8];
            if f.read_exact(&mut ext).is_err() {
                break;
            }
            size = u64::from_be_bytes(ext);
            header_len = 16;
        }

        if atom_type == b"moov" {
            saw_moov = true;
        } else if atom_type == b"moof" || atom_type == b"styp" {
            return true;
        } else if atom_type == b"mdat" && !saw_moov {
            return true;
        }

        if size < header_len {
            return !saw_moov;
        }
        let skip = size - header_len;
        if skip + header_len > remaining {
            break;
        }
        if f.seek(SeekFrom::Current(skip as i64)).is_err() {
            break;
        }
        remaining = remaining.saturating_sub(size);
    }

    false
}

/// 使用 ffmpeg 原地重封装 MP4/M4A（-c copy -movflags +faststart）
pub fn remux_audio_file(file_path: &Path, ffmpeg_bin: &str) -> bool {
    if !file_path.is_file() {
        return false;
    }
    let parent = match file_path.parent() {
        Some(p) => p,
        None => return false,
    };
    let ext = file_path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("m4a");
    let tmp_name = format!(".remux_{}.{}", uuid::Uuid::new_v4().simple(), ext);
    let tmp_path = parent.join(tmp_name);

    let output = Command::new(ffmpeg_bin)
        .args(["-y", "-loglevel", "error", "-i"])
        .arg(file_path)
        .args(["-c", "copy", "-movflags", "+faststart"])
        .arg(&tmp_path)
        .output();

    match output {
        Ok(out) if out.status.success() => {
            if fs::rename(&tmp_path, file_path).is_ok() {
                tracing::info!("[remux] 已重打包: {}", file_path.display());
                return true;
            }
            // 跨设备或 Windows 占用回退 copy + remove
            if fs::copy(&tmp_path, file_path).is_ok() {
                let _ = fs::remove_file(&tmp_path);
                tracing::info!("[remux] 已重打包(copy): {}", file_path.display());
                return true;
            }
            let _ = fs::remove_file(&tmp_path);
            false
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            tracing::warn!("[remux] ffmpeg 失败 {}: {}", file_path.display(), err.trim());
            let _ = fs::remove_file(&tmp_path);
            false
        }
        Err(e) => {
            tracing::warn!("[remux] 未找到或无法启动 ffmpeg ({}): {}", ffmpeg_bin, e);
            let _ = fs::remove_file(&tmp_path);
            false
        }
    }
}
