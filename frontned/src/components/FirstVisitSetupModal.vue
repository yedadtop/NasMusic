<template>
  <Teleport to="body">
    <Transition name="ios-modal">
      <div v-if="modelValue" class="ios-modal-overlay">
        <div class="ios-modal-card first-visit-card" role="dialog" aria-modal="true">
          <!-- 顶部欢迎头 -->
          <div class="text-center pb-4 mb-4 border-b border-black/[0.06]">
            <div class="w-13 h-13 mx-auto mb-3 rounded-[15px] bg-[#0071e3]/10 text-[#0071e3] flex items-center justify-center">
              <Icon icon="mdi:folder-music" class="w-7 h-7" />
            </div>
            <h2 class="text-[19px] font-bold tracking-tight text-[#1d1d1f]">欢迎使用 NasMusic</h2>
            <p class="text-[13px] text-[#86868b] mt-1 leading-relaxed">
              首次启动初始化：设置一个新的访问令牌与音乐库路径，完成后即锁定生效
            </p>
          </div>

          <form @submit.prevent="submitSetup(false)" class="space-y-4">
            <!-- 区块 1：设置新访问令牌 -->
            <div class="p-3.5 rounded-[14px] bg-[#f5f5f7] border border-black/[0.05] space-y-2.5">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <Icon icon="mdi:key-variant" class="w-4 h-4 text-[#0071e3]" />
                  <span class="text-[13.5px] font-semibold text-[#1d1d1f]">设置访问令牌</span>
                </div>
                <label class="inline-flex items-center gap-1.5 text-[12px] text-[#6e6e73] cursor-pointer select-none">
                  <input
                    v-model="disableAuth"
                    type="checkbox"
                    class="w-3.5 h-3.5 accent-[#0071e3] rounded cursor-pointer"
                  />
                  <span>不启用鉴权</span>
                </label>
              </div>

              <div v-if="!disableAuth" class="space-y-1.5">
                <input
                  ref="tokenInputRef"
                  v-model="apiToken"
                  type="text"
                  autocomplete="off"
                  placeholder="设置你的新访问令牌（如自定义密码）"
                  class="form-input w-full h-10 px-3 text-[14px] text-[#1d1d1f] bg-white rounded-[10px] border border-black/[0.08] outline-none transition"
                />
                <p class="text-[11.5px] text-[#86868b] leading-relaxed">
                  用于保护新建歌单、编辑/删除歌曲、扫描等写操作；完成后将自动保存到本机浏览器。
                </p>
              </div>
              <p v-else class="text-[12px] text-[#86868b] leading-relaxed">
                已关闭写操作令牌校验，所有能访问本服务的设备均可直接管理歌单与曲库（仅建议纯内网环境使用）。
              </p>
            </div>

            <!-- 区块 2：设置音乐库访问路径 -->
            <div>
              <label class="block text-[13.5px] font-semibold text-[#1d1d1f] mb-1.5">
                音乐库访问路径
              </label>
              <input
                v-model="musicPath"
                type="text"
                placeholder="例如: /home/music 或 C:\Music"
                class="form-input w-full h-11 px-3.5 text-[14.5px] text-[#1d1d1f] bg-[#f2f2f7] rounded-[11px] border border-transparent outline-none transition"
              />
              <p class="text-[12px] text-[#86868b] mt-1.5 leading-relaxed">
                填写服务端存放音频文件的本地物理目录，支持多级子目录递归扫描（后续可随时在「设置」中修改）。
              </p>
            </div>

            <p v-if="errorMsg" class="text-[12.5px] text-[#ff3b30] font-medium">
              {{ errorMsg }}
            </p>

            <!-- 操作按钮 -->
            <div class="flex flex-col sm:flex-row gap-2.5 pt-1">
              <button
                type="button"
                @click="submitSetup(true)"
                :disabled="submitting"
                class="flex-1 py-2.5 px-4 rounded-[12px] bg-[#0071e3] hover:bg-[#0062cc] active:scale-[0.99] disabled:opacity-45 disabled:cursor-not-allowed text-white text-[14.5px] font-semibold transition cursor-pointer"
              >
                {{ submitting && submitMode === 'scan' ? '初始化并扫描中...' : '完成设置并扫描' }}
              </button>
              <button
                type="submit"
                :disabled="submitting"
                class="sm:w-32 py-2.5 px-4 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.99] disabled:opacity-45 disabled:cursor-not-allowed text-[#0071e3] text-[14.5px] font-semibold transition cursor-pointer"
              >
                {{ submitting && submitMode === 'save' ? '保存中...' : '仅完成设置' }}
              </button>
            </div>

            <button
              type="button"
              @click="closeTemporarily"
              :disabled="submitting"
              class="w-full py-1.5 text-[12.5px] font-medium text-[#86868b] hover:text-[#1d1d1f] transition cursor-pointer"
            >
              稍后再设置（先只读浏览）
            </button>
          </form>
        </div>
      </div>
    </Transition>

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </Teleport>
</template>

<script setup>
import { ref, watch, nextTick } from 'vue'
import { Icon } from '@iconify/vue'
import request, { setToken } from '../api'
import { setAuthDisabled } from '../composables/useTokenExists'
import { usePlayerStore } from '../stores/player'
import AppleToast from './AppleToast.vue'

const props = defineProps({
  modelValue: Boolean,
  initialMusicPath: {
    type: String,
    default: ''
  }
})

const emit = defineEmits(['update:modelValue', 'completed'])

const player = usePlayerStore()
const tokenInputRef = ref(null)
const apiToken = ref('')
const disableAuth = ref(false)
const musicPath = ref('')
const errorMsg = ref('')
const submitting = ref(false)
const submitMode = ref('')

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

watch(
  () => props.modelValue,
  async (val) => {
    if (val) {
      errorMsg.value = ''
      apiToken.value = ''
      disableAuth.value = false
      musicPath.value = props.initialMusicPath || ''
      await nextTick()
      tokenInputRef.value?.focus()
    }
  },
  { immediate: true }
)

const submitSetup = async (scanNow) => {
  const token = apiToken.value.trim()
  const path = musicPath.value.trim()

  if (!disableAuth.value && !token) {
    errorMsg.value = '请先设置一个访问令牌（或勾选「不启用鉴权」）'
    return
  }
  if (scanNow && !path) {
    errorMsg.value = '请填写音乐库访问路径后再启动扫描'
    return
  }

  submitting.value = true
  submitMode.value = scanNow ? 'scan' : 'save'
  errorMsg.value = ''
  try {
    const res = await request.post(
      '/system/setup/',
      {
        api_token: disableAuth.value ? '' : token,
        disable_auth: disableAuth.value,
        music_path: path,
        scan_now: scanNow
      },
      { skipTokenInvalidToast: true }
    )

    if (res.data?.token_configured) {
      setAuthDisabled(false)
      setToken(token)
    } else {
      setToken('')
      setAuthDisabled(true)
    }

    if (scanNow) {
      showToast('初始化完成，已在后台开始扫描曲库', 'success')
      setTimeout(() => player.triggerLibraryRefresh(), 1500)
    } else {
      showToast('初始化完成，访问令牌已生效', 'success')
    }

    emit('completed', res.data)
    emit('update:modelValue', false)
  } catch (err) {
    errorMsg.value = err?.response?.data?.detail || err?.response?.data?.message || '初始化失败，请检查后端服务'
  } finally {
    submitting.value = false
    submitMode.value = ''
  }
}

const closeTemporarily = () => {
  if (submitting.value) return
  emit('update:modelValue', false)
}
</script>

<style scoped>
.ios-modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.45);
  -webkit-backdrop-filter: blur(20px);
  backdrop-filter: blur(20px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 16px;
  z-index: 9998;
}

.first-visit-card {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(36px);
  backdrop-filter: blur(36px);
  border-radius: 24px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.28), 0 0 0 1px rgba(0, 0, 0, 0.06);
  width: 100%;
  max-width: 440px;
  padding: 24px 22px 18px;
}

.form-input:focus {
  background-color: #ffffff;
  border-color: rgba(0, 113, 227, 0.55);
  box-shadow: 0 0 0 3px rgba(0, 113, 227, 0.12);
}

.ios-modal-enter-active,
.ios-modal-leave-active {
  transition: opacity 0.22s ease;
}

.ios-modal-enter-active .first-visit-card,
.ios-modal-leave-active .first-visit-card {
  transition: transform 0.26s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.22s ease;
}

.ios-modal-enter-from,
.ios-modal-leave-to {
  opacity: 0;
}

.ios-modal-enter-from .first-visit-card,
.ios-modal-leave-to .first-visit-card {
  opacity: 0;
  transform: scale(0.94) translateY(10px);
}
</style>
