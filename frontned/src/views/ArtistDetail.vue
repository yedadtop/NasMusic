<template>
  <div class="flex-1 overflow-y-auto custom-scrollbar relative bg-white">
    <div v-if="loading" class="flex items-center justify-center py-24">
      <div class="animate-spin rounded-full h-7 w-7 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
    </div>

    <div v-else-if="artist" class="relative">
      <!-- Apple Music 沉浸式模糊氛围头图 -->
      <div class="relative overflow-hidden px-4 sm:px-6 md:px-8 pt-4 pb-8">
        <div
          class="absolute inset-0 bg-cover bg-center opacity-25 pointer-events-none hero-blur-bg"
          :style="{ backgroundImage: `url(${artist.cover || DEFAULT_ARTIST_COVER})` }"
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
              <span>艺人</span>
            </button>
          </div>

          <div class="flex flex-col sm:flex-row items-center sm:items-end gap-6 sm:gap-7">
            <div class="w-36 h-36 sm:w-44 sm:h-44 rounded-full overflow-hidden shadow-[0_18px_40px_rgba(0,0,0,0.16)] ring-2 ring-white bg-[#f2f2f7] shrink-0">
              <img
                :src="artist.cover || DEFAULT_ARTIST_COVER"
                @error="$event.target.src = DEFAULT_ARTIST_COVER"
                class="w-full h-full object-cover"
              >
            </div>
            <div class="flex-1 min-w-0 text-center sm:text-left">
              <div class="text-xs font-semibold uppercase tracking-widest text-[#0071e3] mb-1">艺人</div>
              <h1 class="text-2xl sm:text-4xl font-bold tracking-tight text-[#1d1d1f] truncate">
                {{ artist.name }}
              </h1>
              <p class="text-[13.5px] text-[#86868b] mt-2 tabular-nums">
                {{ artist.track_count }} 首歌曲 · {{ artist.album_count }} 张专辑
              </p>

              <div v-if="artist.tracks && artist.tracks.length > 0" class="mt-5 flex items-center justify-center sm:justify-start gap-3">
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

      <!-- 曲目列表区 -->
      <div class="max-w-5xl mx-auto px-4 sm:px-6 md:px-8 pb-10">
        <TrackList
          v-if="artist.tracks && artist.tracks.length > 0"
          :tracks="artist.tracks"
          :showAlbum="true"
          @play="handlePlay"
        />
      </div>
    </div>

    <div v-else class="text-center py-24 text-[#86868b] text-sm">
      艺人不存在
    </div>
  </div>
</template>

<script setup>
import { ref, onMounted } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request from '../api'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_ARTIST_COVER } from '../utils/placeholderCover'
import TrackList from '../components/TrackList.vue'

const emit = defineEmits(['play'])
const route = useRoute()
const router = useRouter()
const player = usePlayerStore()

const artist = ref(null)
const loading = ref(true)

const fetchArtistDetail = async () => {
  loading.value = true
  try {
    const res = await request.get(`/artists/${route.params.id}/`)
    artist.value = res.data
  } catch (error) {
    console.error('获取艺人详情失败:', error)
    artist.value = null
  } finally {
    loading.value = false
  }
}

const goBack = () => router.back()

const handlePlay = ({ track, index }) => {
  if (artist.value?.tracks) {
    emit('play', { track, index, tracks: artist.value.tracks })
  }
}

const playAll = () => {
  if (artist.value?.tracks?.length > 0) {
    emit('play', { track: artist.value.tracks[0], index: 0, tracks: artist.value.tracks })
  }
}

const shuffleAll = () => {
  const list = artist.value?.tracks
  if (!list?.length) return
  if (player.playMode !== 'shuffle') player.playMode = 'shuffle'
  const idx = Math.floor(Math.random() * list.length)
  emit('play', { track: list[idx], index: idx, tracks: list })
}

onMounted(() => {
  fetchArtistDetail()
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
