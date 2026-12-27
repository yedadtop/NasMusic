<template>
  <Teleport to="body">
    <div v-if="modelValue" class="ios-modal-overlay" @click.self="close">
      <div class="ios-modal-card">
        <div class="text-center mb-4">
          <h3 class="text-[17px] font-semibold text-[#1d1d1f]">切换音源</h3>
          <p class="text-[13px] text-[#6e6e73] mt-1">
            <template v-if="currentSource">
              当前：{{ currentSource.source_name }}<template v-if="currentSource.quality"> · {{ currentSource.quality }}</template>
            </template>
            <template v-else>
              选择要播放的在线音源
            </template>
          </p>
        </div>

        <div class="bg-[#f2f2f7] rounded-[14px] overflow-hidden divide-y divide-gray-200/80 max-h-[55vh] overflow-y-auto">
          <button
            v-if="hasLocal"
            @click="selectSource('local')"
            class="w-full flex items-center justify-between px-4 py-3 text-left bg-white/80 hover:bg-white active:bg-gray-100 transition cursor-pointer"
          >
            <div class="flex items-center gap-2 min-w-0">
              <span class="text-[15px] font-medium text-[#1d1d1f]">本地无损</span>
              <span v-if="localFormat" class="px-1.5 py-0.5 rounded text-[10px] font-semibold uppercase bg-[#e8f8f0] text-green-600">
                {{ localFormat }}
              </span>
            </div>
            <Icon v-if="currentSource?.source === 'local'" icon="mdi:check" class="w-5 h-5 text-[#0071e3] shrink-0" />
          </button>

          <button
            v-for="src in sources"
            :key="src.id"
            @click="selectSource(src.id)"
            class="w-full flex items-center justify-between px-4 py-3 text-left bg-white/80 hover:bg-white active:bg-gray-100 transition cursor-pointer"
          >
            <div class="flex items-center gap-2 min-w-0">
              <span class="text-[15px] font-medium text-[#1d1d1f]">{{ src.name }}</span>
              <span
                v-if="currentSource?.source === src.id && currentSource?.quality"
                class="px-1.5 py-0.5 rounded text-[10px] font-medium bg-blue-50 text-blue-600"
              >
                {{ currentSource.quality }}
              </span>
            </div>
            <Icon v-if="currentSource?.source === src.id" icon="mdi:check" class="w-5 h-5 text-[#0071e3] shrink-0" />
          </button>
        </div>

        <button
          @click="close"
          class="mt-4 w-full py-2.5 rounded-[12px] bg-[#f2f2f7] hover:bg-[#e5e5ea] active:scale-[0.99] text-[#0071e3] text-[15px] font-semibold transition cursor-pointer"
        >
          取消
        </button>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { Icon } from '@iconify/vue'

defineProps({
  modelValue: Boolean,
  sources: {
    type: Array,
    default: () => []
  },
  currentSource: {
    type: Object,
    default: null
  },
  hasLocal: {
    type: Boolean,
    default: false
  },
  localFormat: {
    type: String,
    default: ''
  }
})

const emit = defineEmits(['update:modelValue', 'select'])

const close = () => {
  emit('update:modelValue', false)
}

const selectSource = (sourceId) => {
  emit('select', sourceId)
  emit('update:modelValue', false)
}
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
  max-width: 340px;
  padding: 20px;
  animation: scaleIn 0.24s cubic-bezier(0.175, 0.885, 0.32, 1.275);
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
