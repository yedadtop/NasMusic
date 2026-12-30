// src/utils/syncAudioEngine.ts
// 多设备高精度混合同步音频引擎：
// - 主引擎（Web Audio API）：AudioContext + AudioBufferSourceNode + getOutputTimestamp()
//   * 硬件音频线程单采样点预约起播（0.02ms 精度），彻底绕过 setTimeout 抖动与 <audio>.play() 冷启动延迟
//   * 自动利用 getOutputTimestamp() 扣除操作系统音频混音延迟，并叠加单设备物理延迟微调（ms）
//   * 播放中每 500ms 做 ±0.8% 纯重采样微变速锁相（无 WSOLA 相位跳变），晶振漂移锁定在 ±1~2ms
//   * 支持 1 槽位静默预解码下一首，自然切歌近乎 0ms 无缝瞬切
//   * 内置 1Hz 整秒节拍校准音，用于多设备扬声器/蓝牙物理延迟一键对齐
// - 自动降级引擎（HTMLAudioElement）：超长音频（>15分钟 / >80MB）或解码失败时自动回退
//   * rAF 精准触发 + 8ms 死区闭环比例 PLL（微调时关闭 preservesPitch 避免 WSOLA 缓冲跳变）

export type SyncEngineMode = 'webaudio' | 'htmlaudio'

export interface ClockProvider {
  serverNowAtPerf(perfMs: number): number
  serverNow(): number
  getManualOffsetMs(): number
}

export interface EngineCallbacks {
  onTimeUpdate(time: number): void
  onDurationChange(duration: number): void
  onEnded(): void
  onNeedJoin(): void
  onJoined(): void
  onDriftReport?(driftMs: number | null): void
  onModeChange?(mode: SyncEngineMode): void
}

interface DecodedEntry {
  trackFp: string
  streamUrl: string
  buffer: AudioBuffer
}

interface PlayAnchor {
  ctxTime: number
  trackPos: number
  rate: number
}

const MAX_WEBAUDIO_DURATION = 900 // 15 分钟以上自动降级 <audio> 避免移动端内存过高
const MAX_WEBAUDIO_BYTES = 80 * 1024 * 1024 // 80 MB 上限

// Web Audio 锁相参数
const WA_DRIFT_INTERVAL_MS = 500
const WA_DEADZONE_SEC = 0.002 // 2ms 死区
const WA_RESYNC_THRESHOLD_SEC = 0.045 // 超过 45ms 原子重建对齐
const WA_MAX_RATE_DELTA = 0.008 // ±0.8% 纯重采样，人耳无感

// HTMLAudio 降级引擎闭环 PLL 参数
const HTML_FAST_INTERVAL_MS = 200
const HTML_STEADY_INTERVAL_MS = 500
const HTML_DEADZONE_SEC = 0.008 // 8ms 死区
const HTML_SEEK_THRESHOLD_SEC = 0.25
const HTML_MAX_RATE_DELTA = 0.04

// 极短静音 WAV（44 字节）：移动端 Web Audio 播放期间保活系统音频会话（防 iOS 静音键/锁屏挂起）
const SILENT_WAV_DATA_URI =
  'data:audio/wav;base64,UklGRigAAABXQVZFZm10IBIAAAABAAEARKwAAIhYAQACABAAAABkYXRhAgAAAAEA'

export class SyncAudioEngine {
  private clock: ClockProvider
  private callbacks: EngineCallbacks

  private ctx: AudioContext | null = null
  private gainNode: GainNode | null = null
  private keepaliveAudio: HTMLAudioElement | null = null
  private volume = 1

  private mode: SyncEngineMode = 'webaudio'
  private currentBuffer: DecodedEntry | null = null
  private preloadBuffer: DecodedEntry | null = null
  private preloadInFlight: {
    trackFp: string
    streamUrl: string
    abort: AbortController
    promise: Promise<void>
  } | null = null
  private loadAbort: AbortController | null = null

  private activeSource: AudioBufferSourceNode | null = null
  private playAnchor: PlayAnchor | null = null
  private timeline: { position: number; positionAt: number } | null = null
  private isPlaying = false
  private pausedPos = 0

  private uiRafId: number | null = null
  private waDriftTimer: number | null = null
  private lastUiEmitAt = 0

  // HTMLAudio 降级状态
  private htmlAudio: HTMLAudioElement | null = null
  private htmlStartTimeout: number | null = null
  private htmlStartRaf: number | null = null
  private htmlPauseTimeout: number | null = null
  private htmlPauseRaf: number | null = null
  private htmlPllTimer: number | null = null
  private htmlStartedAtPerf = 0

  // 1Hz 校准节拍器状态
  private calibrating = false
  private calTimer: number | null = null
  private calLastScheduledSec = -1
  private calNodes: Set<OscillatorNode> = new Set()

  constructor(clock: ClockProvider, callbacks: EngineCallbacks) {
    this.clock = clock
    this.callbacks = callbacks
  }

  private hasWebAudioSupport(): boolean {
    return typeof window !== 'undefined' &&
      (typeof window.AudioContext !== 'undefined' || typeof (window as any).webkitAudioContext !== 'undefined')
  }

  private ensureContext(): AudioContext | null {
    if (!this.hasWebAudioSupport()) return null
    if (!this.ctx) {
      const Ctor = window.AudioContext || (window as any).webkitAudioContext
      try {
        this.ctx = new Ctor({ latencyHint: 'interactive' })
      } catch {
        this.ctx = new Ctor()
      }
      this.gainNode = this.ctx.createGain()
      this.gainNode.gain.value = this.calibrating ? 0 : this.volume
      this.gainNode.connect(this.ctx.destination)
    }
    return this.ctx
  }

  /** 在用户手势回调中同步调用，尽早解锁浏览器 AudioContext 与移动端静音保活 */
  unlock(): boolean {
    const ctx = this.ensureContext()
    if (!ctx) return false
    if (ctx.state === 'suspended') {
      ctx.resume().catch(() => {})
    }
    this.ensureKeepaliveElement()
    return (ctx.state as AudioContextState) === 'running'
  }

  async ensureRunning(): Promise<boolean> {
    const ctx = this.ensureContext()
    if (!ctx) return false
    if (ctx.state === 'running') return true
    try {
      await Promise.race([
        ctx.resume(),
        new Promise<void>((resolve) => setTimeout(resolve, 60)),
      ])
    } catch {
      // 自动播放策略拦截
    }
    return (ctx.state as AudioContextState) === 'running'
  }

  setVolume(vol: number) {
    this.volume = Math.max(0, Math.min(1, Number(vol) || 0))
    if (this.gainNode && this.ctx && !this.calibrating) {
      this.gainNode.gain.setTargetAtTime(this.volume, this.ctx.currentTime, 0.01)
    }
    if (this.htmlAudio) {
      this.htmlAudio.volume = this.volume
    }
  }

  getMode(): SyncEngineMode {
    return this.mode
  }

  getCurrentTrackFp(): string {
    return this.currentBuffer?.trackFp || ''
  }

  hasDecodedBuffer(trackFp: string, streamUrl: string): boolean {
    return this.currentBuffer !== null &&
      this.currentBuffer.trackFp === trackFp &&
      this.currentBuffer.streamUrl === streamUrl
  }

  /** 获取当前硬件音频时钟映射（contextTime 对应声卡实际出声点） */
  private getHardwareClock(): { contextTime: number; perfTimeMs: number } | null {
    const ctx = this.ctx
    if (!ctx) return null
    if (typeof ctx.getOutputTimestamp === 'function') {
      try {
        const ts = ctx.getOutputTimestamp()
        if (
          ts &&
          typeof ts.contextTime === 'number' &&
          typeof ts.performanceTime === 'number' &&
          isFinite(ts.contextTime) &&
          isFinite(ts.performanceTime) &&
          ts.performanceTime > 0 &&
          ts.contextTime > 0
        ) {
          return { contextTime: ts.contextTime, perfTimeMs: ts.performanceTime }
        }
      } catch {
        // 某些旧内核不支持时回退
      }
    }
    const baseLatency = typeof ctx.baseLatency === 'number' && isFinite(ctx.baseLatency) ? ctx.baseLatency : 0
    const outputLatency =
      typeof (ctx as any).outputLatency === 'number' && isFinite((ctx as any).outputLatency)
        ? (ctx as any).outputLatency
        : 0
    return {
      contextTime: Math.max(0, ctx.currentTime - baseLatency - outputLatency),
      perfTimeMs: performance.now(),
    }
  }

  /** 把服务端单调时刻换算为本机 AudioContext 硬件时刻（已扣除系统缓冲 + 本机延迟微调） */
  private serverTimeToCtxTime(targetServerTime: number): number | null {
    const hw = this.getHardwareClock()
    if (!hw) return null
    const serverAtHw = this.clock.serverNowAtPerf(hw.perfTimeMs)
    const manualSec = this.clock.getManualOffsetMs() / 1000
    return hw.contextTime + (targetServerTime - serverAtHw) - manualSec
  }

  getCurrentPosition(): number {
    if (this.mode === 'webaudio') {
      if (!this.isPlaying || !this.playAnchor || !this.ctx) {
        return this.pausedPos
      }
      const hw = this.getHardwareClock()
      const refCtxTime = hw ? hw.contextTime : this.ctx.currentTime
      if (refCtxTime < this.playAnchor.ctxTime) {
        return this.playAnchor.trackPos
      }
      const pos = this.playAnchor.trackPos + (refCtxTime - this.playAnchor.ctxTime) * this.playAnchor.rate
      const dur = this.currentBuffer?.buffer.duration
      return dur ? Math.min(dur, Math.max(0, pos)) : Math.max(0, pos)
    }
    if (this.htmlAudio && isFinite(this.htmlAudio.currentTime)) {
      return this.htmlAudio.currentTime
    }
    return this.pausedPos
  }

  private setMode(next: SyncEngineMode) {
    if (this.mode !== next) {
      this.mode = next
      this.callbacks.onModeChange?.(next)
    } else {
      this.callbacks.onModeChange?.(next)
    }
  }

  // ---------- 移动端保活静音元素 ----------

  private ensureKeepaliveElement() {
    if (typeof document === 'undefined' || this.keepaliveAudio) return
    const el = document.createElement('audio')
    el.src = SILENT_WAV_DATA_URI
    el.loop = true
    el.setAttribute('playsinline', '')
    el.setAttribute('webkit-playsinline', '')
    el.volume = 0.01
    this.keepaliveAudio = el
  }

  private startKeepalive() {
    this.ensureKeepaliveElement()
    if (this.keepaliveAudio && this.keepaliveAudio.paused) {
      this.keepaliveAudio.play().catch(() => {})
    }
  }

  private stopKeepalive() {
    if (this.keepaliveAudio && !this.keepaliveAudio.paused) {
      try {
        this.keepaliveAudio.pause()
      } catch {}
    }
  }

  // ---------- 阶段 1：加载与解码（Prepare） ----------

  /**
   * 准备一首曲目：优先加载并解码为 AudioBuffer；超长或失败时自动降级 <audio> 缓冲就绪
   * 返回 true 表示就绪；若被更新的代次中止则返回 false
   */
  async prepare(
    trackFp: string,
    streamUrl: string,
    durationHint: number,
    position: number,
    htmlAudio: HTMLAudioElement | null,
    isCurrentGen: () => boolean
  ): Promise<boolean> {
    this.htmlAudio = htmlAudio
    this.stopPlaybackOnly()

    if (this.loadAbort) {
      this.loadAbort.abort()
      this.loadAbort = null
    }

    // 1. 已在当前内存缓存中（同曲 Seek / 暂停恢复）
    if (this.currentBuffer && this.currentBuffer.trackFp === trackFp && this.currentBuffer.streamUrl === streamUrl) {
      this.setMode('webaudio')
      this.pausedPos = position
      this.callbacks.onDurationChange(this.currentBuffer.buffer.duration)
      this.callbacks.onTimeUpdate(position)
      return true
    }

    // 2. 命中下一首预解码缓存（自然切歌 0ms 瞬切）
    if (this.preloadBuffer && this.preloadBuffer.trackFp === trackFp && this.preloadBuffer.streamUrl === streamUrl) {
      this.currentBuffer = this.preloadBuffer
      this.preloadBuffer = null
      this.setMode('webaudio')
      this.pausedPos = position
      this.callbacks.onDurationChange(this.currentBuffer.buffer.duration)
      this.callbacks.onTimeUpdate(position)
      return true
    }

    // 3. 恰好正在后台预解码这首歌，直接等待完成避免重复下载
    if (
      this.preloadInFlight &&
      this.preloadInFlight.trackFp === trackFp &&
      this.preloadInFlight.streamUrl === streamUrl
    ) {
      try {
        await this.preloadInFlight.promise
      } catch {
        // 预解码失败时下面会重新走常规加载/降级
      }
      if (!isCurrentGen()) return false
      if (this.preloadBuffer && this.preloadBuffer.trackFp === trackFp && this.preloadBuffer.streamUrl === streamUrl) {
        this.currentBuffer = this.preloadBuffer
        this.preloadBuffer = null
        this.setMode('webaudio')
        this.pausedPos = position
        this.callbacks.onDurationChange(this.currentBuffer.buffer.duration)
        this.callbacks.onTimeUpdate(position)
        return true
      }
    }

    // 4. 尝试 Web Audio fetch + decodeAudioData
    const canTryWebAudio =
      this.hasWebAudioSupport() &&
      (!durationHint || durationHint <= MAX_WEBAUDIO_DURATION)

    if (canTryWebAudio) {
      const abort = new AbortController()
      this.loadAbort = abort
      try {
        const resp = await fetch(streamUrl, { signal: abort.signal, credentials: 'same-origin' })
        if (!isCurrentGen()) return false
        if (!resp.ok) throw new Error(`HTTP ${resp.status}`)

        const lenHeader = Number(resp.headers.get('content-length') || 0)
        if (lenHeader > MAX_WEBAUDIO_BYTES) {
          abort.abort()
          throw new Error('FILE_TOO_LARGE')
        }

        const arrayBuf = await resp.arrayBuffer()
        if (!isCurrentGen()) return false
        if (arrayBuf.byteLength > MAX_WEBAUDIO_BYTES) {
          throw new Error('FILE_TOO_LARGE')
        }

        const ctx = this.ensureContext()
        if (!ctx) throw new Error('NO_AUDIO_CONTEXT')

        const decoded = await ctx.decodeAudioData(arrayBuf)
        if (!isCurrentGen()) return false

        this.currentBuffer = { trackFp, streamUrl, buffer: decoded }
        this.setMode('webaudio')
        this.pausedPos = position
        this.callbacks.onDurationChange(decoded.duration)
        this.callbacks.onTimeUpdate(position)
        return true
      } catch (err: any) {
        if (abort.signal.aborted && !isCurrentGen()) return false
        if (err?.name === 'AbortError' && !isCurrentGen()) return false
        console.warn('[同步引擎] Web Audio 解码降级到 <audio>:', err?.message || err)
      } finally {
        if (this.loadAbort === abort) this.loadAbort = null
      }
    }

    if (!isCurrentGen()) return false

    // 5. 自动降级到 <audio> 并等待缓冲就绪
    this.currentBuffer = null
    this.setMode('htmlaudio')
    if (!htmlAudio) return false

    await this.prepareHtmlAudio(htmlAudio, streamUrl, position, isCurrentGen)
    return isCurrentGen()
  }

  private async prepareHtmlAudio(
    audio: HTMLAudioElement,
    streamUrl: string,
    position: number,
    isCurrentGen: () => boolean
  ): Promise<void> {
    try {
      audio.pause()
    } catch {}
    audio.volume = this.volume

    const targetHref = new URL(streamUrl, window.location.origin).href
    if (audio.src !== targetHref) {
      audio.src = streamUrl
      audio.load()
    }

    // 等待元数据就绪以便精准定位
    if (audio.readyState < 1) {
      await new Promise<void>((resolve) => {
        const done = () => {
          clearTimeout(timer)
          audio.removeEventListener('loadedmetadata', done)
          audio.removeEventListener('error', done)
          resolve()
        }
        const timer = window.setTimeout(done, 2500)
        audio.addEventListener('loadedmetadata', done, { once: true })
        audio.addEventListener('error', done, { once: true })
      })
    }
    if (!isCurrentGen()) return

    if (isFinite(audio.duration) && audio.duration > 0) {
      this.callbacks.onDurationChange(audio.duration)
    }
    if (Math.abs(audio.currentTime - position) > 0.02) {
      try {
        audio.currentTime = position
      } catch {}
    }

    // 等待可流畅播放（readyState >= 3），最多 2.5s 兜底
    if (audio.readyState < 3) {
      await new Promise<void>((resolve) => {
        const done = () => {
          clearTimeout(timer)
          audio.removeEventListener('canplay', done)
          audio.removeEventListener('canplaythrough', done)
          audio.removeEventListener('error', done)
          resolve()
        }
        const timer = window.setTimeout(done, 2500)
        audio.addEventListener('canplay', done, { once: true })
        audio.addEventListener('canplaythrough', done, { once: true })
        audio.addEventListener('error', done, { once: true })
      })
    }
    if (!isCurrentGen()) return
    this.pausedPos = position
    this.callbacks.onTimeUpdate(position)
  }

  /** 静默预解码下一首（仅缓存 1 槽位，避免内存膨胀） */
  preloadNext(trackFp: string, streamUrl: string, durationHint: number) {
    if (!trackFp || !streamUrl || !this.hasWebAudioSupport()) return
    if (durationHint && durationHint > MAX_WEBAUDIO_DURATION) return
    if (this.currentBuffer?.trackFp === trackFp && this.currentBuffer?.streamUrl === streamUrl) return
    if (this.preloadBuffer?.trackFp === trackFp && this.preloadBuffer?.streamUrl === streamUrl) return
    if (this.preloadInFlight?.trackFp === trackFp && this.preloadInFlight?.streamUrl === streamUrl) return

    if (this.preloadInFlight) {
      this.preloadInFlight.abort.abort()
      this.preloadInFlight = null
    }
    this.preloadBuffer = null

    const abort = new AbortController()
    const promise = (async () => {
      try {
        const resp = await fetch(streamUrl, { signal: abort.signal, credentials: 'same-origin' })
        if (!resp.ok) return
        const lenHeader = Number(resp.headers.get('content-length') || 0)
        if (lenHeader > MAX_WEBAUDIO_BYTES) return
        const arrayBuf = await resp.arrayBuffer()
        if (abort.signal.aborted || arrayBuf.byteLength > MAX_WEBAUDIO_BYTES) return
        const ctx = this.ensureContext()
        if (!ctx) return
        const decoded = await ctx.decodeAudioData(arrayBuf)
        if (abort.signal.aborted) return
        this.preloadBuffer = { trackFp, streamUrl, buffer: decoded }
      } catch {
        // 预解码失败静默忽略，切歌时走正常加载
      } finally {
        if (this.preloadInFlight?.abort === abort) {
          this.preloadInFlight = null
        }
      }
    })()

    this.preloadInFlight = { trackFp, streamUrl, abort, promise }
  }

  // ---------- 阶段 2：硬件精准预约起播 / 暂停 ----------

  async schedulePlay(
    position: number,
    positionAt: number,
    htmlAudio: HTMLAudioElement | null,
    isCurrentGen: () => boolean
  ): Promise<void> {
    this.htmlAudio = htmlAudio
    this.timeline = { position, positionAt }

    if (this.mode === 'webaudio' && this.currentBuffer) {
      this.stopPlaybackOnly()
      const running = await this.ensureRunning()
      if (!isCurrentGen()) return
      if (!running || !this.ctx || !this.gainNode) {
        this.pausedPos = Math.max(0, position + Math.max(0, this.clock.serverNow() - positionAt))
        this.callbacks.onNeedJoin()
        return
      }
      this.callbacks.onJoined()
      this.startWebAudioAt(position, positionAt)
      return
    }

    // 降级 HTMLAudio 精准起播
    if (htmlAudio) {
      this.scheduleHtmlPlay(htmlAudio, position, positionAt, isCurrentGen)
    }
  }

  private startWebAudioAt(position: number, positionAt: number) {
    const ctx = this.ctx
    const gain = this.gainNode
    const entry = this.currentBuffer
    if (!ctx || !gain || !entry) return

    const targetCtxTime = this.serverTimeToCtxTime(positionAt)
    if (targetCtxTime === null) return

    const nowCtx = ctx.currentTime
    let startCtxTime: number
    let startOffset: number

    if (targetCtxTime >= nowCtx + 0.015) {
      // 正常未来预约起播：严格对齐硬件时钟 targetCtxTime
      startCtxTime = targetCtxTime
      startOffset = position
    } else {
      // 已过预约时刻（新设备中途加入或超时）：顺延 80ms 硬件精准切入
      startCtxTime = nowCtx + 0.08
      startOffset = position + (startCtxTime - targetCtxTime)
    }

    const dur = entry.buffer.duration
    if (startOffset >= dur - 0.04) {
      this.pausedPos = dur
      this.callbacks.onTimeUpdate(dur)
      this.callbacks.onEnded()
      return
    }
    if (startOffset < 0) {
      startCtxTime += -startOffset
      startOffset = 0
    }

    const src = ctx.createBufferSource()
    src.buffer = entry.buffer
    src.playbackRate.value = 1.0
    src.connect(gain)

    this.activeSource = src
    this.playAnchor = {
      ctxTime: startCtxTime,
      trackPos: startOffset,
      rate: 1.0,
    }
    this.isPlaying = true
    this.pausedPos = startOffset

    src.onended = () => {
      if (this.activeSource === src && this.isPlaying) {
        this.activeSource = null
        this.isPlaying = false
        this.playAnchor = null
        this.stopUiTicker()
        this.stopWaDriftTimer()
        this.stopKeepalive()
        this.pausedPos = dur
        this.callbacks.onTimeUpdate(dur)
        this.callbacks.onEnded()
      }
    }

    src.start(startCtxTime, startOffset)
    this.startKeepalive()
    this.startUiTicker()
    this.startWaDriftTimer()
  }

  schedulePause(position: number, positionAt: number, htmlAudio: HTMLAudioElement | null) {
    this.htmlAudio = htmlAudio
    this.timeline = null
    this.clearHtmlTimers()
    this.stopWaDriftTimer()
    this.stopUiTicker()
    this.callbacks.onDriftReport?.(null)

    if (this.mode === 'webaudio') {
      const src = this.activeSource
      this.activeSource = null
      this.isPlaying = false
      this.playAnchor = null
      this.pausedPos = position

      if (src && this.ctx) {
        src.onended = null
        const targetCtxTime = this.serverTimeToCtxTime(positionAt)
        const nowCtx = this.ctx.currentTime
        try {
          if (targetCtxTime !== null && targetCtxTime > nowCtx + 0.01 && targetCtxTime < nowCtx + 1.5) {
            src.stop(targetCtxTime)
          } else {
            src.stop()
          }
        } catch {}
      }
      this.stopKeepalive()
      this.callbacks.onTimeUpdate(position)
      return
    }

    // HTMLAudio 降级同步暂停
    if (htmlAudio) {
      this.isPlaying = false
      this.pausedPos = position
      const delayMs = (positionAt - this.clock.serverNow() - this.clock.getManualOffsetMs() / 1000) * 1000
      if (delayMs > 15 && delayMs < 1000) {
        const doPause = () => {
          htmlAudio.pause()
          try {
            htmlAudio.currentTime = position
          } catch {}
          this.callbacks.onTimeUpdate(position)
        }
        const waitMs = Math.max(0, delayMs - 20)
        this.htmlPauseTimeout = window.setTimeout(() => {
          this.htmlPauseTimeout = null
          const spin = () => {
            const rem = (positionAt - this.clock.serverNow() - this.clock.getManualOffsetMs() / 1000) * 1000
            if (rem <= 2) {
              this.htmlPauseRaf = null
              doPause()
            } else {
              this.htmlPauseRaf = requestAnimationFrame(spin)
            }
          }
          this.htmlPauseRaf = requestAnimationFrame(spin)
        }, waitMs)
      } else {
        htmlAudio.pause()
        if (Math.abs(htmlAudio.currentTime - position) > 0.05) {
          try {
            htmlAudio.currentTime = position
          } catch {}
        }
        this.callbacks.onTimeUpdate(position)
      }
    }
  }

  /** 当用户修改了单机延迟微调（ms）时，若正在播放立刻按新偏移重对齐 */
  onManualOffsetChanged() {
    if (!this.isPlaying || !this.timeline) return
    if (this.mode === 'webaudio') {
      this.checkWebAudioDrift()
    } else if (this.htmlAudio) {
      this.checkHtmlDrift()
    }
  }

  // ---------- Web Audio 连续晶振锁相（每 500ms） ----------

  private startWaDriftTimer() {
    this.stopWaDriftTimer()
    this.waDriftTimer = window.setInterval(() => {
      this.checkWebAudioDrift()
    }, WA_DRIFT_INTERVAL_MS)
  }

  private stopWaDriftTimer() {
    if (this.waDriftTimer !== null) {
      window.clearInterval(this.waDriftTimer)
      this.waDriftTimer = null
    }
  }

  private checkWebAudioDrift() {
    if (!this.isPlaying || !this.activeSource || !this.playAnchor || !this.timeline || !this.ctx || !this.currentBuffer) {
      return
    }
    const hw = this.getHardwareClock()
    if (!hw) return
    // 尚未到预约起播点或起播不足 150ms 时不介入
    if (hw.contextTime < this.playAnchor.ctxTime + 0.15) return

    const manualSec = this.clock.getManualOffsetMs() / 1000
    const serverAtHw = this.clock.serverNowAtPerf(hw.perfTimeMs)
    const expectedPos = this.timeline.position + (serverAtHw + manualSec - this.timeline.positionAt)
    const actualPos = this.playAnchor.trackPos + (hw.contextTime - this.playAnchor.ctxTime) * this.playAnchor.rate
    const drift = expectedPos - actualPos // 正 = 本机落后需微加速，负 = 本机超前需微减速

    this.callbacks.onDriftReport?.(Math.round(drift * 10000) / 10)

    const absDrift = Math.abs(drift)
    if (absDrift <= WA_DEADZONE_SEC) {
      if (this.playAnchor.rate !== 1.0) {
        this.setWebAudioRate(1.0)
      }
      return
    }

    if (absDrift > WA_RESYNC_THRESHOLD_SEC) {
      // 大偏差（如锁屏唤醒/大幅修改延迟补偿）：60ms 后原子无缝切换新音源节点，零静音断层
      this.atomicResyncWebAudio()
      return
    }

    // 2ms ~ 45ms：纯重采样极微变速锁相（±0.07% ~ ±0.8%，无 WSOLA 杂音）
    const rateDelta = Math.max(-WA_MAX_RATE_DELTA, Math.min(WA_MAX_RATE_DELTA, drift * 0.35))
    const newRate = 1.0 + rateDelta
    if (Math.abs(newRate - this.playAnchor.rate) > 0.00015) {
      this.setWebAudioRate(newRate)
    }
  }

  private setWebAudioRate(newRate: number) {
    if (!this.ctx || !this.activeSource || !this.playAnchor) return
    const nowCtx = this.ctx.currentTime
    const elapsed = Math.max(0, nowCtx - this.playAnchor.ctxTime)
    this.playAnchor = {
      ctxTime: nowCtx,
      trackPos: this.playAnchor.trackPos + elapsed * this.playAnchor.rate,
      rate: newRate,
    }
    this.activeSource.playbackRate.setValueAtTime(newRate, nowCtx)
  }

  private atomicResyncWebAudio() {
    if (!this.ctx || !this.gainNode || !this.currentBuffer || !this.timeline) return
    const targetCtxTime = this.serverTimeToCtxTime(this.timeline.positionAt)
    if (targetCtxTime === null) return

    const switchCtxTime = this.ctx.currentTime + 0.06
    const newOffset = this.timeline.position + (switchCtxTime - targetCtxTime)
    const dur = this.currentBuffer.buffer.duration
    if (newOffset < 0 || newOffset >= dur - 0.05) return

    const oldSrc = this.activeSource
    const newSrc = this.ctx.createBufferSource()
    newSrc.buffer = this.currentBuffer.buffer
    newSrc.playbackRate.value = 1.0
    newSrc.connect(this.gainNode)

    this.activeSource = newSrc
    this.playAnchor = {
      ctxTime: switchCtxTime,
      trackPos: newOffset,
      rate: 1.0,
    }

    newSrc.onended = () => {
      if (this.activeSource === newSrc && this.isPlaying) {
        this.activeSource = null
        this.isPlaying = false
        this.playAnchor = null
        this.stopUiTicker()
        this.stopWaDriftTimer()
        this.stopKeepalive()
        this.pausedPos = dur
        this.callbacks.onTimeUpdate(dur)
        this.callbacks.onEnded()
      }
    }

    if (oldSrc) {
      oldSrc.onended = null
      try {
        oldSrc.stop(switchCtxTime)
      } catch {}
    }
    newSrc.start(switchCtxTime, newOffset)
  }

  // ---------- HTMLAudio 降级精准起播 + 闭环 PI-PLL ----------

  private scheduleHtmlPlay(
    audio: HTMLAudioElement,
    position: number,
    positionAt: number,
    isCurrentGen: () => boolean
  ) {
    this.clearHtmlTimers()
    const manualSec = this.clock.getManualOffsetMs() / 1000
    const delayMs = (positionAt - this.clock.serverNow() - manualSec) * 1000

    const fire = () => {
      if (!isCurrentGen()) return
      const curManual = this.clock.getManualOffsetMs() / 1000
      const fresh = position + Math.max(0, this.clock.serverNow() + curManual - positionAt)
      if (Math.abs(audio.currentTime - fresh) > 0.03) {
        try {
          audio.currentTime = fresh
        } catch {}
      }
      audio.playbackRate = 1.0
      audio
        .play()
        .then(() => {
          if (!isCurrentGen()) return
          this.isPlaying = true
          this.htmlStartedAtPerf = performance.now()
          this.callbacks.onJoined()
          this.scheduleHtmlPllTick()
        })
        .catch(() => {
          this.callbacks.onNeedJoin()
        })
    }

    if (delayMs > 15 && delayMs < 2500) {
      try {
        audio.pause()
      } catch {}
      if (Math.abs(audio.currentTime - position) > 0.02) {
        try {
          audio.currentTime = position
        } catch {}
      }
      const coarseMs = Math.max(0, delayMs - 25)
      this.htmlStartTimeout = window.setTimeout(() => {
        this.htmlStartTimeout = null
        const spin = () => {
          if (!isCurrentGen()) return
          const rem = (positionAt - this.clock.serverNow() - this.clock.getManualOffsetMs() / 1000) * 1000
          if (rem <= 2) {
            this.htmlStartRaf = null
            fire()
          } else {
            this.htmlStartRaf = requestAnimationFrame(spin)
          }
        }
        this.htmlStartRaf = requestAnimationFrame(spin)
      }, coarseMs)
    } else {
      fire()
    }
  }

  private scheduleHtmlPllTick() {
    if (this.htmlPllTimer !== null) {
      window.clearTimeout(this.htmlPllTimer)
      this.htmlPllTimer = null
    }
    if (!this.isPlaying || this.mode !== 'htmlaudio') return
    const elapsed = performance.now() - this.htmlStartedAtPerf
    const interval = elapsed < 3000 ? HTML_FAST_INTERVAL_MS : HTML_STEADY_INTERVAL_MS
    this.htmlPllTimer = window.setTimeout(() => {
      this.htmlPllTimer = null
      this.checkHtmlDrift()
      this.scheduleHtmlPllTick()
    }, interval)
  }

  private checkHtmlDrift() {
    const audio = this.htmlAudio
    const tl = this.timeline
    if (!this.isPlaying || !audio || !tl || audio.paused || audio.readyState < 2) return

    const manualSec = this.clock.getManualOffsetMs() / 1000
    const serverNow = this.clock.serverNow()
    if (serverNow + manualSec < tl.positionAt + 0.1) return

    const expected = tl.position + (serverNow + manualSec - tl.positionAt)
    const now = audio.currentTime
    if (!isFinite(now)) return

    const drift = expected - now
    this.callbacks.onDriftReport?.(Math.round(drift * 10000) / 10)
    const absDrift = Math.abs(drift)

    if (absDrift <= HTML_DEADZONE_SEC) {
      if (audio.playbackRate !== 1.0) {
        audio.playbackRate = 1.0
        ;(audio as any).preservesPitch = true
      }
      return
    }

    if (absDrift > HTML_SEEK_THRESHOLD_SEC) {
      audio.playbackRate = 1.0
      ;(audio as any).preservesPitch = true
      try {
        audio.currentTime = expected + 0.035
      } catch {}
      return
    }

    const delta = Math.max(-HTML_MAX_RATE_DELTA, Math.min(HTML_MAX_RATE_DELTA, drift * 0.45))
    // 微小调速（≤1.5%）关闭 preservesPitch 避免 WSOLA 帧缓冲相位跳变
    ;(audio as any).preservesPitch = Math.abs(delta) > 0.015
    audio.playbackRate = 1.0 + delta
  }

  // ---------- 1Hz 节拍校准模式（用于两台设备扬声器物理对齐） ----------

  async startCalibration(): Promise<boolean> {
    const running = await this.ensureRunning()
    if (!running || !this.ctx) return false
    this.calibrating = true
    this.calLastScheduledSec = -1
    // 校准期间将音乐静音，方便专注听节拍重合
    if (this.gainNode) {
      this.gainNode.gain.setTargetAtTime(0, this.ctx.currentTime, 0.02)
    }
    this.scheduleCalibrationClicks()
    if (this.calTimer !== null) window.clearInterval(this.calTimer)
    this.calTimer = window.setInterval(() => this.scheduleCalibrationClicks(), 200)
    return true
  }

  stopCalibration() {
    this.calibrating = false
    if (this.calTimer !== null) {
      window.clearInterval(this.calTimer)
      this.calTimer = null
    }
    for (const osc of this.calNodes) {
      try {
        osc.stop()
      } catch {}
    }
    this.calNodes.clear()
    if (this.gainNode && this.ctx) {
      this.gainNode.gain.setTargetAtTime(this.volume, this.ctx.currentTime, 0.02)
    }
  }

  isCalibrating(): boolean {
    return this.calibrating
  }

  private scheduleCalibrationClicks() {
    if (!this.calibrating || !this.ctx) return
    const nowServer = this.clock.serverNow()
    const startSec = Math.max(Math.ceil(nowServer + 0.15), this.calLastScheduledSec + 1)
    const endSec = Math.floor(nowServer + 0.9)

    for (let sec = startSec; sec <= endSec; sec++) {
      const ctxTime = this.serverTimeToCtxTime(sec)
      if (ctxTime === null || ctxTime < this.ctx.currentTime + 0.01) continue

      const osc = this.ctx.createOscillator()
      const env = this.ctx.createGain()
      // 每 4 拍第 1 拍高音（1320Hz），其余 880Hz，便于区分整拍顺序
      osc.type = 'sine'
      osc.frequency.value = sec % 4 === 0 ? 1320 : 880

      env.gain.setValueAtTime(0.0001, ctxTime)
      env.gain.linearRampToValueAtTime(0.45, ctxTime + 0.0015)
      env.gain.setValueAtTime(0.45, ctxTime + 0.008)
      env.gain.exponentialRampToValueAtTime(0.0001, ctxTime + 0.018)

      osc.connect(env)
      env.connect(this.ctx.destination)
      this.calNodes.add(osc)
      osc.onended = () => {
        this.calNodes.delete(osc)
        try {
          osc.disconnect()
          env.disconnect()
        } catch {}
      }
      osc.start(ctxTime)
      osc.stop(ctxTime + 0.022)
      this.calLastScheduledSec = sec
    }
  }

  // ---------- UI 进度刷新与清理 ----------

  private startUiTicker() {
    this.stopUiTicker()
    const tick = (now: number) => {
      if (!this.isPlaying || this.mode !== 'webaudio') {
        this.uiRafId = null
        return
      }
      // 约 15Hz 更新 store.currentTime（比 <audio> timeupdate 4Hz 歌词更顺滑）
      if (now - this.lastUiEmitAt >= 66) {
        this.lastUiEmitAt = now
        this.callbacks.onTimeUpdate(this.getCurrentPosition())
      }
      this.uiRafId = requestAnimationFrame(tick)
    }
    this.uiRafId = requestAnimationFrame(tick)
  }

  private stopUiTicker() {
    if (this.uiRafId !== null) {
      cancelAnimationFrame(this.uiRafId)
      this.uiRafId = null
    }
  }

  private clearHtmlTimers() {
    if (this.htmlStartTimeout !== null) {
      window.clearTimeout(this.htmlStartTimeout)
      this.htmlStartTimeout = null
    }
    if (this.htmlStartRaf !== null) {
      cancelAnimationFrame(this.htmlStartRaf)
      this.htmlStartRaf = null
    }
    if (this.htmlPauseTimeout !== null) {
      window.clearTimeout(this.htmlPauseTimeout)
      this.htmlPauseTimeout = null
    }
    if (this.htmlPauseRaf !== null) {
      cancelAnimationFrame(this.htmlPauseRaf)
      this.htmlPauseRaf = null
    }
    if (this.htmlPllTimer !== null) {
      window.clearTimeout(this.htmlPllTimer)
      this.htmlPllTimer = null
    }
    if (this.htmlAudio && this.htmlAudio.playbackRate !== 1.0) {
      this.htmlAudio.playbackRate = 1.0
      ;(this.htmlAudio as any).preservesPitch = true
    }
  }

  private stopPlaybackOnly() {
    this.stopUiTicker()
    this.stopWaDriftTimer()
    this.clearHtmlTimers()
    if (this.activeSource) {
      this.activeSource.onended = null
      try {
        this.activeSource.stop()
      } catch {}
      this.activeSource = null
    }
    this.isPlaying = false
    this.playAnchor = null
    this.stopKeepalive()
    if (this.htmlAudio && !this.htmlAudio.paused) {
      try {
        this.htmlAudio.pause()
      } catch {}
    }
  }

  /** 退出同步模式时彻底停止并释放音频缓存 */
  dispose() {
    this.stopCalibration()
    this.stopPlaybackOnly()
    this.timeline = null
    if (this.loadAbort) {
      this.loadAbort.abort()
      this.loadAbort = null
    }
    if (this.preloadInFlight) {
      this.preloadInFlight.abort.abort()
      this.preloadInFlight = null
    }
    this.currentBuffer = null
    this.preloadBuffer = null
    this.callbacks.onDriftReport?.(null)
  }
}
