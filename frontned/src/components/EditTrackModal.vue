<template>
  <Teleport to="body">
    <div class="edit-modal-overlay" v-if="dialogVisible" @click.self="handleClose">
      <div class="edit-modal-container">
        <div class="edit-modal-header">
          <button class="cancel-btn" @click="handleClose">取消</button>
          <h2 class="edit-modal-title">编辑歌曲信息</h2>
          <button class="save-btn" @click="handleSave" :disabled="saving">
            {{ saving ? '保存中...' : '保存' }}
          </button>
        </div>

        <div class="edit-modal-body">
          <div class="form-section">
            <div class="form-item">
              <label class="form-label">标题</label>
              <input
                v-model="form.title"
                class="form-input"
                placeholder="歌曲标题"
              />
            </div>

            <div class="form-item">
              <label class="form-label">歌手</label>
              <input
                v-model="form.artist_name"
                class="form-input"
                placeholder="歌手名称"
              />
            </div>

            <div class="form-item">
              <label class="form-label">专辑</label>
              <input
                v-model="form.album_title"
                class="form-input"
                placeholder="专辑名称"
              />
            </div>
          </div>

          <!-- 歌词区块（支持强制重新刮削 + 预览确认，保存后才真正写入） -->
          <div class="form-section">
            <div class="form-label-row">
              <div class="label-with-tag">
                <label class="form-label">歌词</label>
                <span v-if="lyricsChanged" class="pending-tag">待保存</span>
              </div>
              <div class="lyrics-actions">
                <button
                  v-if="lyricsChanged"
                  type="button"
                  class="revert-btn"
                  @click="revertLyrics"
                >
                  还原
                </button>
                <button
                  type="button"
                  class="scrape-btn"
                  @click="handleScrapeLyrics"
                  :disabled="scrapeLoading"
                >
                  <span v-if="scrapeLyricsLoading" class="loading-spinner"></span>
                  <span v-else>{{ form.lyrics.trim() ? '重新刮削' : '刮削歌词' }}</span>
                </button>
                <button type="button" class="lrc-editor-btn" @click="goToLrcEditor">详细编辑</button>
              </div>
            </div>

            <!-- 歌词刮削预览卡片 -->
            <div v-if="lyricsCandidate" class="preview-card">
              <div class="preview-card-head">
                <div class="preview-meta">
                  <span class="preview-badge">{{ lyricsCandidate.sourceLabel }}</span>
                  <span v-if="lyricsCandidate.matched" class="preview-title">{{ lyricsCandidate.matched }}</span>
                </div>
                <div class="preview-actions">
                  <button type="button" class="preview-dismiss" @click="lyricsCandidate = null">放弃</button>
                  <button type="button" class="preview-apply" @click="applyLyricsCandidate">采用到编辑框</button>
                </div>
              </div>
              <pre class="preview-lyrics-box">{{ lyricsCandidate.lyrics }}</pre>
              <div class="preview-hint">确认无误点击「采用到编辑框」，最后点右上角「保存」才会写入音频文件</div>
            </div>

            <textarea
              v-model="form.lyrics"
              class="form-textarea"
              rows="6"
              placeholder="输入歌词（LRC格式）或点击刮削歌词按钮获取"
            />
          </div>

          <!-- 封面区块（支持强制重新刮削多候选预览 + 保存后才真正写入） -->
          <div class="form-section">
            <div class="form-label-row">
              <div class="label-with-tag">
                <label class="form-label">封面</label>
                <span v-if="coverChanged" class="pending-tag">待保存</span>
              </div>
              <button
                v-if="coverChanged"
                type="button"
                class="revert-btn"
                @click="revertCover"
              >
                还原原封面
              </button>
            </div>

            <div class="cover-section">
              <div class="cover-preview">
                <img v-if="coverPreview" :src="coverPreview" alt="封面" />
                <div v-else class="cover-placeholder">
                  <svg class="placeholder-icon" fill="none" stroke="currentColor" viewBox="0 0 24 24">
                    <path stroke-linecap="round" stroke-linejoin="round" stroke-width="1.5" d="M4 16l4.586-4.586a2 2 0 012.828 0L16 16m-2-2l1.586-1.586a2 2 0 012.828 0L20 14m-6-6h.01M6 20h12a2 2 0 002-2V6a2 2 0 00-2-2H6a2 2 0 00-2 2v12a2 2 0 002 2z"/>
                  </svg>
                </div>
              </div>
              <div class="cover-actions">
                <input
                  type="file"
                  ref="fileInput"
                  accept="image/*"
                  @change="handleCoverSelect"
                  class="file-input"
                />
                <div class="cover-btns">
                  <button
                    type="button"
                    class="scrape-btn"
                    @click="handleScrapeCover"
                    :disabled="scrapeLoading"
                  >
                    <span v-if="scrapeCoverLoading" class="loading-spinner"></span>
                    <span v-else>{{ coverPreview ? '重新刮削' : '刮削封面' }}</span>
                  </button>
                  <button type="button" class="change-cover-btn" @click="selectFile">本地选择</button>
                </div>
                <p class="cover-tip">支持已有封面时重新刮削，预览确认后点击右上角「保存」生效</p>
              </div>
            </div>

            <!-- 封面刮削候选预览卡片 -->
            <div v-if="coverCandidates.length > 0" class="preview-card mt-3">
              <div class="preview-card-head">
                <div class="preview-meta">
                  <span class="preview-badge">刮削候选 ({{ coverCandidates.length }})</span>
                  <span class="preview-title">
                    {{ selectedCoverCandidate?.source }}
                    <template v-if="selectedCoverCandidate?.label"> · {{ selectedCoverCandidate.label }}</template>
                  </span>
                </div>
                <div class="preview-actions">
                  <button type="button" class="preview-dismiss" @click="coverCandidates = []">放弃</button>
                  <button type="button" class="preview-apply" @click="applyCoverCandidate">采用此封面</button>
                </div>
              </div>

              <div class="cover-candidates-grid">
                <button
                  v-for="(cand, idx) in coverCandidates"
                  :key="idx"
                  type="button"
                  class="candidate-thumb"
                  :class="{ 'is-selected': selectedCoverIdx === idx }"
                  @click="selectedCoverIdx = idx"
                >
                  <img :src="cand.data_url" :alt="cand.label || '候选封面'" />
                  <span class="candidate-src">{{ cand.source }}</span>
                </button>
              </div>
              <div class="preview-hint">点选更清晰或更匹配的封面，点「采用此封面」后仍需点右上角「保存」才会替换</div>
            </div>
          </div>
        </div>
      </div>
    </div>

    <AppleToast
      v-model="toastVisible"
      :message="toastMessage"
      :type="toastType"
    />
  </Teleport>
</template>

<script setup>
import { ref, computed, watch } from 'vue'
import { usePlayerStore } from '../stores/player'
import request from '../api'
import AppleToast from './AppleToast.vue'

const props = defineProps({
  modelValue: Boolean,
  track: Object
})

const emit = defineEmits(['update:modelValue', 'success'])

const player = usePlayerStore()
const dialogVisible = ref(false)
const saving = ref(false)
const scrapeLoading = ref(false)
const scrapeCoverLoading = ref(false)
const scrapeLyricsLoading = ref(false)
const fileInput = ref(null)

const form = ref({
  title: '',
  artist_name: '',
  album_title: '',
  lyrics: ''
})

const originalCover = ref('')
const originalLyrics = ref('')
const coverFile = ref(null)
const coverPreview = ref('')
const coverLocalBlobUrl = ref('')

// 刮削预览状态（未点采用与保存前，绝不修改原数据）
const coverCandidates = ref([])
const selectedCoverIdx = ref(0)
const lyricsCandidate = ref(null)

const selectedCoverCandidate = computed(() => coverCandidates.value[selectedCoverIdx.value] || null)
const coverChanged = computed(() => coverFile.value !== null)
const lyricsChanged = computed(() => form.value.lyrics !== originalLyrics.value)

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (message, type = 'success') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

const goToLrcEditor = () => {
  if (props.track?.id) {
    window.open(`/lrc-editor?id=${props.track.id}`, '_blank')
  }
}

const dataUrlToFile = (dataUrl, filename = 'scraped_cover.jpg') => {
  const parts = dataUrl.split(',')
  const mimeMatch = parts[0]?.match(/:(.*?);/)
  const mime = mimeMatch ? mimeMatch[1] : 'image/jpeg'
  const bstr = atob(parts[1] || '')
  const arr = new Uint8Array(bstr.length)
  for (let i = 0; i < bstr.length; i++) arr[i] = bstr.charCodeAt(i)
  return new File([arr], filename, { type: mime })
}

const handleScrapeCover = async () => {
  if (!props.track?.id) return
  scrapeLoading.value = true
  scrapeCoverLoading.value = true
  try {
    const res = await request.post(`/scraper/track/${props.track.id}/scrape/`, {
      preview: true,
      title: form.value.title,
      artist_name: form.value.artist_name
    }, { timeout: 25000 })

    const list = Array.isArray(res.data?.candidates) ? res.data.candidates : []
    if (res.data?.success && list.length > 0) {
      coverCandidates.value = list
      selectedCoverIdx.value = 0
      showToast(`已找到 ${list.length} 张高清封面，请预览后选择采用`, 'success')
    } else {
      coverCandidates.value = []
      showToast(res.data?.message || '未找到匹配的高清封面', 'error')
    }
  } catch (error) {
    console.error('预览刮削封面失败:', error)
    showToast('封面刮削请求失败，请稍后重试', 'error')
  } finally {
    scrapeLoading.value = false
    scrapeCoverLoading.value = false
  }
}

const applyCoverCandidate = () => {
  const cand = selectedCoverCandidate.value
  if (!cand?.data_url) return
  if (coverLocalBlobUrl.value) {
    URL.revokeObjectURL(coverLocalBlobUrl.value)
    coverLocalBlobUrl.value = ''
  }
  coverFile.value = dataUrlToFile(cand.data_url, `cover_${props.track?.id || 'track'}.jpg`)
  coverPreview.value = cand.data_url
  coverCandidates.value = []
  showToast('已更新封面预览，点击右上角「保存」正式替换', 'info')
}

const revertCover = () => {
  if (coverLocalBlobUrl.value) {
    URL.revokeObjectURL(coverLocalBlobUrl.value)
    coverLocalBlobUrl.value = ''
  }
  coverFile.value = null
  coverPreview.value = originalCover.value
  if (fileInput.value) fileInput.value.value = ''
}

const handleScrapeLyrics = async () => {
  if (!props.track?.id) return
  scrapeLoading.value = true
  scrapeLyricsLoading.value = true
  try {
    const res = await request.post(`/scraper/track/${props.track.id}/scrape_lyrics/`, {
      preview: true,
      title: form.value.title,
      artist_name: form.value.artist_name
    }, { timeout: 20000 })

    if (res.data?.success && res.data?.lyrics) {
      const srcMap = { qq: 'QQ音乐', lrclib: 'LRCLIB', local: '本地内嵌' }
      const matchedParts = [res.data.matched_track, res.data.matched_artist].filter(Boolean)
      lyricsCandidate.value = {
        lyrics: res.data.lyrics,
        sourceLabel: srcMap[res.data.source] || res.data.source || '在线歌词',
        matched: matchedParts.join(' - ')
      }
      showToast('已刮削到歌词，请预览确认后采用', 'success')
    } else {
      lyricsCandidate.value = null
      showToast(res.data?.message || '未找到匹配的歌词', 'error')
    }
  } catch (error) {
    console.error('预览刮削歌词失败:', error)
    showToast('歌词刮削请求失败，请稍后重试', 'error')
  } finally {
    scrapeLoading.value = false
    scrapeLyricsLoading.value = false
  }
}

const applyLyricsCandidate = () => {
  if (!lyricsCandidate.value) return
  form.value.lyrics = lyricsCandidate.value.lyrics
  lyricsCandidate.value = null
  showToast('已填入编辑框，点击右上角「保存」正式替换', 'info')
}

const revertLyrics = () => {
  form.value.lyrics = originalLyrics.value
}

watch(() => props.modelValue, async (val) => {
  dialogVisible.value = val
  if (val && props.track) {
    coverCandidates.value = []
    lyricsCandidate.value = null
    coverFile.value = null
    if (coverLocalBlobUrl.value) {
      URL.revokeObjectURL(coverLocalBlobUrl.value)
      coverLocalBlobUrl.value = ''
    }

    if (props.track.id === player.currentTrack?.id && player.currentTrackDetail) {
      form.value = {
        title: player.currentTrackDetail.title || props.track.title || '',
        artist_name: player.currentTrackDetail.artist_name || props.track.artist_name || '',
        album_title: player.currentTrackDetail.album_title || props.track.album_title || '',
        lyrics: player.currentTrackDetail.lyrics || ''
      }
      coverPreview.value = player.currentTrackDetail.track_cover || props.track.track_cover || ''
    } else {
      form.value = {
        title: props.track.title || '',
        artist_name: props.track.artist_name || '',
        album_title: props.track.album_title || '',
        lyrics: ''
      }
      coverPreview.value = props.track.track_cover || ''
      if (props.track.id) {
        try {
          const res = await request.get(`/tracks/${props.track.id}/`)
          if (res.data.lyrics) {
            form.value.lyrics = res.data.lyrics
          }
          if (res.data.track_cover) {
            coverPreview.value = res.data.track_cover
          }
        } catch (error) {
          console.error('获取歌曲详情失败:', error)
        }
      }
    }
    originalCover.value = coverPreview.value
    originalLyrics.value = form.value.lyrics
  }
})

watch(dialogVisible, (val) => {
  emit('update:modelValue', val)
})

const selectFile = () => {
  fileInput.value?.click()
}

const handleCoverSelect = (event) => {
  const file = event.target.files?.[0]
  if (file) {
    if (coverLocalBlobUrl.value) URL.revokeObjectURL(coverLocalBlobUrl.value)
    coverFile.value = file
    const localUrl = URL.createObjectURL(file)
    coverLocalBlobUrl.value = localUrl
    coverPreview.value = localUrl
    coverCandidates.value = []
  }
}

const handleClose = () => {
  dialogVisible.value = false
  coverCandidates.value = []
  lyricsCandidate.value = null
  if (coverLocalBlobUrl.value) {
    URL.revokeObjectURL(coverLocalBlobUrl.value)
    coverLocalBlobUrl.value = ''
  }
  if (fileInput.value) {
    fileInput.value.value = ''
  }
}

const handleSave = async () => {
  if (!props.track) return

  saving.value = true
  try {
    const formData = new FormData()
    formData.append('title', form.value.title)
    formData.append('artist_name', form.value.artist_name)
    formData.append('album_title', form.value.album_title)
    formData.append('lyrics', form.value.lyrics)

    if (coverFile.value) {
      formData.append('cover_upload', coverFile.value)
    }

    const res = await request.patch(`/tracks/${props.track.id}/`, formData, {
      headers: {
        'Content-Type': 'multipart/form-data'
      }
    })

    if (res.data.success === false) {
      const errorMsg = res.data.errors?.join('\n') || res.data.message || '保存失败'
      showToast(errorMsg, 'error')
      return
    }

    // 刷新最新封面路径（带缓存破坏参数确保界面立即可见新封面）
    let freshCover = res.data?.track_cover || coverPreview.value || props.track.track_cover
    if (coverFile.value && freshCover && !freshCover.startsWith('data:') && !freshCover.startsWith('blob:')) {
      freshCover = `${freshCover.split('?')[0]}?t=${Date.now()}`
    }

    const updatedTrack = {
      ...props.track,
      title: form.value.title,
      artist_name: form.value.artist_name,
      album_title: form.value.album_title,
      lyrics: form.value.lyrics,
      track_cover: freshCover
    }

    if (player.currentTrack && player.currentTrack.id === props.track.id) {
      player.currentTrack = { ...player.currentTrack, ...updatedTrack }
      if (player.currentTrackDetail && player.currentTrackDetail.id === props.track.id) {
        player.currentTrackDetail = { ...player.currentTrackDetail, ...updatedTrack }
      }
    }
    const playlistIndex = player.playlist.findIndex(t => t.id === props.track.id)
    if (playlistIndex !== -1) {
      player.playlist[playlistIndex] = { ...player.playlist[playlistIndex], ...updatedTrack }
    }

    emit('success', updatedTrack)
    showToast('歌曲信息已保存', 'success')
    handleClose()
  } catch (error) {
    console.error('保存失败:', error)
    showToast('保存失败，请重试', 'error')
  } finally {
    saving.value = false
  }
}
</script>

<style scoped>
.edit-modal-overlay {
  position: fixed;
  inset: 0;
  background-color: rgba(0, 0, 0, 0.42);
  -webkit-backdrop-filter: blur(20px);
  backdrop-filter: blur(20px);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 9999;
  animation: fadeIn 0.2s ease;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

.edit-modal-container {
  background-color: rgba(255, 255, 255, 0.96);
  -webkit-backdrop-filter: blur(40px);
  backdrop-filter: blur(40px);
  border-radius: 20px;
  box-shadow: 0 25px 80px rgba(0, 0, 0, 0.3), 0 0 0 1px rgba(0, 0, 0, 0.08);
  width: 92%;
  max-width: 540px;
  max-height: 88vh;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  animation: scaleIn 0.26s cubic-bezier(0.22, 1, 0.36, 1);
}

@keyframes scaleIn {
  from { transform: scale(0.94); opacity: 0; }
  to { transform: scale(1); opacity: 1; }
}

.edit-modal-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 15px 20px;
  border-bottom: 1px solid rgba(0, 0, 0, 0.06);
}

.cancel-btn {
  font-size: 15px;
  font-weight: 500;
  color: #0071e3;
  background: none;
  border: none;
  padding: 6px 0;
  cursor: pointer;
  transition: opacity 0.15s ease;
}
.cancel-btn:hover { opacity: 0.7; }

.edit-modal-title {
  font-size: 16.5px;
  font-weight: 600;
  color: #1d1d1f;
  letter-spacing: -0.2px;
  margin: 0;
}

.save-btn {
  font-size: 15px;
  font-weight: 600;
  color: #0071e3;
  background: none;
  border: none;
  padding: 6px 0;
  cursor: pointer;
  transition: opacity 0.15s ease;
}
.save-btn:hover:not(:disabled) { opacity: 0.7; }
.save-btn:disabled { opacity: 0.4; cursor: not-allowed; }

.edit-modal-body {
  flex: 1;
  overflow-y: auto;
  padding: 20px;
}

.form-section { margin-bottom: 22px; }
.form-section:last-child { margin-bottom: 0; }

.form-label {
  display: block;
  font-size: 12.5px;
  font-weight: 600;
  color: #6e6e73;
  letter-spacing: 0.3px;
  margin-bottom: 8px;
}

.form-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
}
.form-label-row .form-label { margin-bottom: 0; }

.label-with-tag {
  display: flex;
  align-items: center;
  gap: 8px;
}

.pending-tag {
  font-size: 11px;
  font-weight: 600;
  color: #ff9500;
  background: rgba(255, 149, 0, 0.12);
  padding: 1px 7px;
  border-radius: 999px;
}

.lyrics-actions,
.cover-btns {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}

.scrape-btn,
.lrc-editor-btn,
.change-cover-btn {
  font-size: 12.5px;
  font-weight: 600;
  color: #0071e3;
  background: rgba(0, 113, 227, 0.1);
  border: none;
  border-radius: 8px;
  padding: 5px 12px;
  cursor: pointer;
  transition: all 0.15s ease;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 72px;
  height: 29px;
}
.scrape-btn:hover:not(:disabled),
.lrc-editor-btn:hover,
.change-cover-btn:hover {
  background: rgba(0, 113, 227, 0.18);
}
.scrape-btn:disabled { opacity: 0.55; cursor: not-allowed; }

.revert-btn {
  font-size: 12px;
  font-weight: 500;
  color: #86868b;
  background: rgba(0, 0, 0, 0.05);
  border: none;
  border-radius: 8px;
  padding: 4px 10px;
  height: 29px;
  cursor: pointer;
  transition: all 0.15s ease;
}
.revert-btn:hover { color: #1d1d1f; background: rgba(0, 0, 0, 0.09); }

.loading-spinner {
  width: 14px;
  height: 14px;
  border: 2px solid rgba(0, 113, 227, 0.25);
  border-top-color: #0071e3;
  border-radius: 50%;
  animation: spin 0.75s linear infinite;
}
@keyframes spin { to { transform: rotate(360deg); } }

.form-item { margin-bottom: 14px; }
.form-item:last-child { margin-bottom: 0; }

.form-input {
  width: 100%;
  height: 42px;
  padding: 0 14px;
  font-size: 15px;
  color: #1d1d1f;
  background-color: #f2f2f7;
  border: 1px solid transparent;
  border-radius: 11px;
  outline: none;
  transition: all 0.2s ease;
}
.form-input::placeholder { color: #86868b; }
.form-input:focus {
  background-color: #ffffff;
  border-color: rgba(0, 113, 227, 0.55);
  box-shadow: 0 0 0 3px rgba(0, 113, 227, 0.12);
}

.form-textarea {
  width: 100%;
  padding: 12px 14px;
  font-size: 14px;
  color: #1d1d1f;
  background-color: #f2f2f7;
  border: 1px solid transparent;
  border-radius: 11px;
  outline: none;
  resize: vertical;
  min-height: 120px;
  transition: all 0.2s ease;
  line-height: 1.55;
}
.form-textarea::placeholder { color: #86868b; }
.form-textarea:focus {
  background-color: #ffffff;
  border-color: rgba(0, 113, 227, 0.55);
  box-shadow: 0 0 0 3px rgba(0, 113, 227, 0.12);
}

/* 刮削预览卡片 */
.preview-card {
  background-color: #f5f5f7;
  border: 1px solid rgba(0, 113, 227, 0.22);
  border-radius: 14px;
  padding: 12px;
  margin-bottom: 12px;
}

.preview-card-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
  margin-bottom: 10px;
}

.preview-meta {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  flex: 1;
}

.preview-badge {
  font-size: 11px;
  font-weight: 600;
  color: #0071e3;
  background: rgba(0, 113, 227, 0.12);
  padding: 2px 8px;
  border-radius: 999px;
  flex-shrink: 0;
}

.preview-title {
  font-size: 12px;
  color: #6e6e73;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.preview-dismiss {
  font-size: 12px;
  font-weight: 500;
  color: #6e6e73;
  background: rgba(0, 0, 0, 0.06);
  border: none;
  border-radius: 8px;
  padding: 4px 10px;
  cursor: pointer;
}
.preview-dismiss:hover { color: #1d1d1f; }

.preview-apply {
  font-size: 12px;
  font-weight: 600;
  color: #ffffff;
  background: #0071e3;
  border: none;
  border-radius: 8px;
  padding: 4px 11px;
  cursor: pointer;
}
.preview-apply:hover { background: #0062cc; }

.preview-lyrics-box {
  margin: 0;
  max-height: 150px;
  overflow-y: auto;
  background: #ffffff;
  border-radius: 10px;
  padding: 10px 12px;
  font-size: 12px;
  line-height: 1.55;
  color: #1d1d1f;
  white-space: pre-wrap;
  word-break: break-word;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
}

.cover-candidates-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 10px;
}

.candidate-thumb {
  position: relative;
  aspect-ratio: 1 / 1;
  border-radius: 10px;
  overflow: hidden;
  padding: 0;
  border: 2px solid transparent;
  background: #e5e5ea;
  cursor: pointer;
  transition: transform 0.16s ease, border-color 0.16s ease, box-shadow 0.16s ease;
}
.candidate-thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}
.candidate-thumb.is-selected {
  border-color: #0071e3;
  box-shadow: 0 0 0 2px rgba(0, 113, 227, 0.2);
  transform: scale(1.02);
}
.candidate-src {
  position: absolute;
  left: 4px;
  bottom: 4px;
  font-size: 10px;
  font-weight: 600;
  color: #ffffff;
  background: rgba(0, 0, 0, 0.62);
  padding: 1px 6px;
  border-radius: 999px;
}

.preview-hint {
  margin-top: 8px;
  font-size: 11.5px;
  color: #86868b;
}

.cover-section {
  display: flex;
  gap: 16px;
  align-items: center;
}

.cover-preview {
  width: 92px;
  height: 92px;
  border-radius: 12px;
  overflow: hidden;
  background-color: #f2f2f7;
  border: 1px solid rgba(0, 0, 0, 0.06);
  box-shadow: 0 4px 12px rgba(0, 0, 0, 0.08);
  flex-shrink: 0;
}
.cover-preview img { width: 100%; height: 100%; object-fit: cover; }

.cover-placeholder {
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #b0b0b5;
}
.placeholder-icon { width: 34px; height: 34px; }

.cover-actions { flex: 1; min-width: 0; }
.cover-tip {
  margin-top: 8px;
  font-size: 12px;
  color: #86868b;
  line-height: 1.45;
}
.file-input { display: none; }

@media (max-width: 480px) {
  .edit-modal-container { width: 95%; border-radius: 18px; }
  .cover-candidates-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
</style>
