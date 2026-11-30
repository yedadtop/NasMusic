// src/composables/useSyncPlayback.ts
// 多设备同步播放核心（方案一：NTP 校时 + 预约时刻同时起播/暂停 + 每 2.5s 单次温和追平）：
// - 通过 /api/playback/time/ 做 NTP 往返采样（取最小 RTT 中位数），将各设备时钟对齐到 ±1~3ms
// - 多设备在线时，播放/暂停指令携带未来预约时刻（position_at > serverNow）：
//   所有设备（含发起端）提前 seek 到位，倒计时至同一服务器毫秒时刻齐刷刷出声或暂停
// - 播放过程中每 2.5 秒检查一次漂移：
//   * <35ms 不动，保持 1.0x（不反复改速、不触发浏览器重采样抖动）
//   * 35ms~350ms 单次温和变速（1.03x/0.97x）精准追平后自动归 1.0x
//   * >350ms 直接 seek 瞬拉（并补偿少量 seek 耗时）
import { ref } from 'vue'
import request from '../api'
import { usePlayerStore } from '../stores/player'
import { getStreamUrl, trackFingerprint } from '../utils/streamUrl'

const SYNC_ENABLED_KEY = 'nasmusic_sync_enabled'
const CLIENT_ID_KEY = 'nasmusic_sync_client_id'

// ---------- 同步参数 ----------
const DRIFT_CHECK_INTERVAL = 2500   // 播放中每 2.5 秒检查一次同步
const DEADZONE = 0.035              // 35ms 以内不纠偏，保持原速稳定播放
const SEEK_THRESHOLD = 0.35         // 超过 350ms 直接 seek 瞬拉
const SEEK_COMPENSATION = 0.04      // seek 预估耗时补偿（40ms）
const NUDGE_DELTA = 0.03            // 单次温和追平变速幅度 ±3%（人耳无感）
const MAX_NUDGE_MS = 2200           // 单次追平最长持续时间
const NTP_BURST_COUNT = 5           // 建连时连续 NTP 采样次数
const NTP_RESYNC_INTERVAL = 20000   // 每 20 秒静默复采 1 次抗晶振漂移

// ===== 模块级单例状态 =====
const enabled = ref(false)
const status = ref<'disconnected' | 'connecting' | 'connected'>('disconnected')
const online = ref(0)
const isLeader = ref(false)
const needJoin = ref(false)

let source: EventSource | null = null
let clientId = ''
let lastSeq = -1

// ---------- NTP 单调时钟模型 ----------
// serverTime ≈ performance.now() / 1000 + monoOffset
let monoOffset = Date.now() / 1000 - performance.now() / 1000
let hasNtpSync = false
let ntpSamples: Array<{ offset: number; rtt: number }> = []
let ntpTimer: number | null = null

let generation = 0
let driftTimer: number | null = null
let scheduledTimer: number | null = null
let nudgeResetTimer: number | null = null
let lastTransport: { isPlaying: boolean; position: number; positionAt: number; trackFp: string } | null = null

function serverNow(): number {
  return performance.now() / 1000 + monoOffset
}

/** 期望进度：若仍在预约倒计时内返回静态 position；已过预约时刻则按服务器时钟外推 */
function expectedPosition(isPlaying: boolean, position: number, positionAt: number): number {
  if (!isPlaying) return position
  return position + Math.max(0, serverNow() - positionAt)
}

function getOrCreateClientId(): string {
  let id = localStorage.getItem(CLIENT_ID_KEY)
  if (!id) {
    id = typeof crypto !== 'undefined' && 'randomUUID' in crypto
      ? crypto.randomUUID()
      : `c-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`
    localStorage.setItem(CLIENT_ID_KEY, id)
  }
  return id
}

/** NTP 往返校时：取最小 RTT 的前一半样本中位数 */
async function sampleNtpOnce(): Promise<boolean> {
  try {
    const t0 = performance.now()
    const resp = await fetch('/api/playback/time/', { cache: 'no-store' })
    const t1 = performance.now()
    if (!resp.ok) return false
    const data = await resp.json()
    if (typeof data.server_time !== 'number') return false

    const rtt = Math.max(0, t1 - t0)
    if (rtt > 300 && ntpSamples.length > 0) return false

    const offset = data.server_time - (t0 + t1) / 2000
    ntpSamples.push({ offset, rtt })
    if (ntpSamples.length > 9) ntpSamples.shift()

    const sorted = [...ntpSamples].sort((a, b) => a.rtt - b.rtt)
    const bestCount = Math.max(1, Math.ceil(sorted.length / 2))
    const bestOffsets = sorted.slice(0, bestCount).map(s => s.offset).sort((a, b) => a - b)
    monoOffset = bestOffsets[Math.floor(bestOffsets.length / 2)]!
    hasNtpSync = true
    return true
  } catch {
    return false
  }
}

async function runNtpBurst() {
  ntpSamples = []
  for (let i = 0; i < NTP_BURST_COUNT; i++) {
    if (!enabled.value) return
    await sampleNtpOnce()
    if (i < NTP_BURST_COUNT - 1) {
      await new Promise(r => setTimeout(r, 40))
    }
  }
}

function startNtpTimer() {
  if (ntpTimer !== null) return
  ntpTimer = window.setInterval(() => {
    if (enabled.value) sampleNtpOnce()
  }, NTP_RESYNC_INTERVAL)
}

function stopNtpTimer() {
  if (ntpTimer !== null) {
    window.clearInterval(ntpTimer)
    ntpTimer = null
  }
}

function fallbackClockFromSse(serverTime: number) {
  if (!hasNtpSync) {
    monoOffset = serverTime - performance.now() / 1000
  }
}

// ---------- 定时器与速率清理 ----------

function clearScheduledAction() {
  if (scheduledTimer !== null) {
    window.clearTimeout(scheduledTimer)
    scheduledTimer = null
  }
}

function cancelNudge(audio: any) {
  if (nudgeResetTimer !== null) {
    window.clearTimeout(nudgeResetTimer)
    nudgeResetTimer = null
  }
  if (audio && audio.playbackRate !== 1) {
    audio.playbackRate = 1
  }
}

/**
 * 执行播放或暂停（支持未来预约时刻：所有设备在同一毫秒时刻齐刷刷起播/暂停）
 */
function executePlayOrPauseAt(
  audio: HTMLAudioElement,
  isPlaying: boolean,
  position: number,
  positionAt: number,
  gen: number
) {
  clearScheduledAction()
  cancelNudge(audio)

  const delayMs = (positionAt - serverNow()) * 1000

  if (isPlaying) {
    if (delayMs > 15 && delayMs < 2000) {
      // 预约起播：先暂停并提前 seek 到精确起播点，倒计时到点全员同时 play()
      try { audio.pause() } catch {}
      if (Math.abs(audio.currentTime - position) > 0.02) {
        try { audio.currentTime = position } catch {}
      }
      scheduledTimer = window.setTimeout(() => {
        scheduledTimer = null
        if (gen !== generation || !enabled.value) return
        const late = serverNow() - positionAt
        if (late > 0.05) {
          try { audio.currentTime = position + late } catch {}
        }
        audio.play().then(() => { needJoin.value = false }).catch(() => { needJoin.value = true })
      }, Math.round(delayMs))
    } else {
      // 预约时刻已到或单设备即时起播
      const fresh = expectedPosition(true, position, positionAt)
      if (Math.abs(audio.currentTime - fresh) > 0.05) {
        try { audio.currentTime = fresh } catch {}
      }
      audio.play().then(() => { needJoin.value = false }).catch(() => { needJoin.value = true })
    }
  } else {
    if (delayMs > 15 && delayMs < 1000) {
      // 预约暂停：倒计时到点全员同时静音
      scheduledTimer = window.setTimeout(() => {
        scheduledTimer = null
        if (gen !== generation) return
        audio.pause()
        try { audio.currentTime = position } catch {}
      }, Math.round(delayMs))
    } else {
      audio.pause()
      if (Math.abs(audio.currentTime - position) > 0.05) {
        try { audio.currentTime = position } catch {}
      }
    }
  }
}

// ---------- 远端状态应用 ----------

async function applyRemoteState(envelope: any) {
  const player = usePlayerStore()
  if (!envelope.track) return
  const gen = ++generation
  const target = expectedPosition(envelope.is_playing, envelope.position, envelope.position_at)

  // 曲目一致：只对齐上下文并按预约时刻同步播放/暂停
  if (trackFingerprint(player.currentTrack) === trackFingerprint(envelope.track)) {
    player.setApplyingRemote(true)
    try {
      if (Array.isArray(envelope.playlist) && envelope.playlist.length > 0) {
        player.playlist = envelope.playlist
        player.currentIndex = envelope.index
      }
      player.playMode = envelope.play_mode
      player.shuffleOrder = Array.isArray(envelope.shuffle_order) ? envelope.shuffle_order : []
      player.shufflePos = Number(envelope.shuffle_pos) || 0
      player.isPlaying = envelope.is_playing
      player.currentTime = target
      const audio = player.audioElement
      if (audio) {
        executePlayOrPauseAt(audio, !!envelope.is_playing, envelope.position || 0, envelope.position_at, gen)
      }
    } finally {
      player.setApplyingRemote(false)
    }
    return
  }

  // 曲目不同：加载新曲目并按预约时刻起播
  player.setApplyingRemote(true)
  try {
    player.playTrack(envelope.track, -1, [], true)
    if (Array.isArray(envelope.playlist) && envelope.playlist.length > 0) {
      player.playlist = envelope.playlist
      player.currentIndex = envelope.index
    }
    player.playMode = envelope.play_mode
    player.shuffleOrder = Array.isArray(envelope.shuffle_order) ? envelope.shuffle_order : []
    player.shufflePos = Number(envelope.shuffle_pos) || 0
    player.isPlaying = envelope.is_playing
    player.currentTime = target

    const audio = player.audioElement
    if (audio) {
      clearScheduledAction()
      cancelNudge(audio)
      const url = await getStreamUrl(envelope.track)
      if (gen !== generation) return
      audio.src = url
      const pos = envelope.position || 0
      const fresh = expectedPosition(envelope.is_playing, pos, envelope.position_at)
      if (fresh > 0.05) {
        try { audio.currentTime = fresh } catch {}
      }
      executePlayOrPauseAt(audio, !!envelope.is_playing, pos, envelope.position_at, gen)
    }
  } catch (error) {
    console.error('[同步] 应用远端播放状态失败:', error)
  } finally {
    if (gen === generation) player.setApplyingRemote(false)
  }
}

function applyRemoteTransport(envelope: any) {
  const player = usePlayerStore()
  if (!player.currentTrack) return
  if (envelope.track_fp && envelope.track_fp !== trackFingerprint(player.currentTrack)) {
    fetchAndApplyState()
    return
  }
  const gen = ++generation
  player.setApplyingRemote(true)
  try {
    const pos = envelope.position || 0
    const target = expectedPosition(envelope.is_playing, pos, envelope.position_at)
    player.isPlaying = envelope.is_playing
    player.currentTime = target
    const audio = player.audioElement
    if (audio) {
      executePlayOrPauseAt(audio, !!envelope.is_playing, pos, envelope.position_at, gen)
    }
  } finally {
    player.setApplyingRemote(false)
  }
}

async function fetchAndApplyState() {
  try {
    const res = await request.get('/playback/state/')
    applyRemoteState(res.data)
  } catch (error) {
    console.error('[同步] 拉取会话状态失败:', error)
  }
}

// ---------- 事件分发 ----------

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
  if (typeof envelope.server_time === 'number') fallbackClockFromSse(envelope.server_time)
  if (typeof envelope.online === 'number') online.value = envelope.online
  if ('leader_id' in envelope) {
    const wasLeader = isLeader.value
    isLeader.value = envelope.leader_id === clientId
    if (isLeader.value && !wasLeader) onBecomeLeader()
  }
  if (typeof envelope.position_at === 'number' && envelope.kind !== 'roster') {
    lastTransport = {
      isPlaying: !!envelope.is_playing,
      position: envelope.position || 0,
      positionAt: envelope.position_at,
      trackFp: envelope.kind === 'transport'
        ? envelope.track_fp || ''
        : trackFingerprint(envelope.track),
    }
  }
  switch (envelope.kind) {
    case 'state':
      applyRemoteState(envelope)
      break
    case 'transport':
      applyRemoteTransport(envelope)
      break
    case 'ping':
      break
  }
}

function onBecomeLeader() {
  const player = usePlayerStore()
  if (player.isPlaying && player.duration && player.currentTime >= player.duration - 0.5) {
    player.nextTrack()
  }
}

// ---------- 播放中低频同步（每 2.5 秒检查一次，单次温和追平） ----------

function checkAndCorrectDrift() {
  // 正在等待预约起播/暂停，或正在执行单次温和追平时不重复介入
  if (scheduledTimer !== null || nudgeResetTimer !== null) return

  const player = usePlayerStore()
  const audio = player.audioElement
  const lt = lastTransport
  const active = player.isPlaying && !needJoin.value
    && lt !== null && lt.isPlaying
    && lt.trackFp === trackFingerprint(player.currentTrack)
  if (!active || !lt || !audio || audio.readyState < 2 || audio.paused) {
    cancelNudge(audio)
    return
  }

  // 还在预约起播时刻之前不检查
  if (serverNow() < lt.positionAt) return

  const target = expectedPosition(true, lt.position, lt.positionAt)
  const now = audio.currentTime
  if (typeof now !== 'number' || !isFinite(now)) return

  const drift = target - now // 正 = 本地落后需加速，负 = 本地超前需减速
  const absDrift = Math.abs(drift)

  if (absDrift <= DEADZONE) {
    return
  }

  if (absDrift > SEEK_THRESHOLD) {
    // 大偏差直接瞬拉（+40ms 补偿 seek 耗时）
    cancelNudge(audio)
    try { audio.currentTime = target + SEEK_COMPENSATION } catch {}
    return
  }

  // 35ms ~ 350ms：单次温和追平（只改一次 playbackRate，算好时间自动归 1.0x，绝不反复抖动）
  const rate = drift > 0 ? 1 + NUDGE_DELTA : 1 - NUDGE_DELTA
  const durationMs = Math.min(MAX_NUDGE_MS, Math.max(200, Math.round((absDrift / NUDGE_DELTA) * 1000)))
  audio.playbackRate = rate
  nudgeResetTimer = window.setTimeout(() => {
    nudgeResetTimer = null
    if (audio && audio.playbackRate !== 1) {
      audio.playbackRate = 1
    }
  }, durationMs)
}

function startDriftTimer() {
  if (driftTimer !== null) return
  driftTimer = window.setInterval(checkAndCorrectDrift, DRIFT_CHECK_INTERVAL)
}

function stopDriftTimer() {
  if (driftTimer !== null) {
    window.clearInterval(driftTimer)
    driftTimer = null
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
      setTimeout(() => { if (enabled.value && !source) connect() }, 5000)
    }
  }
  startDriftTimer()
}

function disconnect() {
  clearScheduledAction()
  if (source) {
    source.close()
    source = null
  }
  status.value = 'disconnected'
  online.value = 0
  isLeader.value = false
  needJoin.value = false
  lastTransport = null
  hasNtpSync = false
  ntpSamples = []
  stopNtpTimer()
  cancelNudge(usePlayerStore().audioElement)
  stopDriftTimer()
}

// ---------- 本地指令提交 ----------

function collectAndSubmit(kind: 'state' | 'transport') {
  if (!enabled.value || !source) return
  const player = usePlayerStore()
  const audio = player.audioElement
  const payload: any = {
    kind,
    is_playing: player.isPlaying,
    position: kind === 'transport' && audio ? audio.currentTime : player.currentTime,
  }
  if (kind === 'state') {
    payload.track = player.currentTrack
    payload.playlist = player.playlist
    payload.index = player.currentIndex
    payload.play_mode = player.playMode
    payload.shuffle_order = player.shuffleOrder
    payload.shuffle_pos = player.shufflePos
  }
  request.post('/playback/command/', payload).catch(error => {
    console.error('[同步] 提交播放指令失败:', error)
  })
}

// ---------- 对外接口 ----------

async function setEnabled(v: boolean) {
  enabled.value = v
  localStorage.setItem(SYNC_ENABLED_KEY, v ? '1' : '0')
  if (v) {
    connect()
    const player = usePlayerStore()
    if (player.currentTrack) {
      try {
        const res = await request.get('/playback/state/')
        if (!res.data.track) collectAndSubmit('state')
      } catch {
        // 忽略
      }
    }
  } else {
    disconnect()
  }
}

function joinPlayback() {
  const player = usePlayerStore()
  const audio = player.audioElement
  if (!audio) return
  if (lastTransport && lastTransport.isPlaying) {
    const fresh = expectedPosition(true, lastTransport.position, lastTransport.positionAt)
    try { audio.currentTime = fresh + SEEK_COMPENSATION } catch {}
  }
  audio.play().then(() => {
    needJoin.value = false
  }).catch(() => {})
}

// ===== 初始化 =====
let initialized = false

export function useSyncPlayback() {
  if (!initialized) {
    initialized = true
    enabled.value = localStorage.getItem(SYNC_ENABLED_KEY) === '1'
    usePlayerStore().setSyncAdapter({ onLocalChange: collectAndSubmit })
    if (enabled.value) connect()
  }
  return { enabled, status, online, isLeader, needJoin, setEnabled, joinPlayback, collectAndSubmit }
}
