<template>
  <div class="space-y-0.5">
    <div
      v-for="(track, index) in tracks"
      :key="track.id"
      :data-track-id="track.id"
      class="group flex items-center justify-between py-2.5 px-2.5 rounded-[13px] transition-colors cursor-pointer"
      :class="isCurrent(track) ? 'bg-[#0071e3]/[0.07]' : 'hover:bg-[#f5f5f7]'"
      @click="$emit('play', { track, index })"
    >
      <div class="flex items-center flex-1 min-w-0">
        <!-- 专辑详情模式：用精致等宽序号替代重复的专辑小封面 -->
        <div
          v-if="showIndex"
          class="w-8 mr-2 flex items-center justify-center shrink-0 text-[13px] tabular-nums"
          :class="isCurrent(track) ? 'text-[#0071e3]' : 'text-[#86868b]'"
        >
          <PlayingBars v-if="isCurrent(track)" :playing="player.isPlaying" size="sm" />
          <span v-else>{{ String(index + 1).padStart(2, '0') }}</span>
        </div>

        <!-- 常规列表模式：带播放波形遮罩的小封面 -->
        <div
          v-else
          class="relative w-10 h-10 sm:w-11 sm:h-11 bg-[#f2f2f7] rounded-[10px] mr-3 sm:mr-3.5 shrink-0 overflow-hidden ring-1 ring-inset ring-black/[0.06]"
        >
          <img
            :src="track.track_cover || DEFAULT_TRACK_COVER"
            alt="cover"
            loading="lazy"
            @error="$event.target.src = DEFAULT_TRACK_COVER"
            class="w-full h-full object-cover"
          >
          <div
            v-if="isCurrent(track)"
            class="absolute inset-0 bg-black/40 flex items-center justify-center text-white"
          >
            <PlayingBars :playing="player.isPlaying" size="sm" />
          </div>
        </div>

        <div class="flex flex-col truncate min-w-0 pr-2">
          <span
            class="font-medium text-[14.5px] sm:text-[15px] truncate leading-snug"
            :class="isCurrent(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'"
          >
            {{ track.title }}
          </span>
          <span class="text-[12.5px] text-[#86868b] truncate mt-0.5">{{ track.artist_name }}</span>
        </div>
      </div>

      <div v-if="showAlbum" class="hidden sm:block w-24 md:w-1/4 text-[13px] text-[#86868b] truncate mx-2">
        {{ track.album_title || '未知专辑' }}
      </div>
      <div class="hidden lg:flex w-16 justify-center">
        <span
          v-if="track.format"
          class="uppercase tracking-wider tabular-nums"
          :class="isLossless(track.format)
            ? 'px-1.5 py-[1px] rounded-[4px] text-[10px] font-medium text-[#6e6e73] border border-black/[0.14]'
            : 'text-[10px] font-medium text-[#a1a1a6]'"
        >
          {{ track.format }}
        </span>
      </div>
      <div class="w-14 sm:w-16 text-[13px] text-[#86868b] text-right pr-2 tabular-nums">
        {{ formatDuration(track.duration) }}
      </div>

      <button
        type="button"
        class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
        @click.stop="openMore(track)"
        title="更多操作"
      >
        <span class="more-dots"><i></i><i></i><i></i></span>
      </button>
    </div>

    <IosActionSheet
      v-model="showActionSheet"
      :title="activeTrack?.title || ''"
      :subtitle="activeTrack?.artist_name || ''"
      :cover="activeTrack?.track_cover || DEFAULT_TRACK_COVER"
      :badge="activeTrack?.format ? String(activeTrack.format).toUpperCase() : ''"
      :items="actionItems"
      @select="handleAction"
    />

    <TrackDetailModal v-model="showDetailModal" :track="activeTrack" />
    <EditTrackModal v-model="showEditModal" :track="activeTrack" @success="handleEditSuccess" />
    <AddToPlaylistModal v-model="showAddToPlaylistModal" :track="activeTrack" />
    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, computed } from 'vue'
import request, { STREAM_BASE_URL } from '../api'
import { usePlayerStore } from '../stores/player'
import { useTokenExists } from '../composables/useTokenExists'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'
import PlayingBars from './PlayingBars.vue'
import IosActionSheet from './IosActionSheet.vue'
import TrackDetailModal from './TrackDetailModal.vue'
import EditTrackModal from './EditTrackModal.vue'
import AddToPlaylistModal from './AddToPlaylistModal.vue'
import AppleToast from './AppleToast.vue'

const props = defineProps({
  tracks: {
    type: Array,
    required: true
  },
  showAlbum: {
    type: Boolean,
    default: true
  },
  showIndex: {
    type: Boolean,
    default: false
  },
  playlistId: {
    type: [Number, String],
    default: null
  }
})

const emit = defineEmits(['play', 'removed-from-playlist'])

const player = usePlayerStore()
const hasToken = useTokenExists()

const showActionSheet = ref(false)
const showDetailModal = ref(false)
const showEditModal = ref(false)
const showAddToPlaylistModal = ref(false)
const activeTrack = ref(null)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const isCurrent = (track) => player.currentTrack?.id === track.id

const isLossless = (fmt) => {
  return ['FLAC', 'WAV', 'ALAC', 'APE'].includes(String(fmt || '').toUpperCase())
}

const actionItems = computed(() => {
  const items = [
    { id: 'detail', label: '歌曲详情', icon: 'mdi:information-outline', chevron: true },
    { id: 'download', label: '下载到本地', icon: 'mdi:cloud-download' },
  ]
  if (hasToken.value) {
    items.push({ id: 'add-to-playlist', label: '添加到播放列表', icon: 'mdi:playlist-plus', chevron: true })
    items.push({ id: 'edit', label: '编辑歌曲信息', icon: 'mdi:pencil', chevron: true })
    if (props.playlistId) {
      items.push({ id: 'remove-from-playlist', label: '从此播放列表移除', icon: 'mdi:playlist-remove', danger: true })
    }
  }
  return items
})

const openMore = (track) => {
  activeTrack.value = track
  showActionSheet.value = true
}

const handleAction = async (item) => {
  const track = activeTrack.value
  if (!track) return
  if (item.id === 'detail') {
    showDetailModal.value = true
  } else if (item.id === 'download') {
    const a = document.createElement('a')
    a.href = `${STREAM_BASE_URL}/stream/${track.id}/download/`
    document.body.appendChild(a)
    a.click()
    document.body.removeChild(a)
    toastMessage.value = `正在下载「${track.title}」`
    toastType.value = 'success'
    toastVisible.value = true
  } else if (item.id === 'add-to-playlist') {
    showAddToPlaylistModal.value = true
  } else if (item.id === 'edit') {
    showEditModal.value = true
  } else if (item.id === 'remove-from-playlist' && props.playlistId) {
    try {
      await request.delete(`/playlists/${props.playlistId}/tracks/${track.id}/`)
      toastMessage.value = `已将「${track.title}」移出播放列表`
      toastType.value = 'success'
      toastVisible.value = true
      emit('removed-from-playlist', track)
    } catch (err) {
      toastMessage.value = err?.response?.data?.detail || '移除失败，请重试'
      toastType.value = 'error'
      toastVisible.value = true
    }
  }
}

const handleEditSuccess = (updated) => {
  if (!updated) return
  const target = props.tracks.find((t) => t.id === updated.id)
  if (target) Object.assign(target, updated)
}

const formatDuration = (seconds) => {
  if (!seconds) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}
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
