<template>
  <div class="w-full h-full overflow-y-auto custom-scrollbar bg-white">
    <div v-if="loading" class="flex flex-col items-center justify-center py-24">
      <div class="animate-spin rounded-full h-7 w-7 border-2 border-[#0071e3]/20 border-t-[#0071e3] mb-3"></div>
      <span class="text-sm text-[#86868b]">正在加载曲目列表...</span>
    </div>

    <!-- Error -->
    <div v-else-if="errorMsg" class="text-center py-24 px-4">
      <p class="text-sm text-[#86868b] mb-4">{{ errorMsg }}</p>
      <button
        @click="fetchDetail"
        class="px-5 py-2 rounded-full bg-[#0071e3] text-white text-sm font-medium hover:bg-[#0062cc] transition cursor-pointer"
      >
        重新加载
      </button>
    </div>

    <!-- 内容区 -->
    <template v-else-if="detail">
      <!-- 封面氛围模糊 Hero 头部 -->
      <div class="relative overflow-hidden px-4 sm:px-8 pt-4 pb-8">
        <div
          class="absolute inset-0 bg-cover bg-center opacity-25 pointer-events-none hero-blur-bg"
          :style="{ backgroundImage: `url(${detail.cover ? getNeteaseImageUrl(detail.cover, 400) : DEFAULT_TRACK_COVER})` }"
        ></div>
        <div class="absolute inset-0 bg-gradient-to-b from-white/45 via-white/75 to-white pointer-events-none"></div>

        <div class="relative z-10 max-w-5xl mx-auto">
          <div class="flex items-center justify-between mb-6">
            <button
              type="button"
              @click="router.back()"
              class="inline-flex items-center gap-1 px-3 py-1.5 rounded-full bg-white/80 hover:bg-white text-[#0071e3] text-[14px] font-medium shadow-xs border border-black/[0.05] backdrop-blur-md active:scale-95 transition cursor-pointer"
            >
              <Icon icon="mdi:chevron-left" class="w-4 h-4 -ml-0.5" />
              <span>返回发现</span>
            </button>
            <span class="text-xs font-medium text-[#86868b] bg-white/70 backdrop-blur-md px-2.5 py-1 rounded-full border border-black/[0.05]">
              {{ detailType === 'album' ? '在线专辑' : '在线歌单' }}
            </span>
          </div>

          <div class="flex flex-col sm:flex-row items-center sm:items-end gap-5 sm:gap-7">
            <div class="w-44 h-44 sm:w-52 sm:h-52 rounded-[18px] overflow-hidden shadow-[0_20px_44px_rgba(0,0,0,0.18)] ring-1 ring-inset ring-black/[0.08] bg-[#f2f2f7] shrink-0">
              <img
                :src="detail.cover ? getNeteaseImageUrl(detail.cover, 400) : DEFAULT_TRACK_COVER"
                alt="cover"
                referrerpolicy="no-referrer"
                @error="$event.target.src = DEFAULT_TRACK_COVER"
                class="w-full h-full object-cover"
              />
            </div>
            <div class="flex-1 min-w-0 text-center sm:text-left">
              <h1 class="text-2xl sm:text-3xl font-bold text-[#1d1d1f] tracking-tight leading-snug">
                {{ detail.name }}
              </h1>
              <div class="flex flex-wrap items-center justify-center sm:justify-start gap-2 mt-2 text-xs sm:text-sm text-[#86868b]">
                <span v-if="detail.artist_name" class="text-[#0071e3] font-medium">{{ detail.artist_name }}</span>
                <span v-else-if="detail.creator">创建者：{{ detail.creator }}</span>
                <span>·</span>
                <span class="tabular-nums">{{ tracks.length }} 首歌曲</span>
                <span v-if="detail.play_count" class="tabular-nums">· {{ formatPlayCount(detail.play_count) }} 播放</span>
              </div>
              <p
                v-if="detail.description"
                class="text-xs sm:text-[13px] text-[#86868b] mt-2.5 line-clamp-2 leading-relaxed"
              >
                {{ detail.description }}
              </p>
              <div class="mt-5 flex items-center justify-center sm:justify-start gap-3">
                <button
                  type="button"
                  @click="playAll"
                  :disabled="tracks.length === 0"
                  class="flex-1 sm:flex-none sm:min-w-[136px] inline-flex items-center justify-center gap-1.5 px-5 py-2.5 rounded-[12px] bg-[#0071e3] hover:bg-[#0062cc] active:scale-[0.98] text-white text-[14px] font-semibold shadow-sm transition cursor-pointer disabled:opacity-40"
                >
                  <Icon icon="mdi:play" class="w-5 h-5" />
                  <span>播放全部</span>
                </button>
                <button
                  type="button"
                  @click="shuffleAll"
                  :disabled="tracks.length === 0"
                  class="flex-1 sm:flex-none sm:min-w-[136px] inline-flex items-center justify-center gap-1.5 px-5 py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.98] text-[#0071e3] text-[14px] font-semibold transition cursor-pointer disabled:opacity-40"
                >
                  <Icon icon="mdi:shuffle-variant" class="w-4 h-4" />
                  <span>随机播放</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 歌曲列表 -->
      <div class="max-w-5xl mx-auto px-4 sm:px-8 pb-20 space-y-0.5">
        <div
          v-for="(track, index) in tracks"
          :key="track.id"
          @click="playTrack(track, index)"
          class="group flex items-center justify-between py-2.5 px-2.5 rounded-[13px] transition cursor-pointer"
          :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.07]' : 'hover:bg-[#f5f5f7]'"
        >
          <div class="flex items-center flex-1 min-w-0 pr-3">
            <span
              class="w-7 text-center text-xs tabular-nums shrink-0 mr-2 flex items-center justify-center"
              :class="isPlayingTrack(track) ? 'text-[#0071e3]' : 'text-[#86868b]'"
            >
              <PlayingBars v-if="isPlayingTrack(track)" :playing="player.isPlaying" size="sm" />
              <template v-else>{{ String(index + 1).padStart(2, '0') }}</template>
            </span>
            <div class="w-10 h-10 sm:w-11 sm:h-11 rounded-[9px] bg-[#f2f2f7] overflow-hidden mr-3 shrink-0 ring-1 ring-inset ring-black/[0.06]">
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
                <span class="font-medium text-sm sm:text-[15px] truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                <span
                  v-if="track.local_track_id"
                  class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                  title="本地曲库已有，点击直接播放本地无损"
                >
                  本地
                </span>
              </div>
              <div class="text-xs text-[#86868b] truncate mt-0.5">
                {{ track.artist_name }}<template v-if="track.album_title"> · {{ track.album_title }}</template>
              </div>
            </div>
          </div>

          <div class="flex items-center gap-1.5 shrink-0">
            <span class="text-xs text-[#86868b] tabular-nums w-10 text-right">
              {{ formatDuration(track.duration) }}
            </span>
            <button
              type="button"
              @click.stop="openTrackMenu(track)"
              class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
              title="更多操作"
            >
              <span class="more-dots"><i></i><i></i><i></i></span>
            </button>
          </div>
        </div>
      </div>
    </template>

    <IosActionSheet
      v-model="showActionSheet"
      :title="activeMenuTrack?.title || ''"
      :subtitle="activeMenuTrack?.artist_name || ''"
      :cover="activeMenuTrack?.track_cover ? getNeteaseImageUrl(activeMenuTrack.track_cover, 120) : DEFAULT_TRACK_COVER"
      :items="actionSheetItems"
      @select="handleActionSheetSelect"
    />

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, computed, watch, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request, { getNeteaseImageUrl } from '../api'
import AppleToast from '../components/AppleToast.vue'
import PlayingBars from '../components/PlayingBars.vue'
import IosActionSheet from '../components/IosActionSheet.vue'
import { useTokenExists } from '../composables/useTokenExists'
import { usePlayerStore } from '../stores/player'
import { trackFingerprint } from '../utils/streamUrl'
import { directDownloadTrack } from '../utils/directDownload'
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

const showActionSheet = ref(false)
const activeMenuTrack = ref(null)
const downloadingDirect = ref(false)

const actionSheetItems = computed(() => {
  const t = activeMenuTrack.value
  if (!t) return []
  const items = []
  if (hasToken.value) {
    const alreadyLocal = !!(t.local_track_id || t.saved)
    items.push({
      id: 'save_nas',
      label: t.saving ? '正在保存到 NAS…' : alreadyLocal ? '已在 NAS 曲库中' : '保存到 NAS 曲库',
      sublabel: alreadyLocal ? '本地已有无损副本' : '自动匹配高清封面与歌词并入库',
      icon: alreadyLocal ? 'mdi:check-circle' : 'mdi:content-save-outline',
      accent: alreadyLocal ? 'green' : undefined,
      loading: !!t.saving,
      disabled: alreadyLocal,
      keepOpen: true,
    })
  }
  items.push({
    id: 'direct_download',
    label: downloadingDirect.value ? '正在封装封面与歌词…' : '直接下载',
    sublabel: '自动内嵌封面与歌词，直接保存到本机',
    icon: 'mdi:cloud-download',
    loading: downloadingDirect.value,
    keepOpen: false,
  })
  return items
})

const openTrackMenu = (track) => {
  activeMenuTrack.value = track
  showActionSheet.value = true
}

const handleActionSheetSelect = async (item) => {
  const track = activeMenuTrack.value
  if (!track) return
  if (item.id === 'save_nas') {
    await saveOnlineTrack(track)
  } else if (item.id === 'direct_download') {
    if (downloadingDirect.value) return
    downloadingDirect.value = true
    if (!track.local_track_id) {
      showToast(`正在为「${track.title}」封装封面与歌词，请稍候…`, 'info')
    }
    try {
      const msg = await directDownloadTrack(track, 'online')
      showToast(msg, 'success')
    } catch (err) {
      showToast(err?.message || '下载失败，请稍后重试', 'error')
    } finally {
      downloadingDirect.value = false
    }
  }
}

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

const isPlayingTrack = (track) => {
  if (!player.currentTrack || !track) return false
  return trackFingerprint(player.currentTrack) === trackFingerprint(track)
}

const playAll = () => {
  if (tracks.value.length === 0) return
  emit('play', { track: tracks.value[0], index: 0, tracks: tracks.value, source: 'online' })
}

const shuffleAll = () => {
  if (tracks.value.length === 0) return
  if (player.playMode !== 'shuffle') player.playMode = 'shuffle'
  const idx = Math.floor(Math.random() * tracks.value.length)
  emit('play', { track: tracks.value[idx], index: idx, tracks: tracks.value, source: 'online' })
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

<style scoped>
.hero-blur-bg {
  filter: blur(55px);
  transform: scale(1.25);
}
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
