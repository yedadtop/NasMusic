<template>
  <Teleport to="body">
    <div v-if="modelValue" class="ios-modal-overlay" @click.self="close">
      <div class="ios-modal-card">
        <!-- 顶部歌曲概览 -->
        <div class="flex items-center gap-3.5 mb-4">
          <div class="w-14 h-14 rounded-[12px] bg-gray-100 overflow-hidden shadow-sm shrink-0">
            <img
              :src="displayCover"
              alt="cover"
              @error="$event.target.src = DEFAULT_TRACK_COVER"
              class="w-full h-full object-cover"
            />
          </div>
          <div class="min-w-0 flex-1">
            <h3 class="text-[16px] font-semibold text-[#1d1d1f] truncate leading-snug">
              {{ detail?.title || track?.title || '未知歌曲' }}
            </h3>
            <p class="text-[13px] text-[#6e6e73] truncate mt-0.5">
              {{ artistsText }}
            </p>
          </div>
        </div>

        <!-- 加载状态 -->
        <div v-if="loading" class="flex items-center justify-center py-10">
          <div class="animate-spin rounded-full h-6 w-6 border-b-2 border-blue-500"></div>
          <span class="ml-2.5 text-[13px] text-[#6e6e73]">读取音频详情...</span>
        </div>

        <!-- iOS 分组详情列表 -->
        <div
          v-else
          class="bg-[#f5f5f7] rounded-[14px] px-4 py-1 divide-y divide-gray-200/70 max-h-[56vh] overflow-y-auto"
        >
          <div class="detail-row">
            <span class="detail-label">专辑</span>
            <span class="detail-value">{{ detail?.album_title || track?.album_title || '未知专辑' }}</span>
          </div>
          <div class="detail-row">
            <span class="detail-label">格式</span>
            <span class="detail-value uppercase font-semibold">{{ detail?.format || track?.format || '-' }}</span>
          </div>
          <div class="detail-row" v-if="detail?.file_size != null">
            <span class="detail-label">文件大小</span>
            <span class="detail-value tabular-nums">{{ formatFileSize(detail.file_size) }}</span>
          </div>
          <div class="detail-row">
            <span class="detail-label">时长</span>
            <span class="detail-value tabular-nums">{{ formatDuration(detail?.duration ?? track?.duration) }}</span>
          </div>
          <div class="detail-row" v-if="detail?.bitrate">
            <span class="detail-label">码率</span>
            <span class="detail-value tabular-nums">{{ detail.bitrate }} kbps</span>
          </div>
          <div class="detail-row" v-if="detail?.sample_rate">
            <span class="detail-label">采样率</span>
            <span class="detail-value tabular-nums">{{ formatSampleRate(detail.sample_rate) }}</span>
          </div>
          <div class="detail-row" v-if="detail?.bit_depth || detail?.channels">
            <span class="detail-label">音频规格</span>
            <span class="detail-value tabular-nums">{{ audioSpecText }}</span>
          </div>
          <div class="detail-row">
            <span class="detail-label">歌词</span>
            <span class="detail-value">{{ lyricsStatusText }}</span>
          </div>
          <div class="detail-row" v-if="detail?.added_at || track?.added_at">
            <span class="detail-label">添加时间</span>
            <span class="detail-value tabular-nums">{{ formatDateTime(detail?.added_at || track?.added_at) }}</span>
          </div>
          <div class="py-2.5" v-if="detail?.file_path">
            <div class="text-[12px] text-[#6e6e73] mb-1">文件路径</div>
            <div class="text-[12px] text-[#1d1d1f] font-mono break-all leading-relaxed bg-white/80 rounded-[8px] px-2.5 py-1.5 border border-gray-200/60">
              {{ detail.file_path }}
            </div>
          </div>
        </div>

        <button
          @click="close"
          class="mt-4 w-full py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.99] text-[#0071e3] text-[15px] font-semibold transition cursor-pointer"
        >
          完成
        </button>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { ref, computed, watch } from 'vue'
import request from '../api'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const props = defineProps({
  modelValue: Boolean,
  track: {
    type: Object,
    default: null
  }
})

const emit = defineEmits(['update:modelValue'])

const loading = ref(false)
const detail = ref(null)

const displayCover = computed(() => {
  return detail.value?.track_cover || props.track?.track_cover || DEFAULT_TRACK_COVER
})

const artistsText = computed(() => {
  const arr = detail.value?.all_artists || props.track?.all_artists
  if (Array.isArray(arr) && arr.length > 0) return arr.join(' / ')
  return detail.value?.artist_name || props.track?.artist_name || '未知歌手'
})

const audioSpecText = computed(() => {
  const parts = []
  if (detail.value?.bit_depth) parts.push(`${detail.value.bit_depth} bit`)
  if (detail.value?.channels) {
    const ch = detail.value.channels
    parts.push(ch === 1 ? '单声道' : ch === 2 ? '立体声 (2ch)' : `${ch} 声道`)
  }
  return parts.join(' · ')
})

const lyricsStatusText = computed(() => {
  const lyr = (detail.value?.lyrics || '').trim()
  if (!lyr) return '暂无歌词'
  return /\[\d{1,3}:\d{2}/.test(lyr) ? '时间轴 LRC 歌词' : '纯文本歌词'
})

const formatFileSize = (bytes) => {
  if (bytes == null || isNaN(bytes)) return '-'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`
}

const formatDuration = (seconds) => {
  if (!seconds || isNaN(seconds)) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

const formatSampleRate = (hz) => {
  if (!hz) return '-'
  return `${(hz / 1000).toFixed(1)} kHz`
}

const formatDateTime = (raw) => {
  if (!raw) return '-'
  return String(raw).replace('T', ' ').slice(0, 19)
}

const close = () => {
  emit('update:modelValue', false)
}

const loadDetail = async (id) => {
  if (!id) return
  loading.value = true
  detail.value = null
  try {
    const res = await request.get(`/tracks/${id}/`)
    detail.value = res.data
  } catch (err) {
    console.error('获取歌曲详情失败:', err)
    detail.value = props.track
  } finally {
    loading.value = false
  }
}

watch(
  () => [props.modelValue, props.track?.id],
  ([visible, id]) => {
    if (visible && id) {
      loadDetail(id)
    }
  },
  { immediate: true }
)
</script>

<style scoped>
.ios-modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.45);
  -webkit-backdrop-filter: blur(18px);
  backdrop-filter: blur(18px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
  z-index: 9999;
  animation: fadeIn 0.18s ease;
}

.ios-modal-card {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(36px);
  backdrop-filter: blur(36px);
  border-radius: 20px;
  box-shadow: 0 25px 80px rgba(0, 0, 0, 0.28), 0 0 0 1px rgba(0, 0, 0, 0.08);
  width: 100%;
  max-width: 390px;
  padding: 20px;
  animation: scaleIn 0.24s cubic-bezier(0.175, 0.885, 0.32, 1.275);
}

.detail-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 0;
  font-size: 13px;
}

.detail-label {
  color: #6e6e73;
  flex-shrink: 0;
}

.detail-value {
  color: #1d1d1f;
  text-align: right;
  word-break: break-word;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

@keyframes scaleIn {
  from {
    transform: scale(0.92);
    opacity: 0;
  }
  to {
    transform: scale(1);
    opacity: 1;
  }
}
</style>
