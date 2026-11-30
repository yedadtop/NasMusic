<template>
  <div class="flex-1 overflow-y-auto px-4 sm:px-6 md:px-8 pb-4 custom-scrollbar">
    <div class="flex items-center justify-between gap-3 py-4">
      <div class="flex items-center gap-2.5">
        <h2 class="text-xl font-bold text-gray-900">艺人</h2>
        <span v-if="totalCount > 0" class="text-xs text-gray-400 font-medium tabular-nums">{{ totalCount }} 位</span>
      </div>
      <input
        v-model="filterKeyword"
        @input="handleFilter"
        type="text"
        placeholder="筛选艺人..."
        class="w-36 sm:w-52 px-3 py-1.5 text-sm bg-gray-100 rounded-full outline-none focus:bg-gray-200/70 transition text-gray-800 placeholder-gray-400"
      />
    </div>

    <div v-if="loading && artists.length === 0" class="flex items-center justify-center py-20">
      <div class="animate-spin rounded-full h-8 w-8 border-b-2 border-gray-900"></div>
    </div>

    <div v-else-if="artists.length === 0" class="text-center py-20 text-gray-400">
      {{ filterKeyword ? '未找到匹配的艺人' : '暂无艺人' }}
    </div>

    <div v-else class="grid grid-cols-3 sm:grid-cols-4 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7 gap-5 sm:gap-6">
      <div
        v-for="artist in artists"
        :key="artist.id"
        class="group cursor-pointer"
        @click="selectArtist(artist)"
      >
        <div class="relative aspect-square rounded-full overflow-hidden shadow-md group-hover:shadow-xl transition-all duration-300 bg-gray-100">
          <img
            :src="getAvatarUrl(artist)"
            :alt="artist.name"
            loading="lazy"
            @error="$event.target.src = DEFAULT_ARTIST_COVER"
            class="w-full h-full object-cover group-hover:scale-105 transition-transform duration-500 lazy-image"
            @load="onImageLoad"
          >
          <div class="absolute inset-0 bg-black/0 group-hover:bg-black/25 transition-colors duration-300 rounded-full"></div>
          <div class="absolute inset-0 flex items-center justify-center">
            <button
              @click.stop="playArtist(artist)"
              title="播放该艺人全部歌曲"
              class="w-12 h-12 sm:w-14 sm:h-14 rounded-full bg-[#0071e3]/95 hover:bg-[#0071e3] flex items-center justify-center opacity-0 group-hover:opacity-100 transition-all duration-200 shadow-lg cursor-pointer"
            >
              <svg class="w-6 h-6 sm:w-7 sm:h-7 text-white ml-0.5" fill="currentColor" viewBox="0 0 24 24">
                <path d="M8 5v14l11-7z"/>
              </svg>
            </button>
          </div>
        </div>
        <div class="mt-2.5 text-center">
          <div class="font-semibold text-sm text-gray-900 group-hover:text-[#0071e3] transition-colors truncate">{{ artist.name }}</div>
          <div class="text-xs text-gray-500 mt-0.5 tabular-nums">{{ artist.track_count }} 首歌曲</div>
        </div>
      </div>
    </div>

    <div ref="sentinel" class="h-10" v-if="hasMore"></div>

    <div v-if="loading && artists.length > 0" class="flex items-center justify-center py-4">
      <div class="animate-spin rounded-full h-6 w-6 border-b-2 border-gray-900 dark:border-white"></div>
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted, onUnmounted, nextTick, watch } from 'vue'
import { useRouter } from 'vue-router'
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
  if (artist.cover) {
    return artist.cover
  }
  return DEFAULT_ARTIST_COVER
}

const onImageLoad = (event) => {
  event.target.classList.add('loaded')
}

onMounted(() => {
  fetchArtists()
  nextTick(setupObserver)
})

watch(sentinel, (newVal) => {
  if (newVal) {
    setupObserver()
  }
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
.lazy-image { opacity: 0; transition: opacity 0.4s ease-in-out; }
.lazy-image.loaded { opacity: 1; }
</style>
