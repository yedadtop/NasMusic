// src/utils/directDownload.ts
// 统一的浏览器直接下载工具：
// - 本地曲目 / 已入库在线曲目：直连 /stream/{id}/download/ 秒下
// - 在线曲目 / Bilibili 曲目：走 /api/online/export/ 与 /api/scraper/bili/export/，由后端封装封面与歌词后下载
import { STREAM_BASE_URL } from '../api'

export type DownloadTrackKind = 'local' | 'online' | 'bili'

function triggerAnchorDownload(href: string, filename?: string) {
  const a = document.createElement('a')
  a.href = href
  if (filename) a.download = filename
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
}

function parseFilenameFromDisposition(disposition: string | null, fallback: string): string {
  if (!disposition) return fallback
  const starMatch = disposition.match(/filename\*\s*=\s*UTF-8''([^;]+)/i)
  if (starMatch && starMatch[1]) {
    try {
      return decodeURIComponent(starMatch[1].trim())
    } catch {}
  }
  const plainMatch = disposition.match(/filename\s*=\s*"?([^";]+)"?/i)
  if (plainMatch && plainMatch[1]) {
    return plainMatch[1].trim()
  }
  return fallback
}

export async function directDownloadTrack(track: any, kind: DownloadTrackKind): Promise<string> {
  if (!track) throw new Error('无效的歌曲')

  // 本地歌曲或已存在于本地曲库的在线歌曲：直接走高速本地下载接口
  if (kind === 'local' || (kind === 'online' && track.local_track_id)) {
    const id = kind === 'local' ? track.id : track.local_track_id
    triggerAnchorDownload(`${STREAM_BASE_URL}/stream/${id}/download/`)
    return `正在下载「${track.title}」`
  }

  let endpoint = ''
  let fallbackExt = 'mp3'
  if (kind === 'bili') {
    const params = new URLSearchParams()
    if (track.bvid) params.set('bvid', String(track.bvid))
    if (track.title) params.set('title', String(track.title))
    if (track.author || track.artist_name) params.set('author', String(track.author || track.artist_name))
    if (track.track_cover) params.set('cover', String(track.track_cover))
    endpoint = `${STREAM_BASE_URL}/api/scraper/bili/export/?${params.toString()}`
    fallbackExt = 'm4a'
  } else {
    const params = new URLSearchParams()
    if (track.netease_id) params.set('netease_id', String(track.netease_id))
    if (track.title) params.set('title', String(track.title))
    if (track.artist_name) params.set('artist_name', String(track.artist_name))
    if (track.album_title) params.set('album_title', String(track.album_title))
    if (track.track_cover) params.set('track_cover', String(track.track_cover))
    const durMs = track.duration_ms || Math.round((track.duration || 0) * 1000)
    if (durMs > 0) params.set('duration_ms', String(durMs))
    endpoint = `${STREAM_BASE_URL}/api/online/export/?${params.toString()}`
  }

  const resp = await fetch(endpoint, { credentials: 'same-origin' })
  if (!resp.ok) {
    let msg = `下载失败 (HTTP ${resp.status})`
    try {
      const data = await resp.json()
      if (data?.message) msg = data.message
    } catch {}
    throw new Error(msg)
  }

  const blob = await resp.blob()
  const artist = track.artist_name || track.author || ''
  const fallbackName = artist
    ? `${track.title} - ${artist}.${fallbackExt}`
    : `${track.title}.${fallbackExt}`
  const filename = parseFilenameFromDisposition(resp.headers.get('Content-Disposition'), fallbackName)

  const blobUrl = URL.createObjectURL(blob)
  triggerAnchorDownload(blobUrl, filename)
  setTimeout(() => URL.revokeObjectURL(blobUrl), 60_000)
  return `已开始下载「${track.title}」`
}
