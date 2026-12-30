<template>
  <div
    class="player-detail-root fixed inset-0 z-50 flex text-white selection:bg-white/20 font-sans overflow-hidden bg-gray-900"
    @wheel="handleRootWheel"
  >
    
    <!-- 动态高斯模糊背景 -->
    <div class="absolute inset-0 z-0 pointer-events-none transform-gpu translate-z-0">
      <div 
        class="absolute inset-0 bg-cover bg-center transition-opacity duration-1000 blur-[80px] opacity-80 will-change-transform"
        :style="{ backgroundImage: `url(${resolvedCoverUrl})` }"
      ></div>
      <div class="absolute inset-0 bg-black/55 md:bg-black/45"></div>
    </div>

    <div class="relative z-10 flex flex-col landscape:flex-row md:flex-row w-full h-full mx-auto">
      
      <!-- 歌词/封面 区域：外层独立做渐隐遮罩，内层独立滚动，避免 Safari 遮罩闪烁 -->
      <div 
        class="lyrics-mask-wrapper w-full landscape:w-1/2 md:w-1/2 flex-1 landscape:h-full md:h-full relative overflow-hidden order-1 landscape:order-2 md:order-2"
      >
        <transition name="fade-slow">
          <!-- 状态A：详情数据加载中 -->
          <div v-if="isDetailLoading && !player.currentTrack?.is_bilibili && !player.currentTrack?.is_online" class="w-full h-full flex items-center justify-center"></div>

          <!-- 状态B：有时间轴 LRC 歌词 -> 平滑滚动高亮面板 -->
          <div 
            v-else-if="parsedLyrics.length > 0"
            class="relative w-full h-full overflow-y-auto px-6 landscape:px-12 md:pl-12 md:pr-24 flex flex-col text-center landscape:text-left md:text-left pb-[38vh] landscape:pb-[50vh] md:pb-[50vh] pt-[35vh] landscape:pt-[45vh] md:pt-[45vh] lyrics-scroll" 
            ref="lyricsContainer"
            @wheel.passive="handleUserInteraction"
            @touchstart.passive="handleUserInteraction"
            @touchmove.passive="handleUserInteraction"
          >
            <div 
              v-for="(line, index) in parsedLyrics" 
              :key="index"
              class="lyric-line cursor-pointer block py-3 md:py-3.5 origin-center landscape:origin-left md:origin-left"
              :class="getLyricStateClass(index)"
              :ref="el => setLyricRef(el, index)"
              @click="seekToLine(line.time)"
            >
              <p class="lyric-main-text font-bold leading-[1.45]">{{ line.text }}</p>
              <p v-if="line.subText" class="lyric-sub-text font-medium mt-1 leading-[1.4]">{{ line.subText }}</p>
            </div>
          </div>

          <!-- 状态B2：无时间轴的纯文本歌词 -> 可手动滚动阅读 -->
          <div
            v-else-if="plainLyricsLines.length > 0"
            class="relative w-full h-full overflow-y-auto px-6 landscape:px-12 md:pl-12 md:pr-24 flex flex-col text-center landscape:text-left md:text-left py-16 lyrics-scroll"
          >
            <p class="text-xs text-white/40 mb-4 tracking-wider uppercase">纯文本歌词（无时间轴）</p>
            <p
              v-for="(text, index) in plainLyricsLines"
              :key="index"
              class="text-white/80 font-medium py-1.5 text-base md:text-lg leading-relaxed break-words"
            >
              {{ text }}
            </p>
          </div>

          <!-- 状态C：无歌词时 -->
          <div v-else class="w-full h-full flex flex-col items-center landscape:items-start md:items-start justify-center px-6 landscape:px-12 landscape:pr-32 md:pl-12 md:pr-32">
            <div :class="coverShellClass" class="player-detail-mobile-cover md:hidden landscape:hidden w-full aspect-square overflow-hidden mb-8 bg-black/20 ring-1 ring-inset ring-white/15" @click="togglePlay">
              <img :src="resolvedCoverUrl" alt="cover" :class="coverImageClass" :style="coverSpinStyle" class="w-full h-full object-cover" referrerpolicy="no-referrer" @error="onCoverError" />
            </div>
            <p class="text-white/50 text-center landscape:text-left md:text-left text-lg landscape:text-3xl md:text-3xl font-bold tracking-wider">
              {{ noLyricsText }}
            </p>
          </div>
        </transition>
      </div>

      <!-- 播放控制区 -->
      <div class="w-full landscape:w-1/2 md:w-1/2 h-auto landscape:h-full md:h-full flex flex-col items-center justify-end landscape:justify-center md:justify-center px-6 landscape:px-8 md:px-12 pb-10 landscape:pb-4 md:pb-10 md:landscape:pb-4 pt-8 landscape:pt-4 md:py-10 md:landscape:pt-4 shrink-0 order-2 landscape:order-1 md:order-1 z-20 bg-gradient-to-t from-black/80 via-black/40 to-transparent landscape:bg-none md:bg-none">
        <div class="player-detail-stack flex flex-col">
          
          <div :class="coverShellClass" class="player-detail-cover hidden landscape:block md:block w-full mx-auto overflow-hidden bg-black/20 shrink-0 relative ring-1 ring-inset ring-white/15" style="aspect-ratio: 1 / 1;" @click="togglePlay">
            <img :src="resolvedCoverUrl" alt="cover" :class="coverImageClass" :style="coverSpinStyle" class="w-full h-full object-cover" referrerpolicy="no-referrer" @error="onCoverError" />
          </div>

          <div class="mt-0 landscape:mt-3 md:mt-8 md:landscape:mt-3 flex justify-between items-center gap-3 w-full relative">
            <div class="flex flex-col truncate text-left flex-1 min-w-0">
              <h2 class="text-xl landscape:text-xl md:text-2xl font-bold truncate tracking-tight text-white drop-shadow-sm w-full">
                {{ player.currentTrack?.title || '未知歌曲' }}
              </h2>
              <div class="text-sm landscape:text-sm md:text-base text-white/70 truncate mt-1 landscape:mt-1 md:mt-1.5 font-medium w-full">
                {{ player.currentTrack?.artist_name || '未知歌手' }}
              </div>
            </div>

            <div class="flex items-center shrink-0">
              <button
                type="button"
                @click="showOptionsMenu = true"
                title="更多操作"
                class="p-1.5 text-white/75 hover:text-white active:scale-90 transition cursor-pointer focus-visible:outline-none"
              >
                <Icon icon="mdi:dots-vertical" class="w-5 h-5" />
              </button>
            </div>
          </div>

          <!-- 进度条：支持点击、鼠标拖拽、移动端触控拖拽（拖拽时流体加粗） -->
          <div class="mt-5 landscape:mt-3 md:mt-7 md:landscape:mt-3 flex items-center justify-between w-full text-xs landscape:text-xs md:text-sm font-medium space-x-3 landscape:space-x-3 md:space-x-4">
            <span
              class="w-10 text-left tabular-nums transition-colors duration-150"
              :class="isSeeking ? 'text-white font-semibold' : 'text-white/60'"
            >{{ formatTime(displayCurrentTime) }}</span>
            <div 
              ref="seekBarRef"
              class="flex-1 py-3 -my-3 cursor-pointer relative group flex items-center select-none touch-none"
              @mousedown="startSeekDrag"
              @touchstart.prevent="startSeekDrag"
            >
              <div
                class="w-full bg-white/22 rounded-full relative transition-all duration-150"
                :class="isSeeking ? 'h-2.5' : 'h-1.5 group-hover:h-2'"
              >
                <div class="absolute left-0 top-0 h-full bg-white rounded-full" :style="{ width: displayProgress + '%' }"></div>
                <div 
                  class="seek-thumb absolute top-1/2 w-3.5 h-3.5 bg-white rounded-full shadow-md"
                  :class="{ 'seek-thumb-dragging': isSeeking }"
                  :style="{ left: `calc(${displayProgress}% - 7px)` }"
                ></div>
              </div>
            </div>
            <span
              class="w-10 text-right tabular-nums transition-colors duration-150"
              :class="isSeeking ? 'text-white font-semibold' : 'text-white/60'"
            >{{ formatTime(player.duration) }}</span>
          </div>

          <div class="mt-5 landscape:mt-3 md:mt-6 md:landscape:mt-2 flex items-center justify-between w-full px-1">
            <button @click="$emit('close')" title="收起 (Esc)" class="w-9 h-9 rounded-full flex items-center justify-center text-white/70 hover:text-white hover:bg-white/12 active:scale-90 transition cursor-pointer focus-visible:outline-none">
              <Icon icon="mdi:chevron-down" class="w-6 h-6" />
            </button>
            <button class="text-white hover:text-white/80 active:scale-90 transition-all p-2 cursor-pointer focus-visible:outline-none" :class="{ 'opacity-30 cursor-not-allowed': !player.hasPrev }" @click="prevTrack">
              <Icon icon="mdi:skip-previous" class="w-6 h-6 md:w-7 md:h-7" />
            </button>
            <button class="text-white hover:opacity-90 active:scale-90 transition-transform flex items-center justify-center w-14 h-14 md:w-16 md:h-16 rounded-full hover:bg-white/10 drop-shadow-md cursor-pointer focus-visible:outline-none" @click="togglePlay">
              <Icon v-if="!player.isPlaying" icon="mdi:play" class="w-10 h-10 md:w-12 md:h-12 ml-0.5" />
              <Icon v-else icon="mdi:pause" class="w-10 h-10 md:w-12 md:h-12" />
            </button>
            <button class="text-white hover:text-white/80 active:scale-90 transition-all p-2 cursor-pointer focus-visible:outline-none" :class="{ 'opacity-30 cursor-not-allowed': !player.hasNext }" @click="nextTrack">
              <Icon icon="mdi:skip-next" class="w-6 h-6 md:w-7 md:h-7" />
            </button>
            <button
              class="p-2 active:scale-90 transition cursor-pointer focus-visible:outline-none"
              :class="player.playMode === 'shuffle' || player.playMode === 'single'
                ? 'text-white'
                : 'text-white/55 hover:text-white'"
              @click="player.togglePlayMode()"
              title="切换播放模式"
            >
              <Icon v-if="player.playMode === 'shuffle'" icon="mdi:shuffle-variant" class="w-5 h-5" />
              <Icon v-else-if="player.playMode === 'single'" icon="mdi:repeat-once" class="w-5 h-5" />
              <Icon v-else icon="mdi:repeat" class="w-5 h-5" />
            </button>
          </div>

        </div>
      </div>
      
    </div>

    <IosActionSheet
      v-model="showOptionsMenu"
      :title="player.currentTrack?.title || '未知歌曲'"
      :subtitle="player.currentTrack?.artist_name || '未知歌手'"
      :cover="resolvedCoverUrl"
      :badge="audioBadgeLabel"
      :items="actionSheetItems"
      @select="handleActionSheetSelect"
    />

    <TrackDetailModal v-model="showDetailModal" :track="player.currentTrack" />
    <EditTrackModal v-model="showEditModal" :track="player.currentTrack" @success="handleTrackUpdated" />
    <AddToPlaylistModal v-model="showAddToPlaylistModal" :track="player.currentTrack" />
    <SourceSwitchModal
      v-model="showSourceSwitchModal"
      :sources="switchableSources"
      :current-source="player.currentOnlineSource"
      :has-local="!!player.currentTrack?.local_track_id"
      :local-format="player.currentTrack?.local_format || ''"
      @select="requestSwitchSource"
    />
    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { computed, ref, watch, nextTick, onBeforeUpdate, onMounted, onUnmounted } from 'vue'
import { Icon } from '@iconify/vue'
import { usePlayerStore } from '../stores/player'
import EditTrackModal from './EditTrackModal.vue'
import TrackDetailModal from './TrackDetailModal.vue'
import AddToPlaylistModal from './AddToPlaylistModal.vue'
import SourceSwitchModal from './SourceSwitchModal.vue'
import IosActionSheet from './IosActionSheet.vue'
import AppleToast from './AppleToast.vue'
import request, { getBiliImageUrl, getNeteaseImageUrl } from '../api'
import { getStreamUrl } from '../utils/streamUrl'
import { useTokenExists } from '../composables/useTokenExists'
import { useSyncPlayback } from '../composables/useSyncPlayback'
import { useTheme } from '../composables/useTheme'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['close', 'trackUpdated', 'switchSource'])
const player = usePlayerStore()
const hasToken = useTokenExists()
const sync = useSyncPlayback()
const theme = useTheme()
const lyricsContainer = ref(null)
const seekBarRef = ref(null)
const showEditModal = ref(false)
const showDetailModal = ref(false)
const showAddToPlaylistModal = ref(false)
const showSourceSwitchModal = ref(false)
const showOptionsMenu = ref(false)
const lyricRefs = ref({})
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')
const biliCoverBlobUrl = ref('')

// 进度条拖拽状态
const isSeeking = ref(false)
const dragPercent = ref(0)

let isUserScrolling = false
let scrollTimeout = null
let scrollRafId = null
let isSwitchingTrack = false
let switchTimer = null

const isDetailLoading = ref(false)
let loadingTimeout = null

const resolvedCoverUrl = computed(() => {
  const t = player.currentTrack
  if (!t) return DEFAULT_TRACK_COVER
  if (biliCoverBlobUrl.value) return biliCoverBlobUrl.value
  if (t._coverUrlLarge) return t._coverUrlLarge
  if (t.track_cover) {
    if (t.is_bilibili) return getBiliImageUrl(t.track_cover, 'large')
    if (t.is_online) return getNeteaseImageUrl(t.track_cover, 600)
    return t.track_cover
  }
  return DEFAULT_TRACK_COVER
})

const savingOnline = ref(false)
const DEFAULT_SWITCH_SOURCES = [
  { id: 'netease', name: '网易云直链' },
  { id: 'bodian', name: '波点音乐' },
  { id: 'kuwo', name: '酷我音乐' },
  { id: 'kugou', name: '酷狗音乐' },
  { id: 'migu', name: '咪咕音乐' },
  { id: 'pyncmd', name: 'GD聚合源' },
  { id: 'bilibili', name: 'Bilibili' },
]

const switchableSources = computed(() => {
  const list = player.currentOnlineSource?.available_sources
  if (Array.isArray(list) && list.length > 0) {
    return list.filter(s => s.enabled)
  }
  return DEFAULT_SWITCH_SOURCES
})

const openSourceSwitchModal = () => {
  showOptionsMenu.value = false
  showSourceSwitchModal.value = true
}

const requestSwitchSource = (sourceId) => {
  showOptionsMenu.value = false
  showSourceSwitchModal.value = false
  showToast('正在切换音源...', 'success')
  emit('switchSource', sourceId)
}

const saveCurrentOnlineTrack = async () => {
  const t = player.currentTrack
  if (!t || !t.is_online || savingOnline.value) return
  savingOnline.value = true
  try {
    const res = await request.post('/online/download/', {
      netease_id: t.netease_id,
      title: t.title,
      artist_name: t.artist_name,
      album_title: t.album_title,
      track_cover: t.track_cover,
      duration_ms: t.duration_ms || Math.round((t.duration || 0) * 1000),
      prefer_source: player.currentOnlineSource?.source && player.currentOnlineSource.source !== 'local'
        ? player.currentOnlineSource.source
        : undefined
    }, { timeout: 180000 })
    if (res.data?.track_id) {
      t.local_track_id = res.data.track_id
      t.local_format = res.data.format || 'mp3'
    }
    showOptionsMenu.value = false
    showToast(res.data?.message || '已保存到音乐库', 'success')
    player.triggerLibraryRefresh()
  } catch (err) {
    showToast(err?.response?.data?.message || '保存失败，请稍后重试', 'error')
  } finally {
    savingOnline.value = false
  }
}

const onCoverError = (e) => {
  if (e.target && e.target.src !== DEFAULT_TRACK_COVER) {
    e.target.src = DEFAULT_TRACK_COVER
  }
}

const noLyricsText = computed(() => {
  if (player.currentTrack?.is_bilibili || player.currentTrack?.is_online) {
    // currentTrackDetail === null 表示仍在请求中；非空但无歌词说明已查完且无匹配
    return player.currentTrackDetail === null ? '正在获取歌词...' : '暂无歌词'
  }
  return '暂无歌词'
})

const displayProgress = computed(() => {
  if (isSeeking.value) return dragPercent.value
  return player.progress
})

const displayCurrentTime = computed(() => {
  if (isSeeking.value && player.duration) {
    return (dragPercent.value / 100) * player.duration
  }
  return player.currentTime
})

const cancelScrollAnimation = () => {
  if (scrollRafId !== null) {
    cancelAnimationFrame(scrollRafId)
    scrollRafId = null
  }
}

watch(() => player.currentTrack?.id, (newId, oldId) => {
  if (newId !== oldId) {
    cancelScrollAnimation()
    isSwitchingTrack = true
    isUserScrolling = false
    
    if (lyricsContainer.value) {
      lyricsContainer.value.scrollTop = 0
    }
    lyricRefs.value = {}

    if (switchTimer) clearTimeout(switchTimer)
    switchTimer = setTimeout(() => {
      isSwitchingTrack = false
    }, 600)
  }

  if (!newId) {
    isDetailLoading.value = false
    if (loadingTimeout) { clearTimeout(loadingTimeout); loadingTimeout = null }
    return
  }
  
  if (player.currentTrack?.is_bilibili || player.currentTrack?.is_online) {
    isDetailLoading.value = false
    if (loadingTimeout) { clearTimeout(loadingTimeout); loadingTimeout = null }
    return
  }
  
  if (newId !== player.currentTrackDetail?.id) {
    isDetailLoading.value = true
    if (loadingTimeout) clearTimeout(loadingTimeout)
    loadingTimeout = setTimeout(() => {
      isDetailLoading.value = false
    }, 800)
  } else {
    isDetailLoading.value = false
  }
}, { immediate: true })

watch(() => player.currentTrackDetail?.id, (newDetailId) => {
  if (newDetailId === player.currentTrack?.id) {
    isDetailLoading.value = false
    if (loadingTimeout) { clearTimeout(loadingTimeout); loadingTimeout = null }
  }
})

watch(() => player.currentTrack, async (track) => {
  if (track?.is_bilibili && track.track_cover) {
    const cachedUrl = player.biliCoverCache.get(track.bvid)
    if (cachedUrl) {
      biliCoverBlobUrl.value = cachedUrl
    } else {
      const coverUrl = getBiliImageUrl(track.track_cover, 'large')
      const blobUrl = await player.preloadBiliCover(coverUrl, track.bvid)
      biliCoverBlobUrl.value = blobUrl
    }
  } else {
    biliCoverBlobUrl.value = ''
  }
}, { immediate: true })

const showToast = (message, type = 'error') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

onBeforeUpdate(() => {
  lyricRefs.value = {}
})

const setSystemChromeColor = (color) => {
  document.documentElement.style.backgroundColor = color
  document.body.style.backgroundColor = color
  const meta = document.querySelector('meta[name="theme-color"]')
  if (meta) meta.setAttribute('content', color)
}

onMounted(async () => {
  setSystemChromeColor('#101828')
  await nextTick()
  if (currentLyricIndex.value >= 0) {
    scrollToCenter(currentLyricIndex.value, 'auto')
  } else if (parsedLyrics.value.length > 0) {
    scrollToCenter(0, 'auto')
  }
  window.addEventListener('keydown', handleKeydown)
})

onUnmounted(() => {
  theme.syncSystemChrome()
  window.removeEventListener('keydown', handleKeydown)
  stopSeekListeners()
  cancelScrollAnimation()
  if (scrollTimeout) { clearTimeout(scrollTimeout); scrollTimeout = null }
  if (loadingTimeout) { clearTimeout(loadingTimeout); loadingTimeout = null }
  if (switchTimer) { clearTimeout(switchTimer); switchTimer = null }
  lyricRefs.value = {}
})

const handleKeydown = (e) => {
  if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return
  switch (e.code) {
    case 'Space':
    case 'KeyP':
      e.preventDefault(); e.stopPropagation(); togglePlay(); break
    case 'KeyQ':
    case 'ArrowLeft':
      e.preventDefault(); e.stopPropagation(); prevTrack(); break
    case 'KeyE':
    case 'ArrowRight':
      e.preventDefault(); e.stopPropagation(); nextTrack(); break
    case 'KeyM':
      e.preventDefault(); e.stopPropagation(); player.togglePlayMode(); break
    case 'KeyZ':
    case 'Escape':
      e.preventDefault(); e.stopPropagation(); emit('close'); break
  }
}

const setLyricRef = (el, index) => {
  if (el) lyricRefs.value[index] = el
}

/**
 * 增强版 LRC 解析器：
 * 1. 支持一行多时间戳（如 [00:45.10][01:52.30]副歌）
 * 2. 支持 1~3 位分钟与 1~3 位毫秒
 * 3. 自动合并同一时间戳的双语/翻译行（主行 + subText 译文行）
 */
const parsedLyrics = computed(() => {
  if (!player.currentTrack) return []
  const lyrics = player.currentTrackDetail?.lyrics
  if (!lyrics) return []

  const timeTagRe = /\[(\d{1,3}):(\d{2})(?:[:.](\d{1,3}))?\]/g
  const rawItems = []

  for (const line of lyrics.split(/\r?\n/)) {
    const times = []
    let match
    timeTagRe.lastIndex = 0
    while ((match = timeTagRe.exec(line)) !== null) {
      const minutes = parseInt(match[1], 10)
      const seconds = parseInt(match[2], 10)
      const msRaw = match[3] || '0'
      const milliseconds = parseInt(msRaw.padEnd(3, '0').slice(0, 3), 10)
      times.push(minutes * 60 + seconds + milliseconds / 1000)
    }
    if (times.length === 0) continue

    const text = line.replace(timeTagRe, '').trim()
    if (!text) continue
    for (const time of times) {
      rawItems.push({ time, text })
    }
  }

  rawItems.sort((a, b) => a.time - b.time)

  // 合并同时间戳的双语/翻译行
  const merged = []
  for (const item of rawItems) {
    const last = merged[merged.length - 1]
    if (last && Math.abs(last.time - item.time) < 0.05) {
      if (!last.subText) {
        last.subText = item.text
      } else {
        last.subText += ' / ' + item.text
      }
    } else {
      merged.push({ time: item.time, text: item.text, subText: '' })
    }
  }
  return merged
})

/** 降级：当歌词存在但完全没有时间戳时，作为纯文本行展示 */
const plainLyricsLines = computed(() => {
  if (parsedLyrics.value.length > 0) return []
  const lyrics = player.currentTrackDetail?.lyrics
  if (!lyrics || !lyrics.trim()) return []
  return lyrics
    .split(/\r?\n/)
    .map(l => l.replace(/^\[[a-zA-Z]+:[^\]]*\]$/, '').trim())
    .filter(Boolean)
})

const currentLyricIndex = computed(() => {
  const currentTime = player.currentTime
  if (!parsedLyrics.value.length) return -1
  for (let i = parsedLyrics.value.length - 1; i >= 0; i--) {
    if (currentTime >= parsedLyrics.value[i].time) {
      return i
    }
  }
  return -1
})

watch(currentLyricIndex, async (newIndex) => {
  if (!isUserScrolling && !isSwitchingTrack) {
    await nextTick()
    if (newIndex >= 0) {
      scrollToCenter(newIndex)
    } else if (newIndex === -1 && parsedLyrics.value.length > 0) {
      scrollToCenter(0, 'auto')
    }
  }
})

watch(parsedLyrics, async (newLyrics) => {
  cancelScrollAnimation()
  isUserScrolling = false
  if (scrollTimeout) { clearTimeout(scrollTimeout); scrollTimeout = null }

  if (newLyrics && newLyrics.length > 0) {
    await nextTick()
    if (currentLyricIndex.value >= 0) {
      scrollToCenter(currentLyricIndex.value, 'auto')
    } else if (lyricsContainer.value) {
      lyricsContainer.value.scrollTop = 0
    }
  }
})

const handleRootWheel = (e) => {
  const target = e.target
  if (target && typeof target.closest === 'function' && target.closest('.lyrics-scroll')) {
    return
  }
  e.preventDefault()
}

const handleUserInteraction = () => {
  // 用户一动手立刻中止正在进行的自动滚动动画，绝不与手指打架
  cancelScrollAnimation()
  isUserScrolling = true
  if (scrollTimeout) { clearTimeout(scrollTimeout); scrollTimeout = null }
  scrollTimeout = setTimeout(() => {
    isUserScrolling = false
    if (!isSwitchingTrack && currentLyricIndex.value >= 0) {
      scrollToCenter(currentLyricIndex.value)
    }
  }, 3000)
}

const scrollToCenter = (index, behavior = 'smooth') => {
  const el = lyricRefs.value[index]
  const container = lyricsContainer.value
  if (!el || !container) return

  cancelScrollAnimation()

  // 使用视口相对坐标，跨 Chrome/Safari/Firefox/老内核 100% 精准居中
  const elRect = el.getBoundingClientRect()
  const containerRect = container.getBoundingClientRect()
  const relativeTop = elRect.top - containerRect.top + container.scrollTop
  const maxScroll = Math.max(0, container.scrollHeight - container.clientHeight)
  const scrollTarget = Math.max(
    0,
    Math.min(maxScroll, relativeTop - container.clientHeight / 2 + elRect.height / 2)
  )

  if (behavior === 'auto') {
    container.scrollTop = scrollTarget
    return
  }

  const startPosition = container.scrollTop
  const distance = scrollTarget - startPosition
  if (Math.abs(distance) < 1) return

  const duration = 520
  let startTime = null

  const animation = (currentTime) => {
    if (startTime === null) startTime = currentTime
    const timeElapsed = currentTime - startTime
    const progress = Math.min(timeElapsed / duration, 1)
    const ease = 1 - Math.pow(1 - progress, 3)

    container.scrollTop = startPosition + distance * ease

    if (progress < 1) {
      scrollRafId = requestAnimationFrame(animation)
    } else {
      scrollRafId = null
    }
  }

  scrollRafId = requestAnimationFrame(animation)
}

const getLyricStateClass = (index) => {
  const cur = currentLyricIndex.value
  if (index === cur) return 'lyric-active'
  if (cur >= 0 && Math.abs(index - cur) === 1) return 'lyric-near'
  return 'lyric-far'
}

const formatTime = (seconds) => {
  if (!seconds || isNaN(seconds)) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

const togglePlay = () => {
  if (!player.currentTrack) return
  if (sync.enabled.value) {
    sync.unlockAudio()
    player.togglePlay()
    return
  }
  player.togglePlay()
  if (player.audioElement) {
    if (player.isPlaying) {
      player.audioElement.play().catch(() => {})
    } else {
      player.audioElement.pause()
    }
  }
}

// ---------- 进度条点击 + 鼠标/触控拖拽 ----------

const calcPercentFromEvent = (e) => {
  if (!seekBarRef.value) return null
  let clientX
  if (e.touches && e.touches.length > 0) {
    clientX = e.touches[0].clientX
  } else if (e.changedTouches && e.changedTouches.length > 0) {
    clientX = e.changedTouches[0].clientX
  } else if (typeof e.clientX === 'number') {
    clientX = e.clientX
  } else {
    return null
  }
  const rect = seekBarRef.value.getBoundingClientRect()
  if (!rect.width) return null
  return Math.max(0, Math.min(100, ((clientX - rect.left) / rect.width) * 100))
}

const onSeekMove = (e) => {
  if (!isSeeking.value) return
  const pct = calcPercentFromEvent(e)
  if (pct !== null) {
    dragPercent.value = pct
  }
}

const onSeekEnd = (e) => {
  if (!isSeeking.value) return
  const pct = calcPercentFromEvent(e)
  const finalPct = pct !== null ? pct : dragPercent.value
  isSeeking.value = false
  stopSeekListeners()
  if (player.duration) {
    player.seek((finalPct / 100) * player.duration)
  }
}

const onSeekCancel = () => {
  if (!isSeeking.value) return
  isSeeking.value = false
  stopSeekListeners()
}

const stopSeekListeners = () => {
  window.removeEventListener('mousemove', onSeekMove)
  window.removeEventListener('mouseup', onSeekEnd)
  window.removeEventListener('touchmove', onSeekMove)
  window.removeEventListener('touchend', onSeekEnd)
  window.removeEventListener('touchcancel', onSeekCancel)
}

const startSeekDrag = (e) => {
  if (!player.audioElement || !player.duration) return
  const pct = calcPercentFromEvent(e)
  if (pct === null) return
  isSeeking.value = true
  dragPercent.value = pct
  stopSeekListeners()
  window.addEventListener('mousemove', onSeekMove)
  window.addEventListener('mouseup', onSeekEnd)
  window.addEventListener('touchmove', onSeekMove, { passive: true })
  window.addEventListener('touchend', onSeekEnd)
  window.addEventListener('touchcancel', onSeekCancel)
}

const prevTrack = async () => {
  if (sync.enabled.value) {
    sync.unlockAudio()
    if (player.playMode === 'single') {
      sync.restartCurrentTrack()
      return
    }
    player.prevTrack()
    return
  }
  if (player.prevTrack() && player.audioElement) {
    const targetTrack = player.currentTrack
    player.setLoadingStream(true)
    player.audioElement.pause()
    player.setCurrentTime(0)
    try {
      const url = await getStreamUrl(targetTrack, { localFirst: player.onlineLocalFirst })
      if (player.currentTrack !== targetTrack) return
      player.setOnlineSource(targetTrack?._resolvedSource || null)
      player.audioElement.src = url
      player.setCurrentTime(0)
      player.setLoadingStream(false)
      if (player.isPlaying) {
        player.audioElement.play().catch(() => {})
      } else {
        player.audioElement.pause()
      }
    } catch (error) {
      showToast('在线音源解析失败，请稍后重试')
      setTimeout(() => nextTrack(), 1500)
    } finally {
      if (player.currentTrack === targetTrack) {
        player.setLoadingStream(false)
      }
    }
  }
}

const nextTrack = async () => {
  if (sync.enabled.value) {
    sync.unlockAudio()
    if (player.playMode === 'single') {
      sync.restartCurrentTrack()
      return
    }
    await player.nextTrack()
    return
  }
  if (await player.nextTrack() && player.audioElement) {
    const targetTrack = player.currentTrack
    player.setLoadingStream(true)
    player.audioElement.pause()
    player.setCurrentTime(0)
    try {
      const url = await getStreamUrl(targetTrack, { localFirst: player.onlineLocalFirst })
      if (player.currentTrack !== targetTrack) return
      player.setOnlineSource(targetTrack?._resolvedSource || null)
      player.audioElement.src = url
      player.setCurrentTime(0)
      player.setLoadingStream(false)
      if (player.isPlaying) {
        player.audioElement.play().catch(() => {})
      } else {
        player.audioElement.pause()
      }
    } catch (error) {
      showToast('在线音源解析失败，请稍后重试')
      setTimeout(() => nextTrack(), 1500)
    } finally {
      if (player.currentTrack === targetTrack) {
        player.setLoadingStream(false)
      }
    }
  }
}

const seekToLine = (time) => {
  if (sync.enabled.value || player.audioElement) {
    if (sync.enabled.value) sync.unlockAudio()
    player.seek(time)
    isUserScrolling = false
    if (scrollTimeout) { clearTimeout(scrollTimeout); scrollTimeout = null }
  }
}

const handleTrackUpdated = (updatedTrack) => {
  if (updatedTrack) {
    if (player.currentTrack && player.currentTrack.id === updatedTrack.id) {
      player.currentTrack = { ...player.currentTrack, ...updatedTrack }
      if (player.currentTrackDetail && player.currentTrackDetail.id === updatedTrack.id) {
        player.currentTrackDetail = { ...player.currentTrackDetail, ...updatedTrack }
      }
    }
    const index = player.playlist.findIndex(t => t.id === updatedTrack.id)
    if (index !== -1) {
      player.playlist[index] = { ...player.playlist[index], ...updatedTrack }
    }
  }
  emit('trackUpdated')
}

const COVER_STYLE_LABELS = ['圆角方形', '圆形', '黑胶旋转']

const audioBadgeLabel = computed(() => {
  const t = player.currentTrack
  if (!t) return ''
  if (t.is_online) {
    const src = player.currentOnlineSource
    if (src?.source_name) {
      return src.quality ? `${src.source_name} · ${src.quality}` : src.source_name
    }
    return t.local_track_id ? '本地无损' : '在线音源'
  }
  if (t.is_bilibili) return 'Bilibili'
  const fmt = String(t.format || '').toUpperCase()
  if (!fmt) return ''
  if (['FLAC', 'WAV', 'ALAC', 'APE'].includes(fmt)) return `无损 · ${fmt}`
  return fmt
})

const onAudioBadgeClick = () => {
  const t = player.currentTrack
  if (!t) return
  if (t.is_online) {
    showSourceSwitchModal.value = true
  } else if (!t.is_bilibili) {
    showDetailModal.value = true
  }
}

const actionSheetItems = computed(() => {
  const t = player.currentTrack
  const items = []

  // 多设备同步播放快捷开关（随时随地一键启停）
  const syncSub = sync.enabled.value
    ? sync.status.value === 'connected'
      ? `已连接 · 在线 ${sync.online.value} 台设备`
      : '正在连接同步服务…'
    : '局域网多设备同步出声'
  items.push({
    id: 'sync_toggle',
    label: '多设备同步播放',
    sublabel: syncSub,
    icon: 'mdi:music-box-multiple',
    accent: 'green',
    toggle: true,
    checked: sync.enabled.value,
    keepOpen: true,
  })

  if (t?.is_online) {
    items.push({
      id: 'switch_source',
      label: '切换音源',
      icon: 'mdi:tune-variant',
      detail: player.currentOnlineSource?.source_name || '自动',
      chevron: true,
    })
  }

  if (hasToken.value && t?.is_online && !t?.local_track_id) {
    items.push({
      id: 'save_online',
      label: savingOnline.value ? '正在保存到 NAS…' : '保存到 NAS 曲库',
      icon: 'mdi:content-save-outline',
      loading: savingOnline.value,
      keepOpen: true,
    })
  }

  if (t && !t.is_online && !t.is_bilibili) {
    items.push({
      id: 'track_detail',
      label: '歌曲详情',
      icon: 'mdi:information-outline',
      chevron: true,
    })
  }

  if (hasToken.value && t && !t.is_online && !t.is_bilibili) {
    items.push({
      id: 'add_to_playlist',
      label: '添加到播放列表',
      icon: 'mdi:playlist-plus',
      chevron: true,
    })
    items.push({
      id: 'edit_track',
      label: '编辑歌曲信息',
      icon: 'mdi:pencil',
      chevron: true,
    })
  }

  items.push({
    id: 'cover_style',
    label: '切换封面样式',
    icon: 'mdi:image-filter-frames',
    detail: COVER_STYLE_LABELS[player.coverStyleMode] || '圆角方形',
    keepOpen: true,
  })

  return items
})

const handleActionSheetSelect = (item) => {
  switch (item.id) {
    case 'sync_toggle':
      sync.setEnabled(!sync.enabled.value)
      break
    case 'switch_source':
      showSourceSwitchModal.value = true
      break
    case 'save_online':
      saveCurrentOnlineTrack()
      break
    case 'track_detail':
      showDetailModal.value = true
      break
    case 'add_to_playlist':
      showAddToPlaylistModal.value = true
      break
    case 'edit_track':
      showEditModal.value = true
      break
    case 'cover_style':
      player.toggleCoverStyle()
      break
  }
}

const coverShellClass = computed(() => {
  const shape = player.coverStyleMode === 0 ? 'cover-square' : 'cover-circle'
  const breath = player.isPlaying ? 'cover-playing' : 'cover-paused'
  return `cover-shell cursor-pointer ${shape} ${breath}`
})

const coverImageClass = computed(() => {
  return player.coverStyleMode === 2 ? 'cover-spin' : ''
})

const coverSpinStyle = computed(() => {
  if (player.coverStyleMode === 2) {
    return { animationPlayState: player.isPlaying ? 'running' : 'paused' }
  }
  return {}
})
</script>

<style scoped>
.player-detail-root {
  overscroll-behavior: none;
  touch-action: none;
}

.player-detail-stack {
  --player-detail-width: min(360px, calc(100vw - 3rem));
  width: var(--player-detail-width);
  max-width: var(--player-detail-width);
  margin-left: auto;
  margin-right: auto;
}

.player-detail-cover,
.player-detail-mobile-cover {
  width: var(--player-detail-width, min(360px, calc(100vw - 3rem)));
  max-width: var(--player-detail-width, min(360px, calc(100vw - 3rem)));
  margin-left: auto;
  margin-right: auto;
}

@media (orientation: landscape) and (max-width: 767px) {
  .player-detail-stack {
    --player-detail-width: min(360px, 45vh, calc(50vw - 4rem));
  }
}

@media (min-width: 768px) {
  .player-detail-stack {
    --player-detail-width: min(360px, calc(50vw - 6rem));
  }
}

@media (orientation: landscape) and (max-height: 600px) {
  .player-detail-stack {
    --player-detail-width: 80%;
    max-width: 420px;
  }
  .player-detail-cover {
    width: min(260px, 55vh) !important;
    max-width: min(260px, 55vh) !important;
  }
}

/* 外层渐隐遮罩与内层滚动分离，兼容 Safari / Chromium 99+ */
.lyrics-mask-wrapper {
  -webkit-mask-image: linear-gradient(180deg, transparent 0%, #000 11%, #000 89%, transparent 100%);
  mask-image: linear-gradient(180deg, transparent 0%, #000 11%, #000 89%, transparent 100%);
}

.lyrics-scroll {
  -ms-overflow-style: none;
  scrollbar-width: none;
  -webkit-overflow-scrolling: touch;
  overscroll-behavior: contain;
  touch-action: pan-y;
}
.lyrics-scroll::-webkit-scrollbar {
  display: none;
}

/* 跨浏览器内核歌词高亮与缩放（纯 transform: scale，兼容 Chromium 99+ / Safari 13+ / Firefox） */
.lyric-line {
  word-break: normal;
  overflow-wrap: break-word;
  transition: transform 0.38s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.38s ease, color 0.38s ease;
  will-change: transform, opacity;
}

.lyric-main-text {
  font-size: clamp(19px, 4vw, 24px);
}
@media (orientation: landscape), (min-width: 768px) {
  .lyric-main-text {
    font-size: clamp(23px, 2.8vw, 32px);
  }
}

.lyric-sub-text {
  font-size: clamp(13px, 2.8vw, 16px);
  opacity: 0.75;
}
@media (orientation: landscape), (min-width: 768px) {
  .lyric-sub-text {
    font-size: clamp(15px, 1.8vw, 20px);
  }
}

.lyric-active {
  color: #ffffff;
  opacity: 1;
  transform: scale(1.06);
  filter: drop-shadow(0 6px 14px rgba(0, 0, 0, 0.35));
}

.lyric-near {
  color: rgba(255, 255, 255, 0.65);
  opacity: 0.65;
  transform: scale(1);
}

.lyric-far {
  color: rgba(255, 255, 255, 0.45);
  opacity: 0.38;
  transform: scale(0.98);
}

.lyric-near:hover,
.lyric-far:hover {
  opacity: 0.88;
  color: rgba(255, 255, 255, 0.92);
}

.cover-shell {
  transition:
    border-radius 0.24s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.34s cubic-bezier(0.22, 1, 0.36, 1),
    box-shadow 0.34s ease;
  will-change: transform, border-radius;
}

.cover-square {
  border-radius: 18px;
}

/* 使用 50% 而非 9999px，切回方形时第一帧即平滑变形，无延迟卡顿 */
.cover-circle {
  border-radius: 50%;
}

.cover-playing {
  transform: scale(1);
  box-shadow: 0 28px 65px rgba(0, 0, 0, 0.48), 0 8px 20px rgba(0, 0, 0, 0.28);
}

.cover-paused {
  transform: scale(0.92);
  box-shadow: 0 14px 32px rgba(0, 0, 0, 0.32);
}

.seek-thumb {
  transform: translateY(-50%) scale(0.85);
  opacity: 0;
  transition: transform 0.16s ease, opacity 0.16s ease;
}
.group:hover .seek-thumb,
.seek-thumb-dragging {
  opacity: 1;
  transform: translateY(-50%) scale(1.1);
}
.seek-thumb-dragging {
  transform: translateY(-50%) scale(1.25);
}

.fade-slow-enter-active,
.fade-slow-leave-active {
  transition: opacity 0.3s ease;
}
.fade-slow-enter-from,
.fade-slow-leave-to {
  opacity: 0;
}

@keyframes spin {
  from { transform: rotate(0deg); }
  to { transform: rotate(360deg); }
}

.cover-spin {
  animation: spin 20s linear infinite;
}
</style>
