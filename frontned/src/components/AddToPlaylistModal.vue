<template>
  <Teleport to="body">
    <Transition name="ios-modal">
      <div v-if="modelValue" class="ios-modal-overlay" @click.self="close">
        <div class="ios-modal-card add-playlist-card" role="dialog" aria-modal="true">
          <!-- 顶部当前歌曲概览 -->
          <div class="flex items-center gap-3 pb-3.5 mb-3 border-b border-black/[0.06]">
            <div class="w-11 h-11 rounded-[10px] bg-[#f2f2f7] overflow-hidden shrink-0 ring-1 ring-inset ring-black/[0.06]">
              <img
                :src="track?.track_cover || DEFAULT_TRACK_COVER"
                alt=""
                @error="$event.target.src = DEFAULT_TRACK_COVER"
                class="w-full h-full object-cover"
              />
            </div>
            <div class="min-w-0 flex-1">
              <div class="text-[11.5px] font-semibold text-[#0071e3] leading-none mb-1">添加到播放列表</div>
              <div class="text-[14.5px] font-semibold text-[#1d1d1f] truncate leading-snug">
                {{ track?.title || '' }}
              </div>
              <div class="text-[12px] text-[#86868b] truncate">
                {{ track?.artist_name || '' }}
              </div>
            </div>
          </div>

          <!-- 快捷新建播放列表区块 -->
          <div class="mb-3">
            <button
              v-if="!showQuickCreate"
              type="button"
              @click="openQuickCreate"
              class="w-full flex items-center gap-2.5 px-3.5 py-2.5 rounded-[13px] bg-[#0071e3]/[0.08] hover:bg-[#0071e3]/[0.14] text-[#0071e3] transition cursor-pointer"
            >
              <span class="w-7 h-7 rounded-[8px] bg-[#0071e3] text-white flex items-center justify-center shrink-0">
                <Icon icon="mdi:plus" class="w-4 h-4" />
              </span>
              <span class="text-[14px] font-semibold">新建播放列表并添加</span>
            </button>

            <form
              v-else
              @submit.prevent="createAndAdd"
              class="p-2.5 rounded-[14px] bg-[#f5f5f7] border border-black/[0.06] space-y-2"
            >
              <div class="flex items-center gap-2">
                <input
                  ref="quickInputRef"
                  v-model="newName"
                  type="text"
                  maxlength="100"
                  placeholder="输入新列表名称，如：纯音乐"
                  class="form-input flex-1 min-w-0 h-9 px-3 text-[13.5px] text-[#1d1d1f] bg-white rounded-[9px] border border-black/[0.08] outline-none"
                />
                <button
                  type="submit"
                  :disabled="creating || !newName.trim()"
                  class="px-3 h-9 rounded-[9px] bg-[#0071e3] hover:bg-[#0062cc] disabled:opacity-45 text-white text-[13px] font-semibold shrink-0 transition cursor-pointer"
                >
                  {{ creating ? '创建中' : '添加' }}
                </button>
              </div>
              <div class="flex items-center justify-between">
                <span v-if="createError" class="text-[12px] text-[#ff3b30]">{{ createError }}</span>
                <span v-else class="text-[11.5px] text-[#86868b]">创建后将立即加入当前歌曲</span>
                <button
                  v-if="playlists.length > 0"
                  type="button"
                  @click="cancelQuickCreate"
                  class="text-[12px] text-[#86868b] hover:text-[#1d1d1f] cursor-pointer"
                >
                  收起
                </button>
              </div>
            </form>
          </div>

          <!-- 播放列表选择区 -->
          <div class="bg-[#f2f2f7] rounded-[14px] overflow-hidden max-h-[48vh] overflow-y-auto custom-scrollbar">
            <div v-if="loading" class="flex items-center justify-center py-10">
              <div class="animate-spin rounded-full h-5 w-5 border-2 border-[#0071e3]/20 border-t-[#0071e3]"></div>
            </div>

            <div v-else-if="playlists.length === 0" class="py-8 px-4 text-center text-[13px] text-[#86868b]">
              还没有播放列表，直接在上方输入名称新建一个吧
            </div>

            <div v-else class="divide-y divide-black/[0.06]">
              <button
                v-for="pl in playlists"
                :key="pl.id"
                type="button"
                :disabled="busyId !== null"
                @click="selectPlaylist(pl)"
                class="w-full flex items-center justify-between gap-3 px-3 py-2.5 text-left bg-white/80 hover:bg-white active:bg-[#e8e8ed] transition-colors cursor-pointer disabled:opacity-60"
              >
                <div class="flex items-center gap-3 min-w-0 flex-1">
                  <div class="w-10 h-10 rounded-[9px] overflow-hidden shrink-0 ring-1 ring-inset ring-black/[0.06]">
                    <PlaylistCover :covers="pl.covers" :cover="pl.cover" :alt="pl.name" />
                  </div>
                  <div class="min-w-0 flex-1">
                    <div class="text-[14.5px] font-medium text-[#1d1d1f] truncate">
                      {{ pl.name }}
                    </div>
                    <div class="text-[12px] text-[#86868b] tabular-nums">
                      {{ pl.track_count }} 首歌曲
                    </div>
                  </div>
                </div>

                <div class="shrink-0 flex items-center gap-1">
                  <Icon
                    v-if="busyId === pl.id"
                    icon="mdi:loading"
                    class="w-4 h-4 text-[#0071e3] animate-spin"
                  />
                  <template v-else-if="pl.contains_track">
                    <span class="text-[12px] font-medium text-[#34c759]">已添加</span>
                    <Icon icon="mdi:check-circle" class="w-4 h-4 text-[#34c759]" />
                  </template>
                  <Icon
                    v-else
                    icon="mdi:plus-circle-outline"
                    class="w-5 h-5 text-[#0071e3]"
                  />
                </div>
              </button>
            </div>
          </div>

          <button
            type="button"
            @click="close"
            class="mt-3.5 w-full py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.99] text-[#0071e3] text-[15px] font-semibold transition cursor-pointer"
          >
            取消
          </button>
        </div>
      </div>
    </Transition>

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </Teleport>
</template>

<script setup>
import { ref, watch, nextTick } from 'vue'
import { Icon } from '@iconify/vue'
import request from '../api'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'
import PlaylistCover from './PlaylistCover.vue'
import AppleToast from './AppleToast.vue'

const props = defineProps({
  modelValue: Boolean,
  track: {
    type: Object,
    default: null
  }
})

const emit = defineEmits(['update:modelValue', 'added'])

const playlists = ref([])
const loading = ref(false)
const busyId = ref(null)
const showQuickCreate = ref(false)
const newName = ref('')
const creating = ref(false)
const createError = ref('')
const quickInputRef = ref(null)

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

const fetchPlaylists = async () => {
  if (!props.track?.id) return
  loading.value = true
  try {
    const res = await request.get('/playlists/', {
      params: { track_id: props.track.id }
    })
    playlists.value = res.data?.results || []
    if (playlists.value.length === 0) {
      showQuickCreate.value = true
      await nextTick()
      quickInputRef.value?.focus()
    }
  } catch (err) {
    console.error('获取播放列表失败:', err)
    playlists.value = []
  } finally {
    loading.value = false
  }
}

watch(
  () => props.modelValue,
  (val) => {
    if (val) {
      showQuickCreate.value = false
      newName.value = ''
      createError.value = ''
      busyId.value = null
      fetchPlaylists()
    }
  }
)

const openQuickCreate = async () => {
  showQuickCreate.value = true
  createError.value = ''
  await nextTick()
  quickInputRef.value?.focus()
}

const cancelQuickCreate = () => {
  showQuickCreate.value = false
  newName.value = ''
  createError.value = ''
}

const close = () => {
  if (busyId.value !== null || creating.value) return
  emit('update:modelValue', false)
}

const selectPlaylist = async (pl) => {
  if (!props.track?.id) return
  if (pl.contains_track) {
    showToast(`该歌曲已在「${pl.name}」中`, 'info')
    emit('update:modelValue', false)
    return
  }
  busyId.value = pl.id
  try {
    const res = await request.post(`/playlists/${pl.id}/tracks/`, {
      track_id: props.track.id
    })
    const already = !!res.data?.already_exists
    showToast(already ? `该歌曲已在「${pl.name}」中` : `已添加到「${pl.name}」`, already ? 'info' : 'success')
    emit('added', { playlist: pl, track: props.track, alreadyExists: already })
    emit('update:modelValue', false)
  } catch (err) {
    showToast(err?.response?.data?.detail || '添加失败，请重试', 'error')
  } finally {
    busyId.value = null
  }
}

const createAndAdd = async () => {
  const name = newName.value.trim()
  if (!name || !props.track?.id) return
  creating.value = true
  createError.value = ''
  try {
    const createRes = await request.post('/playlists/', { name })
    const created = createRes.data
    await request.post(`/playlists/${created.id}/tracks/`, {
      track_id: props.track.id
    })
    showToast(`已创建「${created.name}」并添加歌曲`, 'success')
    emit('added', { playlist: created, track: props.track, alreadyExists: false })
    emit('update:modelValue', false)
  } catch (err) {
    createError.value = err?.response?.data?.detail || '创建失败，请重试'
  } finally {
    creating.value = false
  }
}
</script>

<style scoped>
.ios-modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.42);
  -webkit-backdrop-filter: blur(18px);
  backdrop-filter: blur(18px);
  display: flex;
  align-items: flex-end;
  justify-content: center;
  padding: 12px 12px calc(12px + env(safe-area-inset-bottom, 0px));
  z-index: 9999;
}

@media (min-width: 640px) {
  .ios-modal-overlay {
    align-items: center;
    padding: 16px;
  }
}

.add-playlist-card {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(36px);
  backdrop-filter: blur(36px);
  border-radius: 22px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.28), 0 0 0 1px rgba(0, 0, 0, 0.06);
  width: 100%;
  max-width: 390px;
  padding: 18px;
}

.ios-modal-enter-active,
.ios-modal-leave-active {
  transition: opacity 0.2s ease;
}

.ios-modal-enter-active .add-playlist-card,
.ios-modal-leave-active .add-playlist-card {
  transition: transform 0.26s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease;
}

.ios-modal-enter-from,
.ios-modal-leave-to {
  opacity: 0;
}

.ios-modal-enter-from .add-playlist-card,
.ios-modal-leave-to .add-playlist-card {
  opacity: 0;
  transform: translateY(20px) scale(0.96);
}

@media (min-width: 640px) {
  .ios-modal-enter-from .add-playlist-card,
  .ios-modal-leave-to .add-playlist-card {
    transform: scale(0.94);
  }
}

.custom-scrollbar::-webkit-scrollbar { width: 5px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.12); border-radius: 20px; }
</style>
