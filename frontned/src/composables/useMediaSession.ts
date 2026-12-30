// 接入浏览器 MediaSession API：
// 手机锁屏/通知栏、蓝牙耳机/车机按键、桌面媒体中心同步展示封面歌名与播放进度，
// 并接管播放/暂停/上曲/下曲/拖拽进度操作（兼容多设备同步与常规模式）。
import { watch, onUnmounted } from 'vue'
import { usePlayerStore } from '../stores/player'
import { getBiliImageUrl, getNeteaseImageUrl } from '../api'

export interface MediaSessionHandlers {
  onPlay: () => void
  onPause: () => void
  onPrev: () => void
  onNext: () => void
  onSeek: (time: number) => void
  onStop?: () => void
}

function buildArtwork(track: any, biliBlobUrl?: string): MediaImage[] {
  const fallback = `${window.location.origin}/icon-512.png`
  const raw = track?.track_cover

  // 关键：当歌曲有真实封面时，切勿把 512x512 占位图标放进同一个 artwork 数组！
  // Chrome Android 在高分屏上会按尺寸打分，512x512 会压过 300x300 的真实封面导致锁屏只显示应用图标。
  if (!raw || typeof raw !== 'string' || raw.startsWith('data:image/svg')) {
    return [{ src: fallback, sizes: '512x512', type: 'image/png' }]
  }

  if (track.is_bilibili) {
    // B 站封面有 Referer 防盗链，优先使用前端 no-referrer 预加载好的 blob URL
    const src = biliBlobUrl || getBiliImageUrl(raw, 'large')
    return [{ src }]
  }

  if (track.is_online) {
    return [{ src: getNeteaseImageUrl(raw, 500) }]
  }

  // 本地曲库封面：省略写死的 sizes/type，让浏览器自动识别真实尺寸与格式
  return [{ src: raw }]
}

export function useMediaSession(handlers: MediaSessionHandlers) {
  if (typeof navigator === 'undefined' || !('mediaSession' in navigator)) {
    return
  }

  const player = usePlayerStore()
  const ms = navigator.mediaSession
  let lastPosSyncAt = 0
  let boundAudioEl: HTMLAudioElement | null = null

  const safeSetAction = (action: MediaSessionAction, fn: MediaSessionActionHandler | null) => {
    try {
      ms.setActionHandler(action, fn)
    } catch {
      // 老版本浏览器或不支持该 action 时静默忽略
    }
  }

  const syncPositionState = (force = false) => {
    if (typeof ms.setPositionState !== 'function') return
    const now = Date.now()
    if (!force && now - lastPosSyncAt < 1000) return
    const dur = Number(player.duration)
    const pos = Number(player.currentTime)
    if (!Number.isFinite(dur) || dur <= 0) return
    const safePos = Math.min(dur, Math.max(0, Number.isFinite(pos) ? pos : 0))
    lastPosSyncAt = now
    try {
      ms.setPositionState({
        duration: dur,
        playbackRate: 1,
        position: safePos
      })
    } catch {
      // 某些内核在切歌瞬间可能拒绝 positionState，忽略即可
    }
  }

  const applyMetadata = (biliBlobUrl?: string) => {
    const t = player.currentTrack as any
    if (!t) {
      ms.metadata = null
      ms.playbackState = 'none'
      return
    }
    const cachedBili = t.is_bilibili ? (biliBlobUrl || player.biliCoverCache.get(t.bvid)) : undefined
    if (typeof MediaMetadata !== 'undefined') {
      try {
        ms.metadata = new MediaMetadata({
          title: t.title || '未知歌曲',
          artist: t.artist_name || t.author || '未知歌手',
          album: t.album_title || 'NasMusic',
          artwork: buildArtwork(t, cachedBili)
        })
      } catch {
        // 忽略个别内核构造异常
      }
    }
    ms.playbackState = player.isPlaying ? 'playing' : 'paused'
    syncPositionState(true)
  }

  // 注册系统级媒体控制回调
  safeSetAction('play', () => handlers.onPlay())
  safeSetAction('pause', () => handlers.onPause())
  safeSetAction('previoustrack', () => handlers.onPrev())
  safeSetAction('nexttrack', () => handlers.onNext())
  safeSetAction('stop', () => {
    if (handlers.onStop) handlers.onStop()
    else handlers.onPause()
  })
  safeSetAction('seekto', (details) => {
    if (typeof details.seekTime === 'number' && Number.isFinite(details.seekTime)) {
      handlers.onSeek(Math.max(0, details.seekTime))
      syncPositionState(true)
    }
  })
  safeSetAction('seekbackward', (details) => {
    const offset = details.seekOffset || 10
    handlers.onSeek(Math.max(0, (player.currentTime || 0) - offset))
    syncPositionState(true)
  })
  safeSetAction('seekforward', (details) => {
    const offset = details.seekOffset || 10
    const maxDur = player.duration || 0
    const next = (player.currentTime || 0) + offset
    handlers.onSeek(maxDur > 0 ? Math.min(maxDur, next) : next)
    syncPositionState(true)
  })

  // 当 <audio> 真正进入 playing 时再同步一次 metadata，避免 iOS Safari / Android Chrome 启动播放瞬间重置元信息
  const onAudioPlaying = () => {
    applyMetadata()
  }

  watch(
    () => player.audioElement,
    (el) => {
      if (boundAudioEl) {
        boundAudioEl.removeEventListener('playing', onAudioPlaying)
      }
      boundAudioEl = el
      if (boundAudioEl) {
        boundAudioEl.addEventListener('playing', onAudioPlaying)
      }
    },
    { immediate: true }
  )

  // 同步当前歌曲元信息（歌名、歌手、专辑、封面）
  watch(
    () => {
      const t = player.currentTrack as any
      return t ? `${t.id}|${t.title}|${t.artist_name}|${t.album_title}|${t.track_cover}` : ''
    },
    () => {
      applyMetadata()
      const t = player.currentTrack as any
      // B 站歌曲封面异步预加载为本地 blob 后再刷新一次锁屏封面，绕开防盗链
      if (t?.is_bilibili && t.track_cover && t.bvid && !player.biliCoverCache.has(t.bvid)) {
        const expectedBvid = t.bvid
        player.preloadBiliCover(getBiliImageUrl(t.track_cover, 'large'), t.bvid).then((blobUrl) => {
          const cur = player.currentTrack as any
          if (cur?.is_bilibili && cur.bvid === expectedBvid) {
            applyMetadata(blobUrl)
          }
        })
      }
    },
    { immediate: true }
  )

  // 同步播放/暂停态
  watch(
    () => player.isPlaying,
    (playing) => {
      ms.playbackState = player.currentTrack ? (playing ? 'playing' : 'paused') : 'none'
      syncPositionState(true)
    }
  )

  // 同步总时长与进度条
  watch(
    () => player.duration,
    () => syncPositionState(true)
  )
  watch(
    () => player.currentTime,
    () => syncPositionState(false)
  )

  onUnmounted(() => {
    if (boundAudioEl) {
      boundAudioEl.removeEventListener('playing', onAudioPlaying)
      boundAudioEl = null
    }
    const actions: MediaSessionAction[] = [
      'play',
      'pause',
      'previoustrack',
      'nexttrack',
      'stop',
      'seekto',
      'seekbackward',
      'seekforward'
    ]
    for (const a of actions) safeSetAction(a, null)
  })
}
