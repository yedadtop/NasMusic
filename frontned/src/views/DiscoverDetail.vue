<template>
  <div class="w-full h-full overflow-y-auto custom-scrollbar bg-white">
    <div class="max-w-5xl mx-auto px-4 sm:px-8 py-6 pb-24">
      <!-- 返回栏 -->
      <div class="flex items-center justify-between mb-6">
        <button
          @click="router.back()"
          class="inline-flex items-center gap-1.5 text-sm font-medium text-gray-600 hover:text-gray-900 transition cursor-pointer"
        >
          <Icon icon="mdi:chevron-left" class="w-5 h-5" />
          <span>返回发现</span>
        </button>
        <span class="text-xs text-gray-400">
          {{ detailType === 'album' ? '在线专辑' : '在线歌单' }}
        </span>
      </div>

      <!-- Loading -->
      <div v-if="loading" class="flex flex-col items-center justify-center py-24">
        <div class="animate-spin rounded-full h-8 w-8 border-b-2 border-blue-500 mb-3"></div>
        <span class="text-sm text-gray-500">正在加载曲目列表...</span>
      </div>

      <!-- Error -->
      <div v-else-if="errorMsg" class="text-center py-24">
        <p class="text-sm text-gray-500 mb-4">{{ errorMsg }}</p>
        <button
          @click="fetchDetail"
          class="px-4 py-2 rounded-full bg-blue-500 text-white text-sm font-medium hover:bg-blue-600 transition cursor-pointer"
        >
          重新加载
        </button>
      </div>

      <!-- 内容区 -->
      <template v-else-if="detail">
        <!-- 头部封面卡片 -->
        <div class="flex flex-col sm:flex-row items-center sm:items-end gap-5 sm:gap-7 mb-8">
          <div class="w-40 h-40 sm:w-48 sm:h-48 rounded-2xl overflow-hidden shadow-lg bg-gray-100 shrink-0">
            <img
              :src="detail.cover ? getNeteaseImageUrl(detail.cover, 400) : DEFAULT_TRACK_COVER"
              alt="cover"
              referrerpolicy="no-referrer"
              @error="$event.target.src = DEFAULT_TRACK_COVER"
              class="w-full h-full object-cover"
            />
          </div>
          <div class="flex-1 min-w-0 text-center sm:text-left">
            <h1 class="text-xl sm:text-2xl font-bold text-gray-900 tracking-tight leading-snug">
              {{ detail.name }}
            </h1>
            <div class="flex flex-wrap items-center justify-center sm:justify-start gap-2 mt-2 text-xs sm:text-sm text-gray-500">
              <span v-if="detail.artist_name">{{ detail.artist_name }}</span>
              <span v-else-if="detail.creator">创建者：{{ detail.creator }}</span>
              <span>·</span>
              <span>{{ tracks.length }} 首歌曲</span>
              <span v-if="detail.play_count">· {{ formatPlayCount(detail.play_count) }} 播放</span>
            </div>
            <p
              v-if="detail.description"
              class="text-xs sm:text-sm text-gray-400 mt-2.5 line-clamp-2 leading-relaxed"
            >
              {{ detail.description }}
            </p>
            <div class="mt-4 flex flex-wrap items-center justify-center sm:justify-start gap-3">
              <button
                @click="playAll"
                :disabled="tracks.length === 0"
                class="inline-flex items-center gap-1.5 px-5 py-2 rounded-full bg-[#0071e3] hover:bg-[#0062cc] text-white text-sm font-medium shadow-sm transition cursor-pointer disabled:opacity-40"
              >
                <Icon icon="mdi:play" class="w-4 h-4" />
                <span>播放全部</span>
              </button>
            </div>
          </div>
        </div>

        <!-- 歌曲列表 -->
        <div class="divide-y divide-gray-100">
          <div
            v-for="(track, index) in tracks"
            :key="track.id"
            @click="playTrack(track, index)"
            class="group flex items-center justify-between py-3 px-2 sm:px-3 hover:bg-gray-50 rounded-xl transition cursor-pointer"
          >
            <div class="flex items-center flex-1 min-w-0 pr-3">
              <span class="w-7 text-center text-xs text-gray-400 tabular-nums shrink-0 mr-2">
                {{ index + 1 }}
              </span>
              <div class="w-10 h-10 sm:w-11 sm:h-11 rounded-lg bg-gray-100 overflow-hidden mr-3 shrink-0">
                <img
                  :src="track.track_cover ? getNeteaseImageUrl(track.track_cover, 120) : DEFAULT_TRACK_COVER"
                  alt=""
                  loading="lazy"
                  referrerpolicy="no-referrer"
                  @error="$event.target.src = DEFAULT_TRACK_COVER"
                  class="w-full h-full object-cover"
                />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-1.5 min-w-0">
                  <span class="font-medium text-sm sm:text-[15px] text-gray-900 truncate">{{ track.title }}</span>
                  <span
                    v-if="track.local_track_id"
                    class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                    title="本地曲库已有，点击直接播放本地无损"
                  >
                    本地
                  </span>
                </div>
                <div class="text-xs text-gray-500 truncate mt-0.5">
                  {{ track.artist_name }}<template v-if="track.album_title"> · {{ track.album_title }}</template>
                </div>
              </div>
            </div>

            <div class="flex items-center gap-2 shrink-0">
              <span class="text-xs text-gray-400 tabular-nums w-10 text-right">
                {{ formatDuration(track.duration) }}
              </span>
              <button
                v-if="hasToken && !track.local_track_id"
                @click.stop="saveOnlineTrack(track)"
                :disabled="track.saving || track.saved"
                class="p-2 rounded-full transition cursor-pointer"
                :class="track.saved ? 'text-green-500 cursor-default' : 'text-gray-400 hover:text-gray-700 hover:bg-gray-200/60'"
                :title="track.saved ? '已保存到音乐库' : '保存到 NAS 曲库'"
              >
                <Icon v-if="track.saving" icon="mdi:loading" class="w-4 h-4 animate-spin" />
                <Icon v-else-if="track.saved" icon="mdi:check-circle" class="w-4 h-4" />
                <Icon v-else icon="mdi:content-save-outline" class="w-4 h-4" />
              </button>
              <span v-else-if="hasToken && track.local_track_id" class="p-2 text-green-500" title="已在本地曲库中">
                <Icon icon="mdi:check-circle" class="w-4 h-4" />
              </span>
            </div>
          </div>
        </div>
      </template>
    </div>

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, computed, watch, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request, { getNeteaseImageUrl } from '../api'
import AppleToast from '../components/AppleToast.vue'
import { useTokenExists } from '../composables/useTokenExists'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['play'])
const route = useRoute()
const router = useRouter()
const hasToken = useTokenExists()
const player = usePlayerStore()

const detailType = computed(() => (route.params.type === 'album' ? 'album' : 'playlist'))
const detailId = computed(() => route.params.id)

const loading = ref(false)
const errorMsg = ref('')
const detail = ref(null)
const tracks = ref([])

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

const fetchDetail = async () => {
  if (!detailId.value) return
  loading.value = true
  errorMsg.value = ''
  try {
    const endpoint =
      detailType.value === 'album'
        ? `/discover/album/${detailId.value}/`
        : `/discover/playlist/${detailId.value}/`
    const res = await request.get(endpoint, { timeout: 20000 })
    detail.value = res.data
    tracks.value = (res.data?.tracks || []).map((t) => ({
      ...t,
      saving: false,
      saved: !!t.local_track_id,
    }))
  } catch (err) {
    errorMsg.value = err?.response?.data?.message || '加载失败，请稍后重试'
  } finally {
    loading.value = false
  }
}

const playAll = () => {
  if (tracks.value.length === 0) return
  emit('play', { track: tracks.value[0], index: 0, tracks: tracks.value, source: 'online' })
}

const playTrack = (track, index) => {
  emit('play', { track, index, tracks: tracks.value, source: 'online' })
}

const saveOnlineTrack = async (track) => {
  if (track.saving || track.saved) return
  track.saving = true
  try {
    const res = await request.post(
      '/online/download/',
      {
        netease_id: track.netease_id,
        title: track.title,
        artist_name: track.artist_name,
        album_title: track.album_title,
        track_cover: track.track_cover,
        duration_ms: track.duration_ms || Math.round((track.duration || 0) * 1000),
      },
      { timeout: 180000 }
    )
    track.saved = true
    if (res.data?.track_id) {
      track.local_track_id = res.data.track_id
      track.local_format = res.data.format || 'mp3'
    }
    showToast(res.data?.message || '已保存到音乐库', 'success')
    player.triggerLibraryRefresh()
  } catch (err) {
    showToast(err?.response?.data?.message || '保存失败，请稍后重试', 'error')
  } finally {
    track.saving = false
  }
}

const formatDuration = (seconds) => {
  if (!seconds) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

const formatPlayCount = (n) => {
  if (!n) return '0'
  if (n >= 100000000) return `${(n / 100000000).toFixed(1)}亿`
  if (n >= 10000) return `${Math.round(n / 10000)}万`
  return String(n)
}

watch([detailType, detailId], () => {
  fetchDetail()
})

onMounted(() => {
  fetchDetail()
})
</script>
