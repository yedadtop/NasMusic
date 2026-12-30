<template>
  <Teleport to="body">
    <Transition name="ios-sheet">
      <div v-if="modelValue" class="ios-sheet-overlay" @click.self="close">
        <div class="ios-sheet-card" role="dialog" aria-modal="true">
          <!-- 顶部曲目/对象概览头 -->
          <div v-if="title || cover" class="flex items-center gap-3 pb-3.5 mb-3.5 border-b border-black/[0.06]">
            <div
              v-if="cover"
              class="w-12 h-12 rounded-[11px] bg-[#f2f2f7] overflow-hidden shrink-0 shadow-xs ring-1 ring-inset ring-black/[0.06]"
            >
              <img
                :src="cover"
                alt=""
                referrerpolicy="no-referrer"
                @error="$event.target.src = DEFAULT_TRACK_COVER"
                class="w-full h-full object-cover"
              />
            </div>
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-1.5 min-w-0">
                <h3 class="text-[15px] font-semibold text-[#1d1d1f] truncate leading-snug">
                  {{ title }}
                </h3>
                <span
                  v-if="badge"
                  class="px-1.5 py-0.5 rounded-[5px] text-[10px] font-semibold uppercase tracking-wide bg-[#0071e3]/10 text-[#0071e3] shrink-0"
                >
                  {{ badge }}
                </span>
              </div>
              <p v-if="subtitle" class="text-[12.5px] text-[#86868b] truncate mt-0.5">
                {{ subtitle }}
              </p>
            </div>
          </div>

          <!-- 分组操作列表 -->
          <div class="bg-[#f2f2f7] rounded-[14px] overflow-hidden divide-y divide-black/[0.06] max-h-[58vh] overflow-y-auto">
            <button
              v-for="item in items"
              :key="item.id"
              type="button"
              :disabled="item.disabled || item.loading"
              @click="handleItemClick(item)"
              class="w-full flex items-center justify-between gap-3 px-4 py-3 text-left bg-white/85 hover:bg-white active:bg-[#e8e8ed] transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed"
            >
              <div class="flex items-center gap-3 min-w-0">
                <span
                  v-if="item.icon"
                  class="w-7 h-7 rounded-[8px] flex items-center justify-center shrink-0"
                  :class="item.danger
                    ? 'bg-[#ff3b30]/10 text-[#ff3b30]'
                    : item.accent === 'green'
                      ? 'bg-[#34c759]/12 text-[#34c759]'
                      : 'bg-[#0071e3]/10 text-[#0071e3]'"
                >
                  <Icon
                    :icon="item.loading ? 'mdi:loading' : item.icon"
                    class="w-4 h-4"
                    :class="{ 'animate-spin': item.loading }"
                  />
                </span>
                <div class="min-w-0">
                  <div
                    class="text-[15px] font-medium truncate"
                    :class="item.danger ? 'text-[#ff3b30]' : 'text-[#1d1d1f]'"
                  >
                    {{ item.label }}
                  </div>
                  <div v-if="item.sublabel" class="text-[11.5px] text-[#86868b] truncate mt-0.5">
                    {{ item.sublabel }}
                  </div>
                </div>
              </div>

              <!-- 右侧：iOS 开关 / 状态值 / 右箭头 -->
              <div class="flex items-center gap-1.5 shrink-0">
                <span
                  v-if="item.detail && !item.toggle"
                  class="text-[13px] text-[#86868b] max-w-[110px] truncate"
                >
                  {{ item.detail }}
                </span>

                <span
                  v-if="item.toggle"
                  class="ios-toggle"
                  :class="{ 'is-checked': item.checked }"
                  aria-hidden="true"
                >
                  <span class="ios-toggle-thumb"></span>
                </span>
                <Icon
                  v-else-if="item.chevron"
                  icon="mdi:chevron-right"
                  class="w-4 h-4 text-[#b0b0b5]"
                />
              </div>
            </button>
          </div>

          <!-- 底部取消按钮 -->
          <button
            type="button"
            @click="close"
            class="mt-3.5 w-full py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.99] text-[#0071e3] text-[15px] font-semibold transition cursor-pointer"
          >
            {{ cancelText }}
          </button>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<script setup>
import { Icon } from '@iconify/vue'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

defineProps({
  modelValue: Boolean,
  title: {
    type: String,
    default: ''
  },
  subtitle: {
    type: String,
    default: ''
  },
  cover: {
    type: String,
    default: ''
  },
  badge: {
    type: String,
    default: ''
  },
  items: {
    type: Array,
    default: () => []
  },
  cancelText: {
    type: String,
    default: '取消'
  }
})

const emit = defineEmits(['update:modelValue', 'select'])

const close = () => {
  emit('update:modelValue', false)
}

const handleItemClick = (item) => {
  if (item.disabled || item.loading) return
  emit('select', item)
  if (!item.keepOpen && !item.toggle) {
    emit('update:modelValue', false)
  }
}
</script>

<style scoped>
.ios-sheet-overlay {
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
  .ios-sheet-overlay {
    align-items: center;
    padding: 16px;
  }
}

.ios-sheet-card {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(36px);
  backdrop-filter: blur(36px);
  border-radius: 22px;
  box-shadow: 0 24px 80px rgba(0, 0, 0, 0.28), 0 0 0 1px rgba(0, 0, 0, 0.06);
  width: 100%;
  max-width: 360px;
  padding: 18px;
}

/* 原生感 iOS 开关 */
.ios-toggle {
  position: relative;
  display: inline-flex;
  align-items: center;
  width: 44px;
  height: 26px;
  border-radius: 999px;
  background-color: #d1d1d6;
  padding: 2px;
  transition: background-color 0.22s ease;
}

.ios-toggle.is-checked {
  background-color: #34c759;
}

.ios-toggle-thumb {
  width: 22px;
  height: 22px;
  border-radius: 50%;
  background-color: #ffffff;
  box-shadow: 0 2px 5px rgba(0, 0, 0, 0.18);
  transform: translateX(0);
  transition: transform 0.22s cubic-bezier(0.22, 1, 0.36, 1);
}

.ios-toggle.is-checked .ios-toggle-thumb {
  transform: translateX(18px);
}

/* 弹出动效 */
.ios-sheet-enter-active,
.ios-sheet-leave-active {
  transition: opacity 0.2s ease;
}

.ios-sheet-enter-active .ios-sheet-card,
.ios-sheet-leave-active .ios-sheet-card {
  transition: transform 0.26s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease;
}

.ios-sheet-enter-from,
.ios-sheet-leave-to {
  opacity: 0;
}

.ios-sheet-enter-from .ios-sheet-card,
.ios-sheet-leave-to .ios-sheet-card {
  opacity: 0;
  transform: translateY(20px) scale(0.96);
}

@media (min-width: 640px) {
  .ios-sheet-enter-from .ios-sheet-card,
  .ios-sheet-leave-to .ios-sheet-card {
    transform: scale(0.93);
  }
}
</style>
