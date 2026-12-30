<template>
  <div class="flex-1 overflow-y-auto custom-scrollbar relative bg-white">
    <div v-if="loading" class="flex items-center justify-center py-24">
      <div class="animate-spin rounded-full h-7 w-7 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
    </div>

    <div v-else-if="album" class="relative">
      <!-- Apple Music 专辑封面模糊氛围头图 -->
      <div class="relative overflow-hidden px-4 sm:px-6 md:px-8 pt-4 pb-8">
        <div
          class="absolute inset-0 bg-cover bg-center opacity-25 pointer-events-none hero-blur-bg"
          :style="{ backgroundImage: `url(${getCoverUrl()})` }"
        ></div>
        <div class="absolute inset-0 bg-gradient-to-b from-white/45 via-white/75 to-white pointer-events-none"></div>

        <div class="relative z-10 max-w-5xl mx-auto">
          <div class="mb-6">
            <button
              type="button"
              @click="goBack"
              class="inline-flex items-center gap-1 px-3 py-1.5 rounded-full bg-white/80 hover:bg-white text-[#0071e3] text-[14px] font-medium shadow-xs border border-black/[0.05] backdrop-blur-md active:scale-95 transition cursor-pointer"
            >
              <Icon icon="mdi:chevron-left" class="w-4 h-4 -ml-0.5" />
              <span>专辑</span>
            </button>
          </div>

          <div class="flex flex-col sm:flex-row items-center sm:items-end gap-6 sm:gap-7">
            <div class="w-44 h-44 sm:w-52 sm:h-52 rounded-[18px] overflow-hidden shadow-[0_20px_44px_rgba(0,0,0,0.18)] ring-1 ring-inset ring-black/[0.08] shrink-0 bg-[#f2f2f7]">
              <img :src="getCoverUrl()" @error="$event.target.src = DEFAULT_ALBUM_COVER" class="w-full h-full object-cover">
            </div>
            <div class="flex-1 min-w-0 text-center sm:text-left">
              <div class="text-xs font-semibold uppercase tracking-widest text-[#0071e3] mb-1">专辑</div>
              <h1 class="text-2xl sm:text-3xl font-bold tracking-tight text-[#1d1d1f] leading-snug">
                {{ album.title }}
              </h1>
              <p class="text-[15px] font-medium text-[#0071e3] mt-1.5">{{ album.artist_name }}</p>
              <p class="text-[13px] text-[#86868b] mt-1 tabular-nums">{{ album.track_count }} 首歌曲</p>

              <div v-if="album.tracks && album.tracks.length > 0" class="mt-5 flex items-center justify-center sm:justify-start gap-3">
                <button
                  type="button"
                  @click="playAll"
                  class="flex-1 sm:flex-none sm:min-w-[136px] inline-flex items-center justify-center gap-1.5 px-5 py-2.5 rounded-[12px] bg-[#0071e3] hover:bg-[#0062cc] active:scale-[0.98] text-white text-[14px] font-semibold shadow-sm transition cursor-pointer"
                >
                  <Icon icon="mdi:play" class="w-5 h-5" />
                  <span>播放全部</span>
                </button>
                <button
                  type="button"
                  @click="shuffleAll"
                  class="flex-1 sm:flex-none sm:min-w-[136px] inline-flex items-center justify-center gap-1.5 px-5 py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.98] text-[#0071e3] text-[14px] font-semibold transition cursor-pointer"
                >
                  <Icon icon="mdi:shuffle-variant" class="w-4 h-4" />
                  <span>随机播放</span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 专辑曲目列表（带等宽序号） -->
      <div class="max-w-5xl mx-auto px-4 sm:px-6 md:px-8 pb-10">
        <TrackList
          v-if="album.tracks && album.tracks.length > 0"
          :tracks="album.tracks"
          :showAlbum="false"
          :showIndex="true"
          @play="handlePlay"
        />
      </div>
    </div>

    <div v-else class="text-center py-24 text-[#86868b] text-sm">
      专辑不存在
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request from '../api'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_ALBUM_COVER } from '../utils/placeholderCover'
import TrackList from '../components/TrackList.vue'

const emit = defineEmits(['play'])
const route = useRoute()
const router = useRouter()
const player = usePlayerStore()

const album = ref(null)
const loading = ref(true)

const fetchAlbumDetail = async () => {
  loading.value = true
  try {
    const res = await request.get(`/albums/${route.params.id}/`)
    album.value = res.data
  } catch (error) {
    console.error('获取专辑详情失败:', error)
    album.value = null
  } finally {
    loading.value = false
  }
}

const goBack = () => router.back()

const handlePlay = ({ track, index }) => {
  if (album.value?.tracks) {
    emit('play', { track, index, tracks: album.value.tracks })
  }
}

const playAll = () => {
  if (album.value?.tracks?.length > 0) {
    emit('play', { track: album.value.tracks[0], index: 0, tracks: album.value.tracks })
  }
}

const shuffleAll = () => {
  const list = album.value?.tracks
  if (!list?.length) return
  if (player.playMode !== 'shuffle') player.playMode = 'shuffle'
  const idx = Math.floor(Math.random() * list.length)
  emit('play', { track: list[idx], index: idx, tracks: list })
}

const getCoverUrl = () => album.value?.cover || DEFAULT_ALBUM_COVER

onMounted(() => {
  fetchAlbumDetail()
})
</script>

<style scoped>
.hero-blur-bg {
  filter: blur(55px);
  transform: scale(1.25);
}
.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.1); border-radius: 20px; }
.custom-scrollbar { scrollbar-width: thin; scrollbar-color: rgba(0, 0, 0, 0.1) transparent; }
</style>
