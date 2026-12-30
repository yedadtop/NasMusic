<template>
  <Teleport to="body">
    <Transition name="ios-modal">
      <div v-if="modelValue" class="ios-modal-overlay" @click.self="close">
        <div class="ios-modal-card playlist-form-card" role="dialog" aria-modal="true">
          <div class="flex items-center justify-between pb-3.5 mb-4 border-b border-black/[0.06]">
            <button
              type="button"
              @click="close"
              class="text-[15px] font-medium text-[#0071e3] hover:opacity-75 transition cursor-pointer"
            >
              取消
            </button>
            <h3 class="text-[16px] font-semibold text-[#1d1d1f] tracking-tight">
              {{ isEdit ? '编辑播放列表' : '新建播放列表' }}
            </h3>
            <button
              type="button"
              @click="submit"
              :disabled="submitting || !form.name.trim()"
              class="text-[15px] font-semibold text-[#0071e3] hover:opacity-75 disabled:opacity-40 disabled:cursor-not-allowed transition cursor-pointer"
            >
              {{ submitting ? '保存中...' : isEdit ? '保存' : '创建' }}
            </button>
          </div>

          <form @submit.prevent="submit" class="space-y-4">
            <div>
              <label class="block text-[12.5px] font-semibold text-[#6e6e73] mb-1.5">
                列表名称
              </label>
              <input
                ref="nameInputRef"
                v-model="form.name"
                type="text"
                maxlength="100"
                placeholder="例如：纯音乐、睡前轻音乐…"
                class="form-input w-full h-11 px-3.5 text-[15px] text-[#1d1d1f] bg-[#f2f2f7] rounded-[11px] border border-transparent outline-none transition"
              />
            </div>

            <div>
              <label class="block text-[12.5px] font-semibold text-[#6e6e73] mb-1.5">
                简介（选填）
              </label>
              <textarea
                v-model="form.description"
                rows="3"
                maxlength="300"
                placeholder="写一句关于这个播放列表的描述..."
                class="form-textarea w-full px-3.5 py-2.5 text-[14px] text-[#1d1d1f] bg-[#f2f2f7] rounded-[11px] border border-transparent outline-none resize-none transition"
              />
            </div>

            <p v-if="errorMsg" class="text-[12.5px] text-[#ff3b30] font-medium">
              {{ errorMsg }}
            </p>
          </form>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup>
import { ref, computed, watch, nextTick } from 'vue'
import request from '../api'

const props = defineProps({
  modelValue: Boolean,
  playlist: {
    type: Object,
    default: null
  }
})

const emit = defineEmits(['update:modelValue', 'saved'])

const nameInputRef = ref(null)
const submitting = ref(false)
const errorMsg = ref('')
const form = ref({
  name: '',
  description: ''
})

const isEdit = computed(() => !!props.playlist?.id)

watch(
  () => props.modelValue,
  async (val) => {
    if (val) {
      errorMsg.value = ''
      form.value = {
        name: props.playlist?.name || '',
        description: props.playlist?.description || ''
      }
      await nextTick()
      nameInputRef.value?.focus()
    }
  }
)

const close = () => {
  if (submitting.value) return
  emit('update:modelValue', false)
}

const submit = async () => {
  const name = form.value.name.trim()
  if (!name) {
    errorMsg.value = '请输入播放列表名称'
    return
  }
  submitting.value = true
  errorMsg.value = ''
  try {
    const payload = {
      name,
      description: form.value.description.trim()
    }
    const res = isEdit.value
      ? await request.patch(`/playlists/${props.playlist.id}/`, payload)
      : await request.post('/playlists/', payload)
    emit('saved', res.data)
    emit('update:modelValue', false)
  } catch (err) {
    errorMsg.value = err?.response?.data?.detail || (isEdit.value ? '更新失败，请重试' : '创建失败，请重试')
  } finally {
    submitting.value = false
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
  align-items: center;
  justify-content: center;
  padding: 16px;
  z-index: 9999;
}

.playlist-form-card {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(36px);
  backdrop-filter: blur(36px);
  border-radius: 22px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.28), 0 0 0 1px rgba(0, 0, 0, 0.06);
  width: 100%;
  max-width: 400px;
  padding: 18px 20px 20px;
}

.form-input:focus,
.form-textarea:focus {
  background-color: #ffffff;
  border-color: rgba(0, 113, 227, 0.55);
  box-shadow: 0 0 0 3px rgba(0, 113, 227, 0.12);
}

.ios-modal-enter-active,
.ios-modal-leave-active {
  transition: opacity 0.2s ease;
}

.ios-modal-enter-active .playlist-form-card,
.ios-modal-leave-active .playlist-form-card {
  transition: transform 0.24s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease;
}

.ios-modal-enter-from,
.ios-modal-leave-to {
  opacity: 0;
}

.ios-modal-enter-from .playlist-form-card,
.ios-modal-leave-to .playlist-form-card {
  opacity: 0;
  transform: scale(0.94);
}
</style>
