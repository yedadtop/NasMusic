// 统一的播放流地址构造：
// 1. 本地歌曲直连 /stream/
// 2. 在线歌曲（网易云发现/搜索）优先命中本地无损，否则走 /api/online/playurl 多源解析 + /api/online/proxy
// 3. B站原生歌曲走 /api/scraper/bili/playurl + /api/scraper/bili/proxy
import request, { STREAM_BASE_URL } from '../api'

export interface ResolveStreamOptions {
  preferSource?: string
  exclude?: string[]
  localFirst?: boolean
}

export interface OnlineSourceMeta {
  source: string
  source_name: string
  quality: string
  ext?: string
  available_sources?: Array<{ id: string; name: string; enabled: boolean }>
}

export async function getStreamUrl(
  track: any,
  options: ResolveStreamOptions = {}
): Promise<string> {
  if (!track) throw new Error('无效的歌曲')

  if (track.is_online) {
    const prefer = (options.preferSource || '').trim().toLowerCase()
    const exclude = (options.exclude || []).filter(Boolean)
    const allowLocal = options.localFirst !== false && !exclude.includes('local')

    // 命中本地曲库且未强制指定其他在线源 → 直接播本地无损
    if (track.local_track_id && allowLocal && (!prefer || prefer === 'local')) {
      const fmt = (track.local_format || '本地').toUpperCase()
      track._resolvedSource = {
        source: 'local',
        source_name: '本地曲库',
        quality: fmt,
      } as OnlineSourceMeta
      return `${STREAM_BASE_URL}/stream/${track.local_track_id}/`
    }

    const params: Record<string, any> = {
      title: track.title || '',
      artist: track.artist_name || '',
      duration_ms: track.duration_ms || Math.round((track.duration || 0) * 1000),
    }
    if (track.netease_id) params.netease_id = track.netease_id
    if (prefer && prefer !== 'local') params.prefer_source = prefer
    if (exclude.length > 0) {
      params.exclude = exclude.filter((s) => s !== 'local').join(',')
    }

    const res = await request.get('/online/playurl/', { params, timeout: 25000 })
    if (res.data?.success && res.data?.proxy_url) {
      track._resolvedSource = {
        source: res.data.source,
        source_name: res.data.source_name,
        quality: res.data.quality,
        ext: res.data.ext,
        available_sources: res.data.available_sources || [],
      } as OnlineSourceMeta
      return `${STREAM_BASE_URL}${res.data.proxy_url}`
    }
    throw new Error(res.data?.message || '所有在线音源均无法解析')
  }

  if (track.is_bilibili) {
    const res = await request.get('/scraper/bili/playurl/', { params: { bvid: track.bvid } })
    if (res.data.audio_url) {
      return `${STREAM_BASE_URL}/api/scraper/bili/proxy/?url=${encodeURIComponent(res.data.audio_url)}`
    }
    throw new Error('获取B站播放链接失败')
  }

  return `${STREAM_BASE_URL}/stream/${track.id}/`
}

// 曲目指纹：多设备同步时用于比对本地曲目与远端会话是否为同一首
export function trackFingerprint(track: any): string {
  if (!track) return ''
  if (track.is_online) return `n${track.netease_id || track.id}`
  return track.is_bilibili ? `b${track.bvid}` : `t${track.id}`
}
