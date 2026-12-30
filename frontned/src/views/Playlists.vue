<template>
  <div class="flex-1 overflow-y-auto px-4 sm:px-6 md:px-8 pb-8 custom-scrollbar">
    <!-- 吸顶毛玻璃大标题 + 筛选 + 新建按钮 -->
    <div class="ios-sticky-bar sticky top-0 z-20 -mx-4 sm:-mx-6 md:-mx-8 px-4 sm:px-6 md:px-8 py-3.5 mb-4 flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-baseline gap-2.5">
        <h2 class="text-[22px] sm:text-[26px] font-bold tracking-tight text-[#1d1d1f]">播放列表</h2>
        <span v-if="playlists.length > 0" class="text-xs font-medium text-[#86868b] bg-[#f2f2f7] px-2.5 py-0.5 rounded-full tabular-nums">
          {{ playlists.length }} 个
        </span>
      </div>

      <div class="flex items-center gap-2.5">
        <div class="ios-search-field w-36 sm:w-52">
          <Icon icon="mdi:magnify" class="w-4 h-4 text-[#86868b] mr-2 shrink-0" />
          <input
            v-model="filterKeyword"
            @input="handleFilter"
            type="text"
            placeholder="筛选播放列表"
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

        <button
          v-if="hasToken"
          type="button"
          @click="openCreateModal"
          class="inline-flex items-center gap-1.5 px-3.5 py-1.5 rounded-full text-[13px] font-semibold text-white bg-[#0071e3] hover:bg-[#0062cc] active:scale-95 transition cursor-pointer shadow-xs shrink-0"
        >
          <Icon icon="mdi:plus" class="w-4 h-4" />
          <span>新建播放列表</span>
        </button>
      </div>
    </div>

    <!-- 骨架屏 -->
    <div v-if="loading && playlists.length === 0" class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7 gap-4 sm:gap-5 pt-2">
      <div v-for="n in 8" :key="n">
        <div class="w-full aspect-square rounded-[14px] ios-skeleton"></div>
        <div class="h-3.5 w-3/4 rounded-md ios-skeleton mt-2.5"></div>
        <div class="h-3 w-1/2 rounded-md ios-skeleton mt-1.5"></div>
      </div>
    </div>

    <!-- 空状态 -->
    <div v-else-if="playlists.length === 0" class="flex flex-col items-center justify-center py-20 text-center">
      <div class="w-16 h-16 rounded-[18px] bg-[#f2f2f7] flex items-center justify-center text-[#86868b] mb-4">
        <Icon icon="mdi:playlist-star" class="w-8 h-8" />
      </div>
      <p class="text-[15px] font-semibold text-[#1d1d1f]">
        {{ filterKeyword ? '未找到匹配的播放列表' : '还没有播放列表' }}
      </p>
      <p class="text-[13px] text-[#86868b] mt-1 max-w-xs">
        {{ filterKeyword ? '换个关键词试试吧' : '创建你的专属播放列表（如「纯音乐」），随时把喜欢的歌曲归类收藏' }}
      </p>
      <button
        v-if="hasToken && !filterKeyword"
        type="button"
        @click="openCreateModal"
        class="mt-5 inline-flex items-center gap-1.5 px-4 py-2 rounded-full text-[13.5px] font-semibold text-white bg-[#0071e3] hover:bg-[#0062cc] active:scale-95 transition cursor-pointer shadow-xs"
      >
        <Icon icon="mdi:plus" class="w-4 h-4" />
        <span>新建第一个播放列表</span>
      </button>
    </div>

    <!-- 播放列表卡片网格 -->
    <div v-else class="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 2xl:grid-cols-7 gap-4 sm:gap-5">
      <div
        v-for="pl in playlists"
        :key="pl.id"
        class="group cursor-pointer"
        @click="openDetail(pl)"
      >
        <div class="relative aspect-square rounded-[14px] overflow-hidden shadow-[0_6px_18px_rgba(0,0,0,0.08)] group-hover:shadow-[0_14px_30px_rgba(0,0,0,0.14)] ring-1 ring-inset ring-black/[0.06] transition-all duration-300 bg-[#f2f2f7]">
          <div class="w-full h-full group-hover:scale-105 transition-transform duration-500">
            <PlaylistCover :covers="pl.covers" :cover="pl.cover" :alt="pl.name" />
          </div>

          <button
            v-if="pl.track_count > 0"
            type="button"
            @click.stop="playPlaylist(pl)"
            title="播放全部"
            class="absolute right-2.5 bottom-2.5 w-9 h-9 rounded-full bg-white/90 hover:bg-white text-[#0071e3] backdrop-blur-md flex items-center justify-center opacity-0 group-hover:opacity-100 active:scale-90 transition-all duration-200 shadow-lg cursor-pointer"
          >
            <Icon icon="mdi:play" class="w-5 h-5 ml-0.5" />
          </button>
        </div>

        <div class="mt-2.5">
          <div class="font-semibold text-[13.5px] sm:text-sm text-[#1d1d1f] group-hover:text-[#0071e3] transition-colors truncate">
            {{ pl.name }}
          </div>
          <div class="text-xs text-[#86868b] mt-0.5 truncate tabular-nums">
            {{ pl.track_count }} 首歌曲<template v-if="pl.description"> · {{ pl.description }}</template>
          </div>
        </div>
      </div>
    </div>

    <PlaylistFormModal v-model="showFormModal" @saved="handleCreated" />
    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, onMounted, onUnmounted } from 'vue'
import { useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request from '../api'
import { useTokenExists } from '../composables/useTokenExists'
import PlaylistCover from '../components/PlaylistCover.vue'
import PlaylistFormModal from '../components/PlaylistFormModal.vue'
import AppleToast from '../components/AppleToast.vue'

const emit = defineEmits(['play'])
const router = useRouter()
const hasToken = useTokenExists()

const playlists = ref([])
const loading = ref(false)
const filterKeyword = ref('')
let filterTimer = null

const showFormModal = ref(false)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

const fetchPlaylists = async () => {
  loading.value = true
  try {
    const params = {}
    if (filterKeyword.value.trim()) params.search = filterKeyword.value.trim()
    const res = await request.get('/playlists/', { params })
    playlists.value = res.data?.results || []
  } catch (err) {
    console.error('获取播放列表失败:', err)
  } finally {
    loading.value = false
  }
}

const handleFilter = () => {
  if (filterTimer) clearTimeout(filterTimer)
  filterTimer = setTimeout(() => {
    fetchPlaylists()
  }, 250)
}

const clearFilter = () => {
  filterKeyword.value = ''
  fetchPlaylists()
}

const openCreateModal = () => {
  showFormModal.value = true
}

const handleCreated = (created) => {
  if (created) {
    showToast(`已创建播放列表「${created.name}」`, 'success')
  }
  fetchPlaylists()
}

const openDetail = (pl) => {
  router.push(`/playlists/${pl.id}`)
}

const playPlaylist = async (pl) => {
  try {
    const res = await request.get(`/playlists/${pl.id}/`)
    const list = res.data?.tracks || []
    if (list.length > 0) {
      emit('play', { track: list[0], index: 0, tracks: list })
    }
  } catch (err) {
    console.error('播放列表失败:', err)
    showToast('获取播放列表歌曲失败', 'error')
  }
}

onMounted(() => {
  fetchPlaylists()
})

onUnmounted(() => {
  if (filterTimer) clearTimeout(filterTimer)
})
</script>

<style scoped>
.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.1); border-radius: 20px; }
.custom-scrollbar { scrollbar-width: thin; scrollbar-color: rgba(0, 0, 0, 0.1) transparent; }
</style>
