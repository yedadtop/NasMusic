<template>
  <div class="flex-1 overflow-y-auto px-4 sm:px-6 md:px-8 pb-8 custom-scrollbar">
    <!-- 吸顶毛玻璃大标题 + iOS 搜索框 -->
    <div class="ios-sticky-bar sticky top-0 z-20 -mx-4 sm:-mx-6 md:-mx-8 px-4 sm:px-6 md:px-8 py-3.5 mb-4 flex items-center justify-between gap-3">
      <div class="flex items-baseline gap-2.5">
        <h2 class="text-[22px] sm:text-[26px] font-bold tracking-tight text-[#1d1d1f]">艺人</h2>
        <span v-if="totalCount > 0" class="text-xs font-medium text-[#86868b] bg-[#f2f2f7] px-2.5 py-0.5 rounded-full tabular-nums">
          {{ totalCount }} 位
        </span>
      </div>
      <div class="ios-search-field w-40 sm:w-56">
        <Icon icon="mdi:magnify" class="w-4 h-4 text-[#86868b] mr-2 shrink-0" />
        <input
          v-model="filterKeyword"
          @input="handleFilter"
          type="text"
          placeholder="筛选艺人"
          class="bg-transparent outline-none flex-1 min-w-0 text-[13.5px] text-[#1d1d1f] placeholder-[#86868b]"
        />
        <button
          v-if="filterKeyword"
          type="button"
          @click="clearFilter"
          class="text-[#86868b] hover:text-[#1d1d1f] ml-1 cursor-pointer shrink-0"
        >
          <Icon icon="mdi:close-circle" class="w-4 h-4" />
        </button>
      </div>
    </div>

    <div v-if="loading && artists.length === 0" class="grid grid-cols-3 sm:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7 gap-5 sm:gap-6 pt-2">
      <div v-for="n in 12" :key="n" class="flex flex-col items-center">
        <div class="w-full aspect-square rounded-full ios-skeleton"></div>
        <div class="h-3.5 w-2/3 rounded-md ios-skeleton mt-3"></div>
        <div class="h-3 w-1/3 rounded-md ios-skeleton mt-1.5"></div>
      </div>
    </div>

    <div v-else-if="artists.length === 0" class="text-center py-20 text-[#86868b] text-sm">
      {{ filterKeyword ? '未找到匹配的艺人' : '暂无艺人' }}
    </div>

    <div v-else class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7 gap-5 sm:gap-6">
      <div
        v-for="artist in artists"
        :key="artist.id"
        class="group cursor-pointer"
        @click="selectArtist(artist)"
      >
        <div class="relative aspect-square rounded-full overflow-hidden shadow-[0_6px_20px_rgba(0,0,0,0.08)] group-hover:shadow-[0_12px_30px_rgba(0,0,0,0.14)] ring-1 ring-inset ring-black/[0.06] transition-all duration-300 bg-[#f2f2f7]">
          <img
            :src="getAvatarUrl(artist)"
            :alt="artist.name"
            loading="lazy"
            @error="$event.target.src = DEFAULT_ARTIST_COVER"
            class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-500 lazy-image"
            @load="onImageLoad"
          >
          <!-- 右下角克制毛玻璃播放按钮（不遮挡人脸） -->
          <button
            type="button"
            @click.stop="playArtist(artist)"
            title="播放该艺人全部歌曲"
            class="absolute right-2.5 bottom-2.5 w-9 h-9 rounded-full bg-white/90 hover:bg-white text-[#0071e3] backdrop-blur-md flex items-center justify-center opacity-0 group-hover:opacity-100 active:scale-90 transition-all duration-200 shadow-lg cursor-pointer"
          >
            <Icon icon="mdi:play" class="w-5 h-5 ml-0.5" />
          </button>
        </div>
        <div class="mt-2.5 text-center px-1">
          <div class="font-semibold text-[13.5px] sm:text-sm text-[#1d1d1f] group-hover:text-[#0071e3] transition-colors truncate">
            {{ artist.name }}
          </div>
          <div class="text-xs text-[#86868b] mt-0.5 tabular-nums">{{ artist.track_count }} 首歌曲</div>
        </div>
      </div>
    </div>

    <div ref="sentinel" class="h-10" v-if="hasMore"></div>

    <div v-if="loading && artists.length > 0" class="flex items-center justify-center py-6">
      <div class="animate-spin rounded-full h-6 w-6 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted, onUnmounted, nextTick, watch } from 'vue'
import { useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request from '../api'
import { DEFAULT_ARTIST_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['play'])
const router = useRouter()

const artists = ref([])
const loading = ref(false)
const page = ref(1)
const size = ref(21)
const totalCount = ref(0)
const hasMore = ref(false)
const filterKeyword = ref('')
let filterTimer = null
const sentinel = ref(null)
let observer = null

const fetchArtists = async () => {
  if (loading.value) return
  loading.value = true
  try {
    const params = { page: page.value, size: size.value }
    if (filterKeyword.value.trim()) params.search = filterKeyword.value.trim()
    const res = await request.get('/artists/', { params })
    const results = res.data.results || []
    if (page.value > 1) {
      artists.value = [...artists.value, ...results]
    } else {
      artists.value = results
    }
    totalCount.value = res.data.count || 0
    hasMore.value = !!res.data.next
  } catch (error) {
    console.error('获取艺人列表失败:', error)
  } finally {
    loading.value = false
  }
}

const handleFilter = () => {
  if (filterTimer) clearTimeout(filterTimer)
  filterTimer = setTimeout(() => {
    page.value = 1
    fetchArtists()
  }, 250)
}

const clearFilter = () => {
  filterKeyword.value = ''
  page.value = 1
  fetchArtists()
}

const playArtist = async (artist) => {
  if (Array.isArray(artist.tracks) && artist.tracks.length > 0) {
    emit('play', { track: artist.tracks[0], index: 0, tracks: artist.tracks })
    return
  }
  try {
    const res = await request.get(`/artists/${artist.id}/`)
    const list = res.data?.tracks || []
    if (list.length > 0) emit('play', { track: list[0], index: 0, tracks: list })
  } catch {}
}

const selectArtist = (artist) => {
  router.push(`/artists/${artist.id}`)
}

const loadMore = () => {
  if (!hasMore.value || loading.value) return
  page.value++
  fetchArtists()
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

const getAvatarUrl = (artist) => {
  return artist.cover || DEFAULT_ARTIST_COVER
}

const onImageLoad = (event) => {
  event.target.classList.add('loaded')
}

onMounted(() => {
  fetchArtists()
  nextTick(setupObserver)
})

watch(sentinel, (newVal) => {
  if (newVal) setupObserver()
})

onUnmounted(() => {
  if (observer) {
    observer.disconnect()
    observer = null
  }
})
</script>

<style scoped>
.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.1); border-radius: 20px; }
.custom-scrollbar { scrollbar-width: thin; scrollbar-color: rgba(0, 0, 0, 0.1) transparent; }
.lazy-image { opacity: 0; transition: opacity 0.35s ease-in-out; }
.lazy-image.loaded { opacity: 1; }
</style>
