<template>
  <div class="apple-font text-[#1d1d1f]">

    <AppleToast v-if="toastVisible" v-model="toastVisible" :message="toastMessage" :type="toastType" />
    <AppleConfirmModal
      v-model="showConfirmModal"
      :title="confirmTitle"
      :message="confirmMessage"
      :confirm-text="confirmConfirmText"
      cancel-text="取消"
      @confirm="handleConfirm"
    />

    <section class="mb-10 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50">
      <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-4 mb-6">
        <div class="flex flex-col sm:flex-row gap-4">
          <div class="w-full sm:w-auto">
            <el-button
              type="primary"
              :loading="loadingTrash"
              @click="fetchTrashFiles"
              class="w-full custom-apple-button"
            >
              <Icon icon="mdi:refresh" class="w-4 h-4 mr-2" />
              查看垃圾箱
            </el-button>
          </div>
          <div v-if="trashFiles.length > 0" class="w-full sm:w-auto">
            <el-button
              type="warning"
              :loading="restoringAll"
              @click="openRestoreAllConfirm"
              class="w-full custom-apple-button"
            >
              <Icon icon="mdi:restore" class="w-4 h-4 mr-2" />
              恢复全部
            </el-button>
          </div>
        </div>
        <span
          v-if="retentionDays !== null"
          class="text-[12.5px] text-[#86868b]"
        >
          {{ retentionDays > 0 ? `超过 ${retentionDays} 天的回收站文件将自动清理（可在通用设置调整）` : '已关闭自动清理，文件将永久保留' }}
        </span>
      </div>

      <div v-if="trashFiles.length === 0 && showTrashList" class="text-center py-8 text-[#86868b]">
        <Icon icon="mdi:trash-can" class="w-12 h-12 mx-auto mb-3 opacity-30" />
        <p>回收站为空</p>
      </div>

      <div v-if="trashFiles.length > 0" class="space-y-2">
        <div
          v-for="(file, index) in trashFiles"
          :key="index"
          class="flex items-center justify-between p-3 bg-[#f5f5f7] rounded-[12px] hover:bg-[#efeff0] transition"
        >
          <div class="flex-1 min-w-0 mr-4">
            <div class="text-[14px] font-medium truncate">{{ file.filename }}</div>
            <div class="text-[12px] text-[#86868b] truncate">{{ file.original_dir }}</div>
          </div>
          <div class="flex gap-2 shrink-0">
            <button
              type="button"
              @click="openRestoreConfirm(file)"
              class="rounded-[10px] px-3.5 py-1.5 text-[13px] font-semibold bg-[#34c759]/12 text-[#34c759] hover:bg-[#34c759] hover:text-white active:scale-95 transition cursor-pointer"
            >
              恢复
            </button>
          </div>
        </div>
      </div>
    </section>
  </div>
</template>

<script setup>
import { ref } from 'vue'
import { Icon } from '@iconify/vue'
import AppleToast from './AppleToast.vue'
import AppleConfirmModal from './AppleConfirmModal.vue'
import request from '../api'

const emit = defineEmits(['track-restored'])

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (message, type = 'success') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

const showTrashList = ref(false)
const trashFiles = ref([])
const retentionDays = ref(null)
const loadingTrash = ref(false)
const restoringAll = ref(false)

const showConfirmModal = ref(false)
const confirmTitle = ref('')
const confirmMessage = ref('')
const confirmConfirmText = ref('')
const confirmAction = ref(null)
const confirmFile = ref(null)

const handleConfirm = async () => {
  showConfirmModal.value = false
  if (confirmAction.value === 'restore') {
    await restoreFile(confirmFile.value.trash_path)
  } else if (confirmAction.value === 'restoreAll') {
    await restoreAllFiles()
  }
}

const openRestoreConfirm = (file) => {
  confirmTitle.value = '恢复文件'
  confirmMessage.value = `确定要恢复 "${file.filename}" 吗？文件将回到原始目录。`
  confirmConfirmText.value = '恢复'
  confirmAction.value = 'restore'
  confirmFile.value = file
  showConfirmModal.value = true
}

const openRestoreAllConfirm = () => {
  confirmTitle.value = '恢复全部'
  confirmMessage.value = `确定要恢复回收站中的全部 ${trashFiles.value.length} 个文件吗？`
  confirmConfirmText.value = '恢复全部'
  confirmAction.value = 'restoreAll'
  confirmFile.value = null
  showConfirmModal.value = true
}

const fetchTrashFiles = async () => {
  try {
    loadingTrash.value = true
    const res = await request.get('/scanner/trash/')
    trashFiles.value = res.data.files || []
    if (typeof res.data.retention_days === 'number') {
      retentionDays.value = res.data.retention_days
    }
    showTrashList.value = true
  } catch (error) {
    console.error('获取回收站失败:', error)
    showToast('获取回收站失败', 'error')
  } finally {
    loadingTrash.value = false
  }
}

const restoreFile = async (path) => {
  try {
    await request.post('/scanner/trash/', { paths: [path] })
    showToast('恢复成功', 'success')
    await fetchTrashFiles()
  } catch (error) {
    console.error('恢复失败:', error)
    showToast('恢复失败', 'error')
  }
}

const restoreAllFiles = async () => {
  try {
    restoringAll.value = true
    await request.post('/scanner/trash/', { restore_all: true })
    showToast('恢复成功', 'success')
    await fetchTrashFiles()
  } catch (error) {
    console.error('恢复全部失败:', error)
    showToast('恢复失败', 'error')
  } finally {
    restoringAll.value = false
  }
}
</script>

<style scoped>
@reference "../style.css";

.apple-font {
  font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "Helvetica Neue", Helvetica, Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

:deep(.custom-apple-button) {
  @apply rounded-[12px] px-8 h-[44px] font-semibold text-[15px] transition-all duration-300 bg-[#0071e3] border-none shadow-sm;
}
:deep(.custom-apple-button:hover) {
  @apply bg-[#0077ED] transform scale-[1.02];
}
:deep(.custom-apple-button:active) {
  @apply transform scale-[0.98];
}
</style>
