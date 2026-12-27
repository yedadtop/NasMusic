<template>
  <div class="flex-1 overflow-y-auto px-4 sm:px-6 md:px-8 pt-3 pb-6 custom-scrollbar">
    <!-- 顶部轻量汇总与快捷操作栏 -->
    <div v-if="totalCount > 0 || !loading" class="flex flex-wrap items-center justify-between gap-2 pb-3 mb-2 border-b border-gray-100">
      <div class="flex items-center gap-2.5">
        <h2 class="text-lg sm:text-xl font-bold text-gray-900">本地音乐</h2>
        <span class="text-xs text-gray-400 font-medium tabular-nums">{{ totalCount }} 首</span>
      </div>
      <div class="flex items-center gap-2">
        <button
          @click="toggleOrdering"
          class="flex items-center gap-1 px-3 py-1.5 rounded-full text-xs font-medium text-gray-600 bg-gray-100 hover:bg-gray-200 transition cursor-pointer"
          title="切换排序方式"
        >
          <span>{{ ordering === '-added_at' ? '最近添加' : '按歌名' }}</span>
        </button>
        <button
          v-if="tracks.length > 0"
          @click="shufflePlayAll"
          class="flex items-center gap-1 px-3.5 py-1.5 rounded-full text-xs font-medium text-white bg-[#0071e3] hover:bg-[#0062cc] transition cursor-pointer shadow-sm"
        >
          <span>随机播放</span>
        </button>
      </div>
    </div>

    <div 
      v-for="(track, index) in tracks" 
      :key="track.id" 
      :data-track-id="track.id"
      class="group flex items-center justify-between py-2.5 px-2 hover:bg-gray-50 rounded-xl transition cursor-pointer border-b border-gray-50"
      :class="{ '!bg-blue-50': highlightedTrackId === track.id }"
      @click="playTrack(track, index)"
    >
      <div class="flex items-center flex-1 min-w-0">
        <div class="w-10 h-10 sm:w-12 sm:h-12 bg-gray-100 rounded-lg mr-3 sm:mr-4 shrink-0 overflow-hidden shadow-xs">
          <img :src="track.track_cover || DEFAULT_TRACK_COVER" alt="cover" loading="lazy" @error="$event.target.src = DEFAULT_TRACK_COVER" class="w-full h-full object-cover">
        </div>
        <div class="flex flex-col truncate min-w-0">
          <span class="font-medium text-sm sm:text-base truncate" :class="highlightedTrackId === track.id ? 'text-blue-600' : 'text-gray-900'">{{ track.title }}</span>
          <span class="text-xs text-gray-500 truncate mt-0.5">{{ track.artist_name }}</span>
        </div>
      </div>
      <div class="hidden sm:block landscape:block w-24 md:w-1/4 text-sm text-gray-500 truncate mx-2">{{ track.album_title || '未知专辑' }}</div>
      <div class="hidden md:block landscape:block w-1/6 text-sm text-gray-400 truncate tabular-nums">{{ formatDate(track.added_at) }}</div>
      <div class="hidden lg:flex landscape:flex w-20 justify-center">
        <span class="px-2 py-0.5 rounded-full text-[11px] font-semibold uppercase tracking-wide bg-gray-100 text-gray-500">
          {{ track.format || '-' }}
        </span>
      </div>
      <div class="w-16 sm:w-20 text-sm text-gray-400 text-right pr-2 sm:pr-4 tabular-nums">{{ formatDuration(track.duration) }}</div>
      <div class="relative">
        <button 
          class="w-8 h-8 flex items-center justify-center text-gray-400 hover:text-black transition"
          @click.stop="showMoreMenu(track, $event)"
        >
          <span class="more-dots"><i></i><i></i><i></i></span>
        </button>
        <div
          v-if="showingMoreMenu === track.id"
          class="absolute right-0 w-44 bg-white rounded-xl shadow-xl border border-gray-100 z-20 py-1"
          :class="index >= tracks.length - 2 && tracks.length > 3 ? 'bottom-full mb-1' : 'top-full mt-1'"
        >
          <button
            class="w-full text-left px-4 py-2 text-sm hover:bg-gray-100 transition"
            @click.stop="openTrackDetail(track)"
          >
            详情
          </button>
          <button
            class="w-full text-left px-4 py-2 text-sm hover:bg-gray-100 transition"
            @click.stop="downloadTrack(track)"
          >
            下载
          </button>
          <button
            v-if="hasToken"
            class="w-full text-left px-4 py-2 text-sm hover:bg-gray-100 transition"
            @click.stop="handleEdit(track)"
          >
            编辑
          </button>
          <button
            v-if="hasToken"
            class="w-full text-left px-4 py-2 text-sm text-red-600 hover:bg-gray-100 transition"
            @click.stop="openDeleteConfirm(track)"
          >
            删除
          </button>
        </div>
      </div>
    </div>
    
    <div v-if="tracks.length === 0 && !loading" class="text-center py-20 text-gray-400">
      {{ searchKeyword ? '未找到匹配的歌曲' : '暂无歌曲，请先在设置中扫描音乐库' }}
    </div>

    <div v-if="loading" class="flex items-center justify-center py-20">
      <div class="animate-spin rounded-full h-8 w-8 border-b-2 border-blue-500"></div>
    </div>

    <div ref="sentinel" class="h-10"></div>

    <EditTrackModal 
      v-model="showEditModal" 
      :track="currentTrack" 
      @success="handleEditSuccess"
    />

    <TrackDetailModal
      v-model="showDetailModal"
      :track="detailTrack"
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
import { ref, computed, onMounted, onUnmounted, watch, nextTick } from 'vue' // 新增 onUnmounted
import request, { STREAM_BASE_URL } from '../api'
import { useTokenExists } from '../composables/useTokenExists'
import EditTrackModal from '../components/EditTrackModal.vue'
import TrackDetailModal from '../components/TrackDetailModal.vue'
import AppleConfirmModal from '../components/AppleConfirmModal.vue'
import AppleToast from '../components/AppleToast.vue'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['play'])
const player = usePlayerStore()
const hasToken = useTokenExists()

const tracks = ref([])
const loading = ref(false)
const page = ref(1)
const size = ref(50)
const ordering = ref('-added_at')
const highlightedTrackId = ref(null)

watch(() => player.currentTrack?.id, (newId) => {
  highlightedTrackId.value = newId
}, { immediate: true })

const totalCount = ref(0)
const searchKeyword = ref('')
const allLoaded = ref(false)
const sentinel = ref(null)
const showingMoreMenu = ref(null)
const showEditModal = ref(false)
const showDetailModal = ref(false)
const detailTrack = ref(null)
const currentTrack = ref(null)

const openTrackDetail = (track) => {
  detailTrack.value = track
  showDetailModal.value = true
  showingMoreMenu.value = null
}
const showConfirmModal = ref(false)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')
let observer = null

// 新增：用于存放重试的定时器
let retryTimer = null
let clickHandler = null

const totalPages = computed(() => Math.ceil(totalCount.value / size.value))

const fetchTracks = async () => {
  if (retryTimer) {
    clearTimeout(retryTimer)
    retryTimer = null
  }

  if (loading.value) return
  
  if (page.value === 1) {
    tracks.value = []
  }
  
  loading.value = true
  try {
    const params = {
      page: page.value,
      size: size.value,
      ordering: ordering.value
    }
    if (searchKeyword.value) {
      params.search = searchKeyword.value
    }
    const res = await request.get('/tracks/', { params })
    const results = res.data.results || []
    
    if (page.value > 1) {
      tracks.value = [...tracks.value, ...results]
    } else {
      tracks.value = results
    }
    
    totalCount.value = res.data.count || 0
    if (results.length < size.value || !res.data.next) {
      allLoaded.value = true
    }
  } catch (error) {
    console.error('获取歌曲列表失败:', error)
    if (page.value === 1) {
      tracks.value = []
      totalCount.value = 0
      
      // page为1时，后端不通则每1秒重试一次
      retryTimer = setTimeout(() => {
        fetchTracks()
      }, 2000)
    } else {
      // 核心修复：如果是加载更多时（page > 1）遇到 502，必须把页码退回去
      page.value--
      // 为了防止无限循环报错，临时设为 allLoaded，阻止继续触发滚动请求
      allLoaded.value = true 
      showToast('网络连接异常，请稍后再试', 'error')
    }
  } finally {
    loading.value = false
  }
}

const changePage = (newPage) => {
  page.value = newPage
  fetchTracks()
}

const loadMore = () => {
  // 核心修复：增加 tracks.value.length > 0 判断
  // 只有在已经成功拿到第一页数据的情况下，滚动到底部才允许加载下一页
  if (!allLoaded.value && !loading.value && tracks.value.length > 0) {
    page.value++
    fetchTracks()
  }
}

const playTrack = (track, index) => {
  if (player.currentTrack?.id === track.id) return
  emit('play', { track, index, tracks: tracks.value })
}

const toggleOrdering = () => {
  ordering.value = ordering.value === '-added_at' ? 'title' : '-added_at'
  page.value = 1
  allLoaded.value = false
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

const setupObserver = () => {
  if (observer) {
    observer.disconnect()
    observer = null
  }
  if (!sentinel.value) return
  observer = new IntersectionObserver((entries) => {
    if (entries[0].isIntersecting) {
      loadMore()
    }
  }, { threshold: 0.1 })
  observer.observe(sentinel.value)
}

watch(loading, (isLoading) => {
  if (!isLoading) {
    nextTick(setupObserver)
  }
})

onMounted(() => {
  fetchTracks()
  clickHandler = () => {
    showingMoreMenu.value = null
  }
  document.addEventListener('click', clickHandler)
})

onUnmounted(() => {
  if (retryTimer) {
    clearTimeout(retryTimer)
  }
  if (observer) {
    observer.disconnect()
    observer = null
  }
  if (clickHandler) {
    document.removeEventListener('click', clickHandler)
    clickHandler = null
  }
})

const showMoreMenu = (track, event) => {
  event.stopPropagation()
  showingMoreMenu.value = showingMoreMenu.value === track.id ? null : track.id
}

const handleEdit = (track) => {
  showingMoreMenu.value = null
  currentTrack.value = track
  showEditModal.value = true
}

// 下载歌曲文件到本地设备（后端返回 Content-Disposition: attachment，浏览器自动下载）
const downloadTrack = (track) => {
  showingMoreMenu.value = null
  const a = document.createElement('a')
  a.href = `${STREAM_BASE_URL}/stream/${track.id}/download/`
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  showToast(`正在下载「${track.title}」`, 'success')
}

const trackToDelete = ref(null)

const openDeleteConfirm = (track) => {
  showingMoreMenu.value = null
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

const scrollToCurrentTrack = async () => {
  if (!player.currentTrack) return
  await nextTick()
  const trackElement = document.querySelector(`[data-track-id="${player.currentTrack.id}"]`)
  if (trackElement) {
    trackElement.scrollIntoView({ behavior: 'smooth', block: 'center' })
    trackElement.classList.add('bg-blue-50')
    setTimeout(() => {
      trackElement.classList.remove('bg-blue-50')
    }, 1500)
  }
}

defineExpose({ fetchTracks, searchKeyword, scrollToCurrentTrack, tracks, allLoaded, page, loadMore })
</script>

<style scoped>
/* 更多操作按钮的三个点：用 CSS 绘制，避免依赖字体字形宽度
   （原先用 "•••" 字符，在 Android 平板上字体字宽偏大，间距被拉开） */
.more-dots {
  display: flex;
  align-items: center;
  gap: 2px;
  line-height: 0;
}
.more-dots i {
  display: block;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background-color: currentColor;
}

.custom-scrollbar::-webkit-scrollbar {
  width: 6px;
}
.custom-scrollbar::-webkit-scrollbar-track {
  background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
  background-color: rgba(0, 0, 0, 0.1);
  border-radius: 20px;
}
.custom-scrollbar {
  scrollbar-width: thin;
  scrollbar-color: rgba(0, 0, 0, 0.1) transparent;
}
</style>
