<template>
  <div class="flex-1 overflow-y-auto custom-scrollbar relative bg-white">
    <div v-if="loading && !playlist" class="flex items-center justify-center py-24">
      <div class="animate-spin rounded-full h-7 w-7 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
    </div>

    <div v-else-if="playlist" class="relative">
      <!-- Apple Music 模糊氛围头图 -->
      <div class="relative overflow-hidden px-4 sm:px-6 md:px-8 pt-4 pb-8">
        <div
          class="absolute inset-0 bg-cover bg-center opacity-25 pointer-events-none hero-blur-bg"
          :style="{ backgroundImage: `url(${heroBgUrl})` }"
        ></div>
        <div class="absolute inset-0 hero-fade-overlay pointer-events-none"></div>

        <div class="relative z-10 max-w-5xl mx-auto">
          <div class="mb-6">
            <button
              type="button"
              @click="goBack"
              class="inline-flex items-center gap-1 px-3 py-1.5 rounded-full bg-white/80 hover:bg-white text-[#0071e3] text-[14px] font-medium shadow-xs border border-black/[0.05] backdrop-blur-md active:scale-95 transition cursor-pointer"
            >
              <Icon icon="mdi:chevron-left" class="w-4 h-4 -ml-0.5" />
              <span>播放列表</span>
            </button>
          </div>

          <div class="flex flex-col sm:flex-row items-center sm:items-end gap-6 sm:gap-7">
            <div class="w-44 h-44 sm:w-52 sm:h-52 rounded-[18px] overflow-hidden shadow-[0_20px_44px_rgba(0,0,0,0.18)] ring-1 ring-inset ring-black/[0.08] shrink-0 bg-[#f2f2f7]">
              <PlaylistCover :covers="playlist.covers" :cover="playlist.cover" :alt="playlist.name" />
            </div>

            <div class="flex-1 min-w-0 text-center sm:text-left">
              <div class="text-xs font-semibold uppercase tracking-widest text-[#0071e3] mb-1">播放列表</div>
              <h1 class="text-2xl sm:text-3xl font-bold tracking-tight text-[#1d1d1f] leading-snug">
                {{ playlist.name }}
              </h1>
              <p v-if="playlist.description" class="text-[14px] text-[#6e6e73] mt-1.5 line-clamp-2">
                {{ playlist.description }}
              </p>
              <p class="text-[13px] text-[#86868b] mt-1.5 tabular-nums">
                {{ playlist.track_count }} 首歌曲
              </p>

              <div v-if="(playlist.tracks && playlist.tracks.length > 0) || hasToken" class="mt-5 flex items-center justify-center sm:justify-start gap-2.5 sm:gap-3">
                <template v-if="playlist.tracks && playlist.tracks.length > 0">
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
                </template>
                <button
                  v-if="hasToken"
                  type="button"
                  @click="showMoreSheet = true"
                  title="播放列表选项"
                  class="w-[42px] h-[42px] rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-95 text-[#0071e3] inline-flex items-center justify-center transition cursor-pointer shrink-0"
                >
                  <span class="more-dots"><i></i><i></i><i></i></span>
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- 曲目排序与列表区 -->
      <div class="max-w-5xl mx-auto px-4 sm:px-6 md:px-8 pb-10">
        <div v-if="playlist.tracks && playlist.tracks.length > 0">
          <div class="flex items-center justify-between mb-3 pt-1">
            <span class="text-[13px] font-medium text-[#86868b] tabular-nums">共 {{ playlist.tracks.length }} 首</span>
            <div class="ios-segmented">
              <button
                type="button"
                @click="setOrdering('added_at')"
                class="ios-segmented-item"
                :class="{ 'is-active': ordering === 'added_at' }"
              >
                最早加入
              </button>
              <button
                type="button"
                @click="setOrdering('-added_at')"
                class="ios-segmented-item"
                :class="{ 'is-active': ordering === '-added_at' }"
              >
                最近加入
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
          </div>

          <TrackList
            :tracks="playlist.tracks"
            :showAlbum="true"
            :playlistId="playlist.id"
            @play="handlePlay"
            @removed-from-playlist="handleTrackRemoved"
          />
        </div>

        <div v-else class="flex flex-col items-center justify-center py-16 text-center">
          <div class="w-14 h-14 rounded-[16px] bg-[#f2f2f7] flex items-center justify-center text-[#86868b] mb-3.5">
            <Icon icon="mdi:music-note" class="w-7 h-7" />
          </div>
          <p class="text-[15px] font-semibold text-[#1d1d1f]">播放列表还是空的</p>
          <p class="text-[13px] text-[#86868b] mt-1 max-w-xs">
            在「本地音乐」「艺人」或「专辑」中点击歌曲右侧的 ••• 菜单，即可将歌曲添加到这里
          </p>
          <router-link
            to="/"
            class="mt-4 inline-flex items-center gap-1 px-4 py-2 rounded-full bg-[#f2f2f7] hover:bg-[#e5e5ea] text-[#0071e3] text-[13.5px] font-semibold transition"
          >
            <span>去本地音乐挑歌</span>
          </router-link>
        </div>
      </div>
    </div>

    <div v-else class="text-center py-24 text-[#86868b] text-sm">
      播放列表不存在
    </div>

    <IosActionSheet
      v-model="showMoreSheet"
      :title="playlist?.name || ''"
      :subtitle="`${playlist?.track_count || 0} 首歌曲`"
      :cover="heroBgUrl"
      badge="播放列表"
      :items="playlistActionItems"
      @select="handlePlaylistAction"
    />

    <PlaylistFormModal
      v-model="showEditModal"
      :playlist="playlist"
      @saved="handlePlaylistUpdated"
    />

    <AppleConfirmModal
      v-model="showDeleteConfirm"
      title="删除播放列表"
      :message="`确定删除「${playlist?.name || ''}」吗？仅删除该列表，不会删除本地音频文件。`"
      confirm-text="删除"
      cancel-text="取消"
      @confirm="handleDeleteConfirm"
    />

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, computed, onMounted, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request from '../api'
import { usePlayerStore } from '../stores/player'
import { useTokenExists } from '../composables/useTokenExists'
import { DEFAULT_PLAYLIST_COVER } from '../utils/placeholderCover'
import PlaylistCover from '../components/PlaylistCover.vue'
import TrackList from '../components/TrackList.vue'
import IosActionSheet from '../components/IosActionSheet.vue'
import PlaylistFormModal from '../components/PlaylistFormModal.vue'
import AppleConfirmModal from '../components/AppleConfirmModal.vue'
import AppleToast from '../components/AppleToast.vue'

const emit = defineEmits(['play'])
const route = useRoute()
const router = useRouter()
const player = usePlayerStore()
const hasToken = useTokenExists()

const playlist = ref(null)
const loading = ref(true)
const ordering = ref('added_at')
const showMoreSheet = ref(false)
const showEditModal = ref(false)
const showDeleteConfirm = ref(false)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const playlistActionItems = [
  { id: 'edit', label: '编辑播放列表', icon: 'mdi:pencil', chevron: true },
  { id: 'delete', label: '删除播放列表', icon: 'mdi:trash-can', danger: true }
]

const handlePlaylistAction = (item) => {
  if (item.id === 'edit') {
    showEditModal.value = true
  } else if (item.id === 'delete') {
    showDeleteConfirm.value = true
  }
}

const heroBgUrl = computed(() => playlist.value?.cover || DEFAULT_PLAYLIST_COVER)

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

const fetchPlaylistDetail = async () => {
  loading.value = true
  try {
    const res = await request.get(`/playlists/${route.params.id}/`, {
      params: { ordering: ordering.value }
    })
    playlist.value = res.data
  } catch (err) {
    console.error('获取播放列表详情失败:', err)
    playlist.value = null
  } finally {
    loading.value = false
  }
}

const setOrdering = (next) => {
  if (ordering.value === next) return
  ordering.value = next
  fetchPlaylistDetail()
}

const goBack = () => {
  if (window.history.length > 1) {
    router.back()
  } else {
    router.push('/playlists')
  }
}

const handlePlay = ({ track, index }) => {
  if (playlist.value?.tracks) {
    emit('play', { track, index, tracks: playlist.value.tracks })
  }
}

const playAll = () => {
  if (playlist.value?.tracks?.length > 0) {
    emit('play', { track: playlist.value.tracks[0], index: 0, tracks: playlist.value.tracks })
  }
}

const shuffleAll = () => {
  const list = playlist.value?.tracks
  if (!list?.length) return
  if (player.playMode !== 'shuffle') player.playMode = 'shuffle'
  const idx = Math.floor(Math.random() * list.length)
  emit('play', { track: list[idx], index: idx, tracks: list })
}

const handlePlaylistUpdated = (updated) => {
  if (playlist.value && updated) {
    playlist.value.name = updated.name
    playlist.value.description = updated.description
    playlist.value.updated_at = updated.updated_at
  }
  showToast('播放列表已更新', 'success')
}

const handleDeleteConfirm = async () => {
  showDeleteConfirm.value = false
  if (!playlist.value?.id) return
  try {
    await request.delete(`/playlists/${playlist.value.id}/`)
    router.replace('/playlists')
  } catch (err) {
    showToast(err?.response?.data?.detail || '删除失败，请重试', 'error')
  }
}

const handleTrackRemoved = () => {
  fetchPlaylistDetail()
}

watch(
  () => route.params.id,
  (newId) => {
    if (newId) fetchPlaylistDetail()
  }
)

onMounted(() => {
  fetchPlaylistDetail()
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
  gap: 3px;
  line-height: 0;
}
.more-dots i {
  display: block;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background-color: currentColor;
}
.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.1); border-radius: 20px; }
.custom-scrollbar { scrollbar-width: thin; scrollbar-color: rgba(0, 0, 0, 0.1) transparent; }
</style>
