<template>
  <div ref="rootRef" class="flex-1 px-4 sm:px-6 md:px-8 pb-8">
    <!-- 吸顶毛玻璃 iOS 大标题与快捷控制栏 -->
    <div
      v-if="totalCount > 0 || !loading"
      class="ios-sticky-bar sticky top-0 z-20 -mx-4 sm:-mx-6 md:-mx-8 px-4 sm:px-6 md:px-8 py-3.5 mb-2 flex flex-wrap items-center justify-between gap-3"
    >
      <div class="flex items-baseline gap-2.5">
        <h2 class="text-[22px] sm:text-[26px] font-bold tracking-tight text-[#1d1d1f]">本地音乐</h2>
        <span class="text-xs font-medium text-[#86868b] bg-[#f2f2f7] px-2.5 py-0.5 rounded-full tabular-nums">
          {{ totalCount }} 首
        </span>
      </div>
      <div class="flex items-center gap-2.5">
        <div class="ios-segmented">
          <button
            type="button"
            @click="setOrdering('-added_at')"
            class="ios-segmented-item"
            :class="{ 'is-active': ordering === '-added_at' }"
          >
            最近添加
          </button>
          <button
            type="button"
            @click="setOrdering('title')"
            class="ios-segmented-item"
            :class="{ 'is-active': ordering === 'title' }"
          >
            按歌名
          </button>
        </div>
        <button
          v-if="tracks.length > 0"
          type="button"
          @click="shufflePlayAll"
          class="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-[13px] font-semibold text-white bg-[#0071e3] hover:bg-[#0062cc] active:scale-95 transition cursor-pointer shadow-xs"
        >
          <Icon icon="mdi:shuffle-variant" class="w-4 h-4" />
          <span>随机播放</span>
        </button>
      </div>
    </div>

    <!-- 骨架屏加载态 -->
    <div v-if="loading && tracks.length === 0" class="space-y-1.5 pt-2">
      <div v-for="n in 8" :key="n" class="flex items-center justify-between py-2.5 px-2">
        <div class="flex items-center flex-1 min-w-0">
          <div class="w-11 h-11 rounded-[10px] ios-skeleton mr-3.5 shrink-0"></div>
          <div class="space-y-2 flex-1 max-w-xs">
            <div class="h-3.5 w-2/3 rounded-md ios-skeleton"></div>
            <div class="h-3 w-1/3 rounded-md ios-skeleton"></div>
          </div>
        </div>
        <div class="w-10 h-3 rounded-md ios-skeleton"></div>
      </div>
    </div>

    <!-- 虚拟滚动曲目列表（固定每行 64px，无论曲库规模始终只渲染可视区附近 ~30 行） -->
    <div
      v-else-if="tracks.length > 0"
      ref="listContainerRef"
      class="relative w-full"
      :style="{ height: `${totalHeight}px` }"
    >
      <div
        class="absolute top-0 left-0 right-0 will-change-transform"
        :style="{ transform: `translate3d(0, ${offsetY}px, 0)` }"
      >
        <div
          v-for="item in visibleItems"
          :key="item.track.id"
          :data-track-id="item.track.id"
          class="h-[64px] pb-[2px] box-border"
        >
          <div
            class="group h-full flex items-center justify-between px-2.5 rounded-[13px] transition-colors cursor-pointer"
            :class="rowHighlightClass(item.track.id)"
            @click="playTrack(item.track, item.index)"
          >
            <div class="flex items-center flex-1 min-w-0">
              <div class="relative w-11 h-11 sm:w-12 sm:h-12 bg-[#f2f2f7] rounded-[10px] mr-3 sm:mr-3.5 shrink-0 overflow-hidden ring-1 ring-inset ring-black/[0.06]">
                <img
                  :src="item.track.track_cover || DEFAULT_TRACK_COVER"
                  alt="cover"
                  loading="lazy"
                  @error="$event.target.src = DEFAULT_TRACK_COVER"
                  class="w-full h-full object-cover"
                >
                <div
                  v-if="highlightedTrackId === item.track.id"
                  class="absolute inset-0 bg-black/40 flex items-center justify-center text-white"
                >
                  <PlayingBars :playing="player.isPlaying" size="md" />
                </div>
              </div>
              <div class="flex flex-col truncate min-w-0 pr-2">
                <span
                  class="font-medium text-[14.5px] sm:text-[15px] truncate leading-snug"
                  :class="highlightedTrackId === item.track.id ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'"
                >
                  {{ item.track.title }}
                </span>
                <span class="text-[12.5px] text-[#86868b] truncate mt-0.5">{{ item.track.artist_name }}</span>
              </div>
            </div>
            <div class="hidden sm:block landscape:block w-24 md:w-1/4 text-[13px] text-[#86868b] truncate mx-2">
              {{ item.track.album_title || '未知专辑' }}
            </div>
            <div class="hidden md:block landscape:block w-1/6 text-[12.5px] text-[#86868b] truncate tabular-nums">
              {{ formatDate(item.track.added_at) }}
            </div>
            <div class="hidden lg:flex landscape:flex w-20 justify-center">
              <span
                class="uppercase tracking-wider tabular-nums"
                :class="isLossless(item.track.format)
                  ? 'px-1.5 py-[1px] rounded-[4px] text-[10px] font-medium text-[#6e6e73] border border-black/[0.14]'
                  : 'text-[10px] font-medium text-[#a1a1a6]'"
              >
                {{ item.track.format || '-' }}
              </span>
            </div>
            <div class="w-14 sm:w-16 text-[13px] text-[#86868b] text-right pr-2 tabular-nums">
              {{ formatDuration(item.track.duration) }}
            </div>
            <button
              type="button"
              class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
              @click.stop="openMoreSheet(item.track)"
              title="更多操作"
            >
              <span class="more-dots"><i></i><i></i><i></i></span>
            </button>
          </div>
        </div>
      </div>
    </div>

    <div v-else-if="!loading" class="text-center py-20 text-[#86868b] text-sm">
      {{ searchKeyword ? '未找到匹配的歌曲' : '暂无歌曲，请先在设置中扫描音乐库' }}
    </div>

    <!-- 超大曲库（>1000首）后台补载剩余分片时的轻量提示 -->
    <div v-if="loading && tracks.length > 0" class="flex items-center justify-center py-6">
      <div class="animate-spin rounded-full h-5 w-5 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
    </div>

    <!-- iOS 统一操作弹窗 -->
    <IosActionSheet
      v-model="showActionSheet"
      :title="activeMenuTrack?.title || ''"
      :subtitle="activeMenuTrack?.artist_name || ''"
      :cover="activeMenuTrack?.track_cover || DEFAULT_TRACK_COVER"
      :badge="activeMenuTrack?.format ? String(activeMenuTrack.format).toUpperCase() : ''"
      :items="trackActionItems"
      @select="handleTrackAction"
    />

    <EditTrackModal
      v-model="showEditModal"
      :track="currentTrack"
      @success="handleEditSuccess"
    />

    <TrackDetailModal
      v-model="showDetailModal"
      :track="detailTrack"
    />

    <AddToPlaylistModal
      v-model="showAddToPlaylistModal"
      :track="playlistTargetTrack"
    />

    <AppleConfirmModal
      v-model="showConfirmModal"
      title="删除确认"
      message="可在设置页面的回收站找回删除的歌曲!"
      confirm-text="删除"
      cancel-text="取消"
      @confirm="handleDeleteConfirm"
    />

    <AppleToast
      v-model="toastVisible"
      :message="toastMessage"
      :type="toastType"
    />
  </div>
</template>

<script setup>
import { ref, computed, onMounted, onUnmounted, watch, nextTick } from 'vue'
import { Icon } from '@iconify/vue'
import request, { STREAM_BASE_URL } from '../api'
import { useTokenExists } from '../composables/useTokenExists'
import EditTrackModal from '../components/EditTrackModal.vue'
import TrackDetailModal from '../components/TrackDetailModal.vue'
import AddToPlaylistModal from '../components/AddToPlaylistModal.vue'
import IosActionSheet from '../components/IosActionSheet.vue'
import PlayingBars from '../components/PlayingBars.vue'
import AppleConfirmModal from '../components/AppleConfirmModal.vue'
import AppleToast from '../components/AppleToast.vue'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['play'])
const player = usePlayerStore()
const hasToken = useTokenExists()

// ===== 虚拟滚动参数 =====
const ROW_HEIGHT = 64
const OVERSCAN = 10
const FETCH_CHUNK_SIZE = 1000

const rootRef = ref(null)
const listContainerRef = ref(null)
const scrollTop = ref(0)
const viewportHeight = ref(window.innerHeight)
const listOffsetTop = ref(0)
let scrollContainerEl = null
let scrollRafId = null
let resizeObserver = null

const tracks = ref([])
const loading = ref(false)
const page = ref(1)
const ordering = ref('-added_at')
const highlightedTrackId = ref(null)
const flashTrackId = ref(null)
let flashTimer = null

watch(() => player.currentTrack, (track) => {
  if (!track || track.is_bilibili) {
    highlightedTrackId.value = null
  } else if (track.is_online) {
    highlightedTrackId.value = track.local_track_id || null
  } else {
    highlightedTrackId.value = track.id ?? null
  }
}, { immediate: true })

const totalCount = ref(0)
const searchKeyword = ref('')
const allLoaded = ref(false)
const showActionSheet = ref(false)
const activeMenuTrack = ref(null)
const showEditModal = ref(false)
const showDetailModal = ref(false)
const showAddToPlaylistModal = ref(false)
const detailTrack = ref(null)
const currentTrack = ref(null)
const playlistTargetTrack = ref(null)

// ===== 虚拟列表计算 =====
const totalHeight = computed(() => tracks.value.length * ROW_HEIGHT)

const startIndex = computed(() => {
  const relScroll = Math.max(0, scrollTop.value - listOffsetTop.value)
  const raw = Math.floor(relScroll / ROW_HEIGHT) - OVERSCAN
  return Math.max(0, raw)
})

const endIndex = computed(() => {
  const relScroll = Math.max(0, scrollTop.value - listOffsetTop.value)
  const visibleCount = Math.ceil(viewportHeight.value / ROW_HEIGHT)
  const raw = Math.floor(relScroll / ROW_HEIGHT) + visibleCount + OVERSCAN
  return Math.min(tracks.value.length, raw)
})

const offsetY = computed(() => startIndex.value * ROW_HEIGHT)

const visibleItems = computed(() => {
  const list = tracks.value
  const start = startIndex.value
  const end = endIndex.value
  const out = []
  for (let i = start; i < end; i++) {
    out.push({ track: list[i], index: i })
  }
  return out
})

const rowHighlightClass = (trackId) => {
  if (flashTrackId.value === trackId) return 'bg-[#0071e3]/15'
  if (highlightedTrackId.value === trackId) return 'bg-[#0071e3]/[0.07]'
  return 'hover:bg-[#f5f5f7]'
}

const resolveScrollContainer = () => {
  if (scrollContainerEl && scrollContainerEl.isConnected) return scrollContainerEl
  const parent = rootRef.value?.parentElement
  scrollContainerEl = parent || document.documentElement
  return scrollContainerEl
}

const measureMetrics = () => {
  const sc = resolveScrollContainer()
  if (!sc) return
  viewportHeight.value = sc.clientHeight || window.innerHeight
  scrollTop.value = sc.scrollTop || 0
  if (listContainerRef.value) {
    const scRect = sc.getBoundingClientRect()
    const listRect = listContainerRef.value.getBoundingClientRect()
    listOffsetTop.value = Math.max(0, listRect.top - scRect.top + sc.scrollTop)
  }
}

const onContainerScroll = () => {
  if (scrollRafId !== null) return
  scrollRafId = requestAnimationFrame(() => {
    scrollRafId = null
    const sc = resolveScrollContainer()
    if (sc) {
      scrollTop.value = sc.scrollTop
    }
  })
}

const isLossless = (fmt) => {
  return ['FLAC', 'WAV', 'ALAC', 'APE'].includes(String(fmt || '').toUpperCase())
}

const trackActionItems = computed(() => {
  const items = [
    { id: 'detail', label: '歌曲详情', icon: 'mdi:information-outline', chevron: true },
    { id: 'download', label: '下载到本地', icon: 'mdi:cloud-download' },
  ]
  if (hasToken.value) {
    items.push({ id: 'add-to-playlist', label: '添加到播放列表', icon: 'mdi:playlist-plus', chevron: true })
    items.push({ id: 'edit', label: '编辑歌曲信息', icon: 'mdi:pencil', chevron: true })
    items.push({ id: 'delete', label: '删除歌曲', icon: 'mdi:trash-can', danger: true })
  }
  return items
})

const openMoreSheet = (track) => {
  activeMenuTrack.value = track
  showActionSheet.value = true
}

const handleTrackAction = (item) => {
  const track = activeMenuTrack.value
  if (!track) return
  if (item.id === 'detail') {
    detailTrack.value = track
    showDetailModal.value = true
  } else if (item.id === 'download') {
    downloadTrack(track)
  } else if (item.id === 'add-to-playlist') {
    playlistTargetTrack.value = track
    showAddToPlaylistModal.value = true
  } else if (item.id === 'edit') {
    currentTrack.value = track
    showEditModal.value = true
  } else if (item.id === 'delete') {
    openDeleteConfirm(track)
  }
}

const showConfirmModal = ref(false)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')
let retryTimer = null
let activeFetchPromise = null
let fetchSeq = 0

/**
 * 全量拉取轻量歌曲列表（单次最大 1000 首；超 1000 首自动续拉剩余分片），
 * 配合虚拟滚动实现毫秒级定位、真全库随机播放与 60fps 丝滑滚动。
 */
const fetchTracks = async () => {
  if (retryTimer) {
    clearTimeout(retryTimer)
    retryTimer = null
  }

  const mySeq = ++fetchSeq
  page.value = 1
  allLoaded.value = false
  loading.value = true

  const task = (async () => {
    try {
      let curPage = 1
      let collected = []
      let hasNext = true

      while (hasNext && mySeq === fetchSeq) {
        const params = {
          page: curPage,
          size: FETCH_CHUNK_SIZE,
          ordering: ordering.value
        }
        if (searchKeyword.value) {
          params.search = searchKeyword.value
        }

        const res = await request.get('/tracks/', { params })
        if (mySeq !== fetchSeq) return

        const results = res.data.results || []
        totalCount.value = res.data.count || 0
        collected = curPage === 1 ? results : [...collected, ...results]
        tracks.value = collected

        if (curPage === 1) {
          await nextTick()
          measureMetrics()
        }

        hasNext = Boolean(res.data.next) && results.length === FETCH_CHUNK_SIZE
        curPage++
        page.value = curPage
      }

      if (mySeq === fetchSeq) {
        allLoaded.value = true
        await nextTick()
        measureMetrics()
      }
    } catch (error) {
      if (mySeq !== fetchSeq) return
      console.error('获取歌曲列表失败:', error)
      if (tracks.value.length === 0) {
        totalCount.value = 0
        retryTimer = setTimeout(() => {
          fetchTracks()
        }, 2000)
      } else {
        allLoaded.value = true
        showToast('网络连接异常，请稍后再试', 'error')
      }
    } finally {
      if (mySeq === fetchSeq) {
        loading.value = false
        if (activeFetchPromise === task) {
          activeFetchPromise = null
        }
      }
    }
  })()

  activeFetchPromise = task
  return task
}

// 兼容 App.vue / player.ts 的 loadMore 协议（全量拉取模式下仅等待进行中的拉取完成）
const loadMore = async () => {
  if (activeFetchPromise) {
    await activeFetchPromise
  }
}

const playTrack = (track, index) => {
  if (player.currentTrack?.id === track.id) return
  emit('play', { track, index, tracks: tracks.value })
}

const setOrdering = (nextOrdering) => {
  if (ordering.value === nextOrdering) return
  ordering.value = nextOrdering
  const sc = resolveScrollContainer()
  if (sc) sc.scrollTop = 0
  scrollTop.value = 0
  fetchTracks()
}

const shufflePlayAll = () => {
  if (tracks.value.length === 0) return
  const randomIdx = Math.floor(Math.random() * tracks.value.length)
  if (player.playMode !== 'shuffle') {
    player.playMode = 'shuffle'
  }
  emit('play', { track: tracks.value[randomIdx], index: randomIdx, tracks: tracks.value })
}

const formatDuration = (seconds) => {
  if (!seconds) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

const formatDate = (dateStr) => {
  if (!dateStr) return ''
  return dateStr.split('T')[0]
}

onMounted(() => {
  const sc = resolveScrollContainer()
  if (sc) {
    sc.addEventListener('scroll', onContainerScroll, { passive: true })
    if (typeof ResizeObserver !== 'undefined') {
      resizeObserver = new ResizeObserver(() => measureMetrics())
      resizeObserver.observe(sc)
    }
  }
  window.addEventListener('resize', measureMetrics)
  measureMetrics()
  fetchTracks()
})

onUnmounted(() => {
  if (retryTimer) clearTimeout(retryTimer)
  if (flashTimer) clearTimeout(flashTimer)
  if (scrollRafId !== null) cancelAnimationFrame(scrollRafId)
  if (scrollContainerEl) {
    scrollContainerEl.removeEventListener('scroll', onContainerScroll)
  }
  if (resizeObserver) {
    resizeObserver.disconnect()
    resizeObserver = null
  }
  window.removeEventListener('resize', measureMetrics)
})

const downloadTrack = (track) => {
  const a = document.createElement('a')
  a.href = `${STREAM_BASE_URL}/stream/${track.id}/download/`
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  showToast(`正在下载「${track.title}」`, 'success')
}

const trackToDelete = ref(null)

const openDeleteConfirm = (track) => {
  trackToDelete.value = track
  showConfirmModal.value = true
}

const handleDeleteConfirm = async () => {
  showConfirmModal.value = false
  if (!trackToDelete.value) return

  const deletedTrack = trackToDelete.value
  const deletedIndex = tracks.value.findIndex(t => t.id === deletedTrack.id)

  if (deletedIndex !== -1) {
    tracks.value.splice(deletedIndex, 1)
    totalCount.value = Math.max(0, totalCount.value - 1)
  }

  if (player.currentTrack && player.currentTrack.id === deletedTrack.id) {
    player.stop()
  }

  try {
    await request.delete(`/tracks/${deletedTrack.id}/`)
    showToast('删除成功', 'success')
  } catch (error) {
    console.error('删除失败:', error)
    if (deletedIndex !== -1) {
      tracks.value.splice(deletedIndex, 0, deletedTrack)
      totalCount.value++
    }
    showToast('删除失败，请重试', 'error')
  }
}

const showToast = (message, type = 'success') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

const handleEditSuccess = (updatedTrack) => {
  if (updatedTrack) {
    const index = tracks.value.findIndex(t => t.id === updatedTrack.id)
    if (index !== -1) {
      tracks.value[index] = { ...tracks.value[index], ...updatedTrack }
    }
    if (player.currentTrack && player.currentTrack.id === updatedTrack.id) {
      player.currentTrack = { ...player.currentTrack, ...updatedTrack }
      if (player.currentTrackDetail && player.currentTrackDetail.id === updatedTrack.id) {
        player.currentTrackDetail = { ...player.currentTrackDetail, ...updatedTrack }
      }
    }
  }
}

const scrollToCurrentTrack = async (explicitTrackId = null) => {
  const cur = player.currentTrack
  const targetId =
    explicitTrackId ??
    (cur?.is_online ? cur.local_track_id : !cur?.is_bilibili ? cur?.id : null)
  if (!targetId) return false

  if (activeFetchPromise) {
    await activeFetchPromise
  }

  // 若当前处于搜索过滤态且结果里不含该歌曲，先恢复完整曲库列表
  if (searchKeyword.value && !tracks.value.some((t) => t.id === targetId)) {
    searchKeyword.value = ''
    await fetchTracks()
  }

  const idx = tracks.value.findIndex((t) => t.id === targetId)
  if (idx === -1) return false

  await nextTick()
  measureMetrics()

  const sc = resolveScrollContainer()
  if (sc) {
    const targetScrollTop = Math.max(
      0,
      listOffsetTop.value + idx * ROW_HEIGHT - Math.max(0, (sc.clientHeight - ROW_HEIGHT) / 2)
    )
    sc.scrollTo({ top: targetScrollTop, behavior: 'smooth' })
    scrollTop.value = targetScrollTop
  }

  flashTrackId.value = targetId
  if (flashTimer) clearTimeout(flashTimer)
  flashTimer = setTimeout(() => {
    flashTrackId.value = null
  }, 1600)

  return true
}

defineExpose({ fetchTracks, searchKeyword, scrollToCurrentTrack, tracks, allLoaded, page, loadMore })
</script>

<style scoped>
.more-dots {
  display: flex;
  align-items: center;
  gap: 2.5px;
  line-height: 0;
}
.more-dots i {
  display: block;
  width: 3.5px;
  height: 3.5px;
  border-radius: 50%;
  background-color: currentColor;
}
</style>
