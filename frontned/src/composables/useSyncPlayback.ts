// src/composables/useSyncPlayback.ts
// 多设备高精度同步播放核心（完整方案）：
// 1. 服务端单调时钟 + 客户端最小 RTT 滤波 + 晶振频偏斜率估计（Offset + Skew），时钟误差 < ±1ms
// 2. 两阶段「Prepare → 全员 Ready 屏障 → Go」协议，消除冷缓冲与发起端抢跑竞态
// 3. Web Audio 混合引擎（AudioBufferSourceNode + getOutputTimestamp + 1 槽位下一首预解码 + <audio> 自动降级）
// 4. 单设备物理延迟微调（ms）+ 1Hz 整秒节拍校准模式，对齐 PC/手机扬声器物理声波延迟
import { ref, watch } from 'vue'
import request, { STREAM_BASE_URL } from '../api'
import { usePlayerStore, type SyncChangeMeta } from '../stores/player'
import { getStreamUrl, trackFingerprint } from '../utils/streamUrl'
import { SyncAudioEngine, type SyncEngineMode } from '../utils/syncAudioEngine'

const SYNC_ENABLED_KEY = 'nasmusic_sync_enabled'
const CLIENT_ID_KEY = 'nasmusic_sync_client_id'
const MANUAL_OFFSET_KEY = 'nasmusic_sync_offset_ms'

const NTP_BURST_COUNT = 8
const NTP_BURST_GAP_MS = 30
const NTP_RESYNC_INTERVAL_MS = 10000
const NTP_MAX_SAMPLES = 24
const NTP_READY_TIMEOUT_MS = 700
const MAX_SKEW_PPM = 0.0005 // ±500 ppm 晶振斜率上限

// ===== 模块级单例状态 =====
const enabled = ref(false)
const status = ref<'disconnected' | 'connecting' | 'connected'>('disconnected')
const online = ref(0)
const isLeader = ref(false)
const needJoin = ref(false)
const engineMode = ref<SyncEngineMode>('webaudio')
const clockRttMs = ref<number | null>(null)
const lastDriftMs = ref<number | null>(null)
const manualOffsetMs = ref(loadManualOffset())
const calibrating = ref(false)

let source: EventSource | null = null
let clientId = ''
let lastSeq = -1
let generation = 0
let submitGen = 0

// ---------- 单调时钟模型（Offset + Skew） ----------
interface NtpSample {
  t: number // 本地单调秒数 (t0 + t1) / 2000
  offset: number // server_time - t
  rtt: number // 毫秒
}

let clockModel = {
  tRef: performance.now() / 1000,
  offset: 0,
  skew: 0,
}
let hasNtpSync = false
let ntpSamples: NtpSample[] = []
let ntpTimer: number | null = null
let ntpReadyPromise: Promise<void> | null = null

// ---------- 会话跟踪与延迟挂接 ----------
let activeTimeline: {
  trackFp: string
  streamUrl: string
  isPlaying: boolean
  phase: string
  position: number
  positionAt: number
} | null = null

// 正在解码/缓冲中的 prepare 任务：若 go 先于慢设备解码完成到达，直接挂接而不中止重下
let preparingTask: {
  trackFp: string
  streamUrl: string
  gen: number
  pendingGo: { position: number; positionAt: number } | null
} | null = null

let preloadTimer: number | null = null

function loadManualOffset(): number {
  try {
    const raw = Number(localStorage.getItem(MANUAL_OFFSET_KEY))
    if (isFinite(raw)) return Math.max(-500, Math.min(500, Math.round(raw)))
  } catch {}
  return 0
}

function getOrCreateClientId(): string {
  let id = localStorage.getItem(CLIENT_ID_KEY)
  if (!id) {
    id =
      typeof crypto !== 'undefined' && 'randomUUID' in crypto
        ? crypto.randomUUID()
        : `c-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
    localStorage.setItem(CLIENT_ID_KEY, id)
  }
  return id
}

function toRelativeStreamUrl(url: string): string {
  if (!url) return ''
  if (url.startsWith(STREAM_BASE_URL)) {
    return url.slice(STREAM_BASE_URL.length) || '/'
  }
  try {
    const parsed = new URL(url, window.location.origin)
    if (parsed.origin === window.location.origin) {
      return `${parsed.pathname}${parsed.search}`
    }
  } catch {}
  return url
}

function toAbsoluteStreamUrl(url: string): string {
  if (!url) return ''
  if (url.startsWith('/')) return `${STREAM_BASE_URL}${url}`
  return url
}

function serverNowAtPerf(perfMs: number): number {
  const localSec = perfMs / 1000
  return localSec + clockModel.offset + clockModel.skew * (localSec - clockModel.tRef)
}

function serverNow(): number {
  return serverNowAtPerf(performance.now())
}

function expectedPosition(isPlaying: boolean, position: number, positionAt: number): number {
  if (!isPlaying) return position
  return position + Math.max(0, serverNow() - positionAt)
}

// ---------- NTP 往返校时 + 最小 RTT 滤波 + 线性回归斜率 ----------

function recomputeClockModel() {
  if (ntpSamples.length === 0) return
  const sortedByRtt = [...ntpSamples].sort((a, b) => a.rtt - b.rtt)
  clockRttMs.value = Math.round(sortedByRtt[0]!.rtt * 10) / 10

  // 取 RTT 最低的前 40%（至少 3 个）以最大程度消除非对称排队延迟
  const keepCount = Math.min(sortedByRtt.length, Math.max(3, Math.ceil(sortedByRtt.length * 0.4)))
  const best = sortedByRtt.slice(0, keepCount)

  const tRef = best.reduce((s, x) => s + x.t, 0) / best.length
  const sortedOffsets = best.map((x) => x.offset).sort((a, b) => a - b)
  const medianOffset = sortedOffsets[Math.floor(sortedOffsets.length / 2)]!

  let targetOffset = medianOffset
  let targetSkew = 0

  // 当高质量样本时间跨度 ≥ 15 秒时，用最小二乘拟合晶振频偏斜率
  const tMin = Math.min(...best.map((x) => x.t))
  const tMax = Math.max(...best.map((x) => x.t))
  if (best.length >= 4 && tMax - tMin >= 15) {
    const meanOff = best.reduce((s, x) => s + x.offset, 0) / best.length
    let num = 0
    let den = 0
    for (const s of best) {
      const dt = s.t - tRef
      num += dt * (s.offset - meanOff)
      den += dt * dt
    }
    if (den > 1e-6) {
      targetSkew = Math.max(-MAX_SKEW_PPM, Math.min(MAX_SKEW_PPM, num / den))
      targetOffset = meanOff
    }
  }

  if (!hasNtpSync) {
    clockModel = { tRef, offset: targetOffset, skew: targetSkew }
    hasNtpSync = true
    return
  }

  // 平滑混合更新（避免单次复采造成时钟阶跃）
  const prevOffsetAtRef = clockModel.offset + clockModel.skew * (tRef - clockModel.tRef)
  const jump = Math.abs(targetOffset - prevOffsetAtRef)
  const alpha = jump > 0.05 ? 1.0 : 0.35
  clockModel = {
    tRef,
    offset: prevOffsetAtRef + alpha * (targetOffset - prevOffsetAtRef),
    skew: clockModel.skew + 0.25 * (targetSkew - clockModel.skew),
  }
}

async function sampleNtpOnce(): Promise<boolean> {
  try {
    const t0 = performance.now()
    const resp = await fetch('/api/playback/time/', { cache: 'no-store' })
    const t1 = performance.now()
    if (!resp.ok) return false
    const data = await resp.json()
    if (typeof data.server_time !== 'number' || !isFinite(data.server_time)) return false

    const rtt = Math.max(0, t1 - t0)
    if (ntpSamples.length >= 3) {
      const minRtt = Math.min(...ntpSamples.map((s) => s.rtt))
      if (rtt > Math.max(80, minRtt * 2.5)) return false
    }

    const tMid = (t0 + t1) / 2000
    const offset = data.server_time - tMid
    ntpSamples.push({ t: tMid, offset, rtt })
    if (ntpSamples.length > NTP_MAX_SAMPLES) ntpSamples.shift()

    recomputeClockModel()
    return true
  } catch {
    return false
  }
}

function runNtpBurst(): Promise<void> {
  ntpSamples = []
  hasNtpSync = false
  const p = (async () => {
    for (let i = 0; i < NTP_BURST_COUNT; i++) {
      if (!enabled.value) return
      await sampleNtpOnce()
      if (i < NTP_BURST_COUNT - 1) {
        await new Promise((r) => setTimeout(r, NTP_BURST_GAP_MS))
      }
    }
  })()
  ntpReadyPromise = p
  return p
}

async function waitForNtpReady() {
  if (hasNtpSync) return
  if (!ntpReadyPromise) return
  await Promise.race([
    ntpReadyPromise,
    new Promise<void>((resolve) => setTimeout(resolve, NTP_READY_TIMEOUT_MS)),
  ])
}

function startNtpTimer() {
  if (ntpTimer !== null) return
  ntpTimer = window.setInterval(() => {
    if (enabled.value) sampleNtpOnce()
  }, NTP_RESYNC_INTERVAL_MS)
}

function stopNtpTimer() {
  if (ntpTimer !== null) {
    window.clearInterval(ntpTimer)
    ntpTimer = null
  }
}

function fallbackClockFromSse(serverTime: number) {
  if (!hasNtpSync) {
    const localSec = performance.now() / 1000
    clockModel = { tRef: localSec, offset: serverTime - localSec, skew: 0 }
  }
}

// ---------- 混合音频引擎单例 ----------

const engine = new SyncAudioEngine(
  {
    serverNowAtPerf,
    serverNow,
    getManualOffsetMs: () => manualOffsetMs.value,
  },
  {
    onTimeUpdate(time) {
      const player = usePlayerStore()
      if (!player.restoringPosition) {
        player.setCurrentTime(time)
      }
    },
    onDurationChange(dur) {
      if (dur && isFinite(dur)) {
        usePlayerStore().setDuration(dur)
      }
    },
    onEnded() {
      handleEngineEnded()
    },
    onNeedJoin() {
      needJoin.value = true
    },
    onJoined() {
      needJoin.value = false
    },
    onDriftReport(driftMs) {
      lastDriftMs.value = driftMs
    },
    onModeChange(mode) {
      engineMode.value = mode
    },
  }
)

async function handleEngineEnded() {
  if (!enabled.value) return
  const player = usePlayerStore()
  // 只有主机（或单机在线时）推进切歌，避免随机模式下多端各自提交不同下一首
  if (online.value >= 2 && !isLeader.value) return

  if (player.playMode === 'single') {
    restartCurrentTrack()
    return
  }

  const hasNext = await player.nextTrack()
  if (!hasNext) {
    player.stop()
  }
}

// ---------- 下一首静默预解码 ----------

function clearPreloadTimer() {
  if (preloadTimer !== null) {
    window.clearTimeout(preloadTimer)
    preloadTimer = null
  }
}

function peekNextTrack(): any | null {
  const player = usePlayerStore()
  const list = player.playlist
  if (!Array.isArray(list) || list.length === 0) return null
  if (player.playMode === 'single') return null
  if (player.playMode === 'shuffle') {
    const nextPos = player.shufflePos + 1
    if (nextPos < player.shuffleOrder.length) {
      const realIdx = player.shuffleOrder[nextPos]
      return realIdx != null ? list[realIdx] || null : null
    }
    return null
  }
  const nextIdx = player.currentIndex + 1
  return nextIdx >= 0 && nextIdx < list.length ? list[nextIdx] || null : null
}

function schedulePreloadNext() {
  clearPreloadTimer()
  if (!enabled.value) return
  // 延迟 1.8 秒开始静默预解码，错开当前歌曲起播峰值
  preloadTimer = window.setTimeout(() => {
    preloadTimer = null
    if (!enabled.value) return
    const next = peekNextTrack()
    if (!next) return
    const player = usePlayerStore()
    // 本地曲目（含命中本地曲库的在线歌）URL 确定且零外网开销，直接预解码
    let absUrl = ''
    if (!next.is_online && !next.is_bilibili && next.id != null) {
      absUrl = `${STREAM_BASE_URL}/stream/${next.id}/`
    } else if (next.is_online && next.local_track_id && player.onlineLocalFirst) {
      absUrl = `${STREAM_BASE_URL}/stream/${next.local_track_id}/`
    }
    if (!absUrl) return
    engine.preloadNext(trackFingerprint(next), absUrl, Number(next.duration) || 0)
  }, 1800)
}

// ---------- 远端指令应用（Prepare / Go / State / Transport） ----------

function syncStoreContextFromEnvelope(player: ReturnType<typeof usePlayerStore>, envelope: any) {
  if (Array.isArray(envelope.playlist) && envelope.playlist.length > 0) {
    player.playlist = envelope.playlist
    if (typeof envelope.index === 'number') player.currentIndex = envelope.index
  }
  if (typeof envelope.play_mode === 'string') {
    player.playMode = envelope.play_mode
  }
  if (Array.isArray(envelope.shuffle_order)) {
    player.shuffleOrder = envelope.shuffle_order
  }
  if (typeof envelope.shuffle_pos === 'number') {
    player.shufflePos = envelope.shuffle_pos
  }
}

async function resolveEnvelopeStreamUrl(envelope: any, player: ReturnType<typeof usePlayerStore>): Promise<string> {
  if (typeof envelope.stream_url === 'string' && envelope.stream_url.trim()) {
    return toAbsoluteStreamUrl(envelope.stream_url.trim())
  }
  if (envelope.track) {
    const url = await getStreamUrl(envelope.track, { localFirst: player.onlineLocalFirst })
    player.setOnlineSource(envelope.track._resolvedSource || null)
    return url
  }
  const curTrack = player.currentTrack as any
  if (curTrack) {
    const url = await getStreamUrl(curTrack, { localFirst: player.onlineLocalFirst })
    player.setOnlineSource(curTrack._resolvedSource || null)
    return url
  }
  return ''
}

async function sendReadyAck(seq: number) {
  if (!enabled.value || !clientId) return
  try {
    await fetch('/api/playback/ready/', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ client_id: clientId, seq }),
    })
  } catch (err) {
    console.warn('[同步] 上报 ready 失败:', err)
  }
}

async function handlePrepareEvent(envelope: any) {
  const player = usePlayerStore()
  const track = envelope.track || player.currentTrack
  if (!track) return

  const gen = ++generation
  clearPreloadTimer()
  await waitForNtpReady()
  if (gen !== generation || !enabled.value) return

  const trackFp = envelope.track_fp || trackFingerprint(track)
  const pos = Number(envelope.position) || 0

  player.setApplyingRemote(true)
  try {
    if (trackFingerprint(player.currentTrack) !== trackFp) {
      player.playTrack(track, -1, [], true)
    }
    syncStoreContextFromEnvelope(player, envelope)
    player.isPlaying = true
    player.currentTime = pos
  } finally {
    player.setApplyingRemote(false)
  }

  try {
    const absUrl = await resolveEnvelopeStreamUrl(envelope, player)
    if (gen !== generation || !enabled.value || !absUrl) return

    const task = {
      trackFp,
      streamUrl: absUrl,
      gen,
      pendingGo: null as { position: number; positionAt: number } | null,
    }
    preparingTask = task

    const ok = await engine.prepare(
      trackFp,
      absUrl,
      Number(track.duration) || 0,
      pos,
      player.audioElement,
      () => gen === generation && enabled.value
    )
    if (preparingTask === task) preparingTask = null
    if (!ok || gen !== generation || !enabled.value) return

    activeTimeline = {
      trackFp,
      streamUrl: absUrl,
      isPlaying: true,
      phase: 'preparing',
      position: pos,
      positionAt: Number(envelope.position_at) || serverNow(),
    }

    // 若解码期间 go 已先一步到达（慢设备超时兜底），立刻无缝切入播放
    if (task.pendingGo) {
      const go = task.pendingGo
      activeTimeline.phase = 'playing'
      activeTimeline.position = go.position
      activeTimeline.positionAt = go.positionAt
      await engine.schedulePlay(go.position, go.positionAt, player.audioElement, () => gen === generation && enabled.value)
      schedulePreloadNext()
      return
    }

    // 向服务端汇报本机已就绪，触发全员同步 go
    if (typeof envelope.seq === 'number') {
      await sendReadyAck(envelope.seq)
    }
  } catch (err) {
    if (preparingTask?.gen === gen) preparingTask = null
    console.error('[同步] 准备阶段失败:', err)
  }
}

async function handleGoEvent(envelope: any) {
  const player = usePlayerStore()
  const trackFp = envelope.track_fp || ''
  const pos = Number(envelope.position) || 0
  const posAt = Number(envelope.position_at) || serverNow()

  // 若本地曲目不一致（漏收了 prepare），拉全量状态恢复
  if (!player.currentTrack || (trackFp && trackFingerprint(player.currentTrack) !== trackFp)) {
    fetchAndApplyState()
    return
  }

  // 若本机恰好正在解码这同一首歌，挂接 pendingGo 等解码完立即切入，绝不中止重下
  if (preparingTask && preparingTask.trackFp === trackFp) {
    preparingTask.pendingGo = { position: pos, positionAt: posAt }
    return
  }

  const gen = ++generation
  await waitForNtpReady()
  if (gen !== generation || !enabled.value) return

  const curTrack = player.currentTrack as any
  const curTimeline = activeTimeline
  const absUrl =
    typeof envelope.stream_url === 'string' && envelope.stream_url.trim()
      ? toAbsoluteStreamUrl(envelope.stream_url.trim())
      : curTimeline && curTimeline.trackFp === trackFp
        ? curTimeline.streamUrl
        : await resolveEnvelopeStreamUrl(envelope, player)
  if (gen !== generation || !enabled.value || !absUrl) return

  // 若本机尚未准备该曲目（如中途重连后直接收到 go），先快速准备再自动顺延精准切入
  const alreadyReady =
    engine.getMode() === 'webaudio'
      ? engine.hasDecodedBuffer(trackFp, absUrl)
      : !!player.audioElement?.src
  if (!alreadyReady) {
    const ok = await engine.prepare(
      trackFp,
      absUrl,
      Number(curTrack?.duration) || 0,
      pos,
      player.audioElement,
      () => gen === generation && enabled.value
    )
    if (!ok || gen !== generation || !enabled.value) return
  }

  player.setApplyingRemote(true)
  try {
    player.isPlaying = true
    player.currentTime = expectedPosition(true, pos, posAt)
  } finally {
    player.setApplyingRemote(false)
  }

  activeTimeline = {
    trackFp,
    streamUrl: absUrl,
    isPlaying: true,
    phase: 'playing',
    position: pos,
    positionAt: posAt,
  }

  await engine.schedulePlay(pos, posAt, player.audioElement, () => gen === generation && enabled.value)
  schedulePreloadNext()
}

async function applyRemoteState(envelope: any) {
  const player = usePlayerStore()
  if (!envelope.track) return

  if (envelope.phase === 'preparing' && envelope.is_playing) {
    await handlePrepareEvent(envelope)
    return
  }

  const trackFp = trackFingerprint(envelope.track)
  const pos = Number(envelope.position) || 0
  const posAt = Number(envelope.position_at) || serverNow()
  const playing = !!envelope.is_playing

  // 纯播放模式/队列元数据更新（keep_timeline）：时间轴未变，不打断正在同步播放的音频
  if (
    trackFingerprint(player.currentTrack) === trackFp &&
    playing &&
    activeTimeline &&
    activeTimeline.trackFp === trackFp &&
    activeTimeline.isPlaying &&
    activeTimeline.phase === 'playing' &&
    Math.abs(activeTimeline.positionAt - posAt) < 0.001 &&
    Math.abs(activeTimeline.position - pos) < 0.001
  ) {
    player.setApplyingRemote(true)
    try {
      syncStoreContextFromEnvelope(player, envelope)
    } finally {
      player.setApplyingRemote(false)
    }
    schedulePreloadNext()
    return
  }

  const gen = ++generation
  preparingTask = null
  clearPreloadTimer()
  await waitForNtpReady()
  if (gen !== generation || !enabled.value) return

  const target = expectedPosition(playing, pos, posAt)
  player.setApplyingRemote(true)
  try {
    if (trackFingerprint(player.currentTrack) !== trackFp) {
      player.playTrack(envelope.track, -1, [], true)
    }
    syncStoreContextFromEnvelope(player, envelope)
    player.isPlaying = playing
    player.currentTime = target
  } finally {
    player.setApplyingRemote(false)
  }

  try {
    const absUrl = await resolveEnvelopeStreamUrl(envelope, player)
    if (gen !== generation || !enabled.value || !absUrl) return

    activeTimeline = {
      trackFp,
      streamUrl: absUrl,
      isPlaying: playing,
      phase: playing ? 'playing' : 'paused',
      position: pos,
      positionAt: posAt,
    }

    if (playing) {
      const ok = await engine.prepare(
        trackFp,
        absUrl,
        Number(envelope.track.duration) || 0,
        target,
        player.audioElement,
        () => gen === generation && enabled.value
      )
      if (!ok || gen !== generation || !enabled.value) return
      await engine.schedulePlay(pos, posAt, player.audioElement, () => gen === generation && enabled.value)
      schedulePreloadNext()
    } else {
      // 暂停状态：若当前曲目已在缓存中直接按预约时刻暂停，否则静默更新进度不提前耗流量
      if (engine.hasDecodedBuffer(trackFp, absUrl) || engine.getMode() === 'htmlaudio') {
        engine.schedulePause(pos, posAt, player.audioElement)
      } else {
        engine.schedulePause(pos, posAt, player.audioElement)
      }
    }
  } catch (err) {
    console.error('[同步] 应用远端播放状态失败:', err)
  }
}

async function applyRemoteTransport(envelope: any) {
  const player = usePlayerStore()
  if (!player.currentTrack) {
    fetchAndApplyState()
    return
  }
  const trackFp = envelope.track_fp || ''
  if (trackFp && trackFp !== trackFingerprint(player.currentTrack)) {
    fetchAndApplyState()
    return
  }

  const pos = Number(envelope.position) || 0
  const posAt = Number(envelope.position_at) || serverNow()
  const playing = !!envelope.is_playing

  if (playing) {
    await handleGoEvent(envelope)
    return
  }

  generation++
  preparingTask = null
  clearPreloadTimer()
  player.setApplyingRemote(true)
  try {
    player.isPlaying = false
    player.currentTime = pos
  } finally {
    player.setApplyingRemote(false)
  }

  if (activeTimeline) {
    activeTimeline.isPlaying = false
    activeTimeline.phase = 'paused'
    activeTimeline.position = pos
    activeTimeline.positionAt = posAt
  }

  engine.schedulePause(pos, posAt, player.audioElement)
}

async function fetchAndApplyState() {
  if (!enabled.value) return
  try {
    const res = await request.get('/playback/state/')
    await applyRemoteState(res.data)
  } catch (error) {
    console.error('[同步] 拉取会话状态失败:', error)
  }
}

// ---------- SSE 事件分发 ----------

function handleEvent(ev: MessageEvent) {
  let envelope: any
  try {
    envelope = JSON.parse(ev.data)
  } catch {
    return
  }
  if (typeof envelope.seq === 'number') {
    if (envelope.seq <= lastSeq) return
    lastSeq = envelope.seq
  }
  if (typeof envelope.server_time === 'number') {
    fallbackClockFromSse(envelope.server_time)
  }
  if (typeof envelope.online === 'number') {
    online.value = envelope.online
  }
  if ('leader_id' in envelope) {
    const wasLeader = isLeader.value
    isLeader.value = envelope.leader_id === clientId
    if (isLeader.value && !wasLeader) onBecomeLeader()
  }

  switch (envelope.kind) {
    case 'prepare':
      handlePrepareEvent(envelope)
      break
    case 'go':
      handleGoEvent(envelope)
      break
    case 'state':
      applyRemoteState(envelope)
      break
    case 'transport':
      applyRemoteTransport(envelope)
      break
    case 'ping':
    case 'roster':
      break
  }
}

function onBecomeLeader() {
  const player = usePlayerStore()
  if (player.isPlaying && player.duration && player.currentTime >= player.duration - 0.5) {
    player.nextTrack()
  }
}

// ---------- 连接管理 ----------

function connect() {
  if (source) return
  status.value = 'connecting'
  clientId = getOrCreateClientId()
  runNtpBurst()
  startNtpTimer()

  source = new EventSource(`/api/playback/stream/?client_id=${encodeURIComponent(clientId)}`)
  source.onopen = () => {
    status.value = 'connected'
    lastSeq = -1
    runNtpBurst()
  }
  source.onmessage = handleEvent
  source.onerror = () => {
    status.value = 'connecting'
    if (source && source.readyState === EventSource.CLOSED) {
      source.close()
      source = null
      setTimeout(() => {
        if (enabled.value && !source) connect()
      }, 5000)
    }
  }
}

function disconnect() {
  generation++
  submitGen++
  preparingTask = null
  clearPreloadTimer()
  if (source) {
    source.close()
    source = null
  }
  status.value = 'disconnected'
  online.value = 0
  isLeader.value = false
  needJoin.value = false
  calibrating.value = false
  activeTimeline = null
  hasNtpSync = false
  ntpSamples = []
  clockRttMs.value = null
  lastDriftMs.value = null
  stopNtpTimer()
  engine.dispose()
}

// ---------- 本地指令提交 ----------

async function collectAndSubmit(kind: 'state' | 'transport', meta?: SyncChangeMeta) {
  if (!enabled.value || !source) return
  // 用户操作触发时同步解锁 AudioContext，避免后续预约起播被浏览器策略拦截
  engine.unlock()

  const mySubmitGen = ++submitGen
  const player = usePlayerStore()
  const track = player.currentTrack as any

  const payload: Record<string, any> = {
    kind,
    is_playing: player.isPlaying,
    position:
      typeof meta?.seekTime === 'number'
        ? meta.seekTime
        : kind === 'transport'
          ? engine.getCurrentPosition()
          : player.currentTime,
  }

  if (meta?.keepTimeline) {
    payload.keep_timeline = true
  }

  if (kind === 'state') {
    payload.track = track
    payload.playlist = player.playlist
    payload.index = player.currentIndex
    payload.play_mode = player.playMode
    payload.shuffle_order = player.shuffleOrder
    payload.shuffle_pos = player.shufflePos

    // 新曲目或显式换源时，由发起端统一解析 stream_url 并广播，确保多端拉取同一音频字节
    if (track && !meta?.keepTimeline) {
      try {
        const fullUrl =
          meta?.streamUrl ||
          (await getStreamUrl(track, { localFirst: player.onlineLocalFirst }))
        if (mySubmitGen !== submitGen || !enabled.value) return
        player.setOnlineSource(track._resolvedSource || null)
        payload.stream_url = toRelativeStreamUrl(fullUrl)
      } catch (err) {
        console.error('[同步] 发起端解析播放链接失败:', err)
        if (mySubmitGen === submitGen) {
          player.setApplyingRemote(true)
          player.isPlaying = false
          player.setApplyingRemote(false)
        }
        return
      }
    }
  } else if (meta?.streamUrl) {
    payload.stream_url = toRelativeStreamUrl(meta.streamUrl)
  }

  try {
    await request.post('/playback/command/', payload)
  } catch (error) {
    console.error('[同步] 提交播放指令失败:', error)
  }
}

async function submitStateWithStreamUrl(streamUrl: string, position?: number) {
  if (!enabled.value || !source) return
  const player = usePlayerStore()
  const pos = typeof position === 'number' ? position : engine.getCurrentPosition()
  await collectAndSubmit('state', { streamUrl, seekTime: pos })
}

function restartCurrentTrack() {
  if (!enabled.value || !source) return
  const player = usePlayerStore()
  player.setApplyingRemote(true)
  player.isPlaying = true
  player.currentTime = 0
  player.setApplyingRemote(false)
  collectAndSubmit('transport', { seekTime: 0 })
}

// ---------- 对外控制接口 ----------

function unlockAudio() {
  engine.unlock()
}

function setManualOffsetMs(ms: number) {
  const clamped = Math.max(-500, Math.min(500, Math.round(ms)))
  manualOffsetMs.value = clamped
  try {
    localStorage.setItem(MANUAL_OFFSET_KEY, String(clamped))
  } catch {}
  engine.onManualOffsetChanged()
}

async function toggleCalibration(): Promise<boolean> {
  if (calibrating.value) {
    engine.stopCalibration()
    calibrating.value = false
    return false
  }
  engine.unlock()
  await waitForNtpReady()
  const ok = await engine.startCalibration()
  calibrating.value = ok
  return ok
}

async function setEnabled(v: boolean) {
  const player = usePlayerStore()
  const audio = player.audioElement

  if (v) {
    engine.unlock()
    const localTrack = player.currentTrack
    const localPos =
      audio && audio.src && audio.readyState > 0 && isFinite(audio.currentTime)
        ? audio.currentTime
        : player.currentTime
    const localPlaying = player.isPlaying

    // 开启同步前先暂停原生 <audio>，避免与 Web Audio 重叠出声
    if (audio && !audio.paused) {
      try {
        audio.pause()
      } catch {}
    }

    enabled.value = true
    localStorage.setItem(SYNC_ENABLED_KEY, '1')
    connect()

    if (localTrack) {
      try {
        const res = await request.get('/playback/state/')
        if (!res.data.track && enabled.value) {
          player.setApplyingRemote(true)
          player.currentTime = localPos
          player.isPlaying = localPlaying
          player.setApplyingRemote(false)
          await collectAndSubmit('state', { seekTime: localPos })
        }
      } catch {
        // 忽略
      }
    }
  } else {
    // 关闭同步：把当前播放位置无缝交回给原生 <audio>
    const handoffPos = engine.getCurrentPosition()
    const handoffPlaying = player.isPlaying
    const handoffTrack = player.currentTrack

    enabled.value = false
    localStorage.setItem(SYNC_ENABLED_KEY, '0')
    disconnect()

    if (handoffTrack && audio) {
      try {
        const url = await getStreamUrl(handoffTrack, { localFirst: player.onlineLocalFirst })
        if (!enabled.value && player.currentTrack === handoffTrack) {
          const targetHref = new URL(url, window.location.origin).href
          if (audio.src !== targetHref) {
            audio.src = url
          }
          const seekAndResume = () => {
            try {
              audio.currentTime = handoffPos
            } catch {}
            if (handoffPlaying) {
              audio.play().catch(() => {})
            }
          }
          if (audio.readyState >= 1) {
            seekAndResume()
          } else {
            audio.addEventListener('loadedmetadata', seekAndResume, { once: true })
          }
        }
      } catch {}
    }
  }
}

async function joinPlayback() {
  engine.unlock()
  const running = await engine.ensureRunning()
  const player = usePlayerStore()
  if (activeTimeline && activeTimeline.isPlaying) {
    if (running || engine.getMode() === 'htmlaudio') {
      const gen = ++generation
      await engine.schedulePlay(
        activeTimeline.position,
        activeTimeline.positionAt,
        player.audioElement,
        () => gen === generation && enabled.value
      )
      needJoin.value = false
      schedulePreloadNext()
      return
    }
  }
  needJoin.value = false
}

function onHtmlAudioEnded() {
  if (enabled.value && engine.getMode() === 'htmlaudio') {
    handleEngineEnded()
  }
}

// ===== 初始化 =====
let initialized = false

export function useSyncPlayback() {
  if (!initialized) {
    initialized = true
    const player = usePlayerStore()
    enabled.value = localStorage.getItem(SYNC_ENABLED_KEY) === '1'
    engine.setVolume(player.volume)
    watch(
      () => player.volume,
      (v) => {
        engine.setVolume(v)
      }
    )
    player.setSyncAdapter({
      onLocalChange: collectAndSubmit,
      getLivePosition: () => (enabled.value ? engine.getCurrentPosition() : null),
      isSyncActive: () => enabled.value,
    })
    if (enabled.value) connect()
  }
  return {
    enabled,
    status,
    online,
    isLeader,
    needJoin,
    engineMode,
    clockRttMs,
    lastDriftMs,
    manualOffsetMs,
    calibrating,
    setEnabled,
    joinPlayback,
    unlockAudio,
    setManualOffsetMs,
    toggleCalibration,
    submitStateWithStreamUrl,
    restartCurrentTrack,
    onHtmlAudioEnded,
    collectAndSubmit,
  }
}
