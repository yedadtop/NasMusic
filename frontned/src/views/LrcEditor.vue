<template>
  <div class="lrc-editor-root h-screen w-full flex flex-col bg-[#f5f5f7] overflow-hidden font-sans">
    <!-- iOS 毛玻璃顶栏 -->
    <header class="ios-sticky-bar h-14 md:h-16 flex items-center justify-between px-3 md:px-6 shrink-0 z-20 gap-2">
      <div class="flex items-center flex-1 min-w-0 gap-2.5">
        <!-- 移动端抽屉入口 -->
        <button
          type="button"
          class="md:hidden w-9 h-9 rounded-full bg-[#f2f2f7] text-[#1d1d1f] flex items-center justify-center active:scale-90 transition shrink-0 cursor-pointer"
          @click="sidebarDrawer = true"
          title="工具与原始文本"
        >
          <el-icon><Operation /></el-icon>
        </button>

        <!-- 当前编辑曲目胶囊 -->
        <div
          v-if="track"
          class="inline-flex items-center gap-2.5 bg-[#f2f2f7] pl-1.5 pr-3.5 py-1 rounded-full max-w-full min-w-0 border border-black/[0.05]"
        >
          <img
            :src="track.track_cover || DEFAULT_TRACK_COVER"
            alt=""
            @error="$event.target.src = DEFAULT_TRACK_COVER"
            class="w-7 h-7 rounded-full object-cover shrink-0 bg-gray-200"
          />
          <span class="text-[12.5px] md:text-[13.5px] font-medium text-[#1d1d1f] truncate">
            {{ track.title }}
            <span class="text-[#86868b] font-normal"> · {{ (track.all_artists || []).join('/') || track.artist_name || '未知歌手' }}</span>
          </span>
        </div>
      </div>

      <div class="flex items-center gap-2 md:gap-3 shrink-0">
        <!-- PC端：简约快捷键提示 -->
        <div class="hidden xl:flex items-center gap-3 text-xs text-[#6e6e73] bg-[#f2f2f7] px-3.5 py-1.5 rounded-full border border-black/[0.04]">
          <span class="flex items-center gap-1.5">
            <kbd class="lrc-kbd">Space</kbd>
            播放/暂停
          </span>
          <span class="w-px h-3.5 bg-black/10"></span>
          <span class="flex items-center gap-1.5">
            <kbd class="lrc-kbd lrc-kbd-accent">Enter</kbd>
            打点跳下行
          </span>
          <el-popover placement="bottom" :width="270" trigger="click">
            <template #reference>
              <el-icon class="cursor-pointer text-[#86868b] hover:text-[#1d1d1f] transition-colors"><QuestionFilled /></el-icon>
            </template>
            <div class="text-sm">
              <div class="font-semibold text-[#1d1d1f] mb-3 pb-2 border-b border-black/[0.08]">键盘快捷键</div>
              <div class="space-y-2 text-[13px] text-[#6e6e73]">
                <div class="flex items-center justify-between"><span>播放 / 暂停</span><kbd class="lrc-kbd">Space</kbd></div>
                <div class="flex items-center justify-between"><span>打点并跳下行</span><kbd class="lrc-kbd lrc-kbd-accent">Enter</kbd></div>
                <div class="flex items-center justify-between"><span>快退 / 快进</span><kbd class="lrc-kbd">1 / 2 / 3 / 4</kbd></div>
                <div class="flex items-center justify-between"><span>0.5x ~ 2.0x 倍速</span><kbd class="lrc-kbd">Q / W / E / R</kbd></div>
              </div>
            </div>
          </el-popover>
        </div>

        <!-- PC端时间偏移微调 -->
        <div class="hidden md:flex items-center gap-1.5 bg-[#f2f2f7] px-2.5 py-1 rounded-full border border-black/[0.04]">
          <span class="text-xs font-medium text-[#86868b]">偏移</span>
          <el-input-number v-model="timeOffsetMs" :min="0" :max="5000" :step="10" size="small" controls-position="right" class="w-20" />
          <span class="text-[11px] font-mono text-[#86868b]">ms</span>
        </div>

        <!-- 黑夜模式切换 -->
        <button
          type="button"
          @click="theme.toggleDark()"
          class="w-9 h-9 rounded-full bg-[#f2f2f7] hover:bg-[#e5e5ea] text-[#1d1d1f] flex items-center justify-center active:scale-90 transition cursor-pointer shrink-0"
          :title="theme.isDark.value ? '切换浅色模式' : '切换黑夜模式'"
        >
          <Icon :icon="theme.isDark.value ? 'mdi:weather-sunny' : 'mdi:weather-night'" class="w-4 h-4" />
        </button>

        <!-- 导出 LRC -->
        <button
          type="button"
          :disabled="exporting"
          @click="exportLyrics"
          class="inline-flex items-center gap-1.5 px-3.5 md:px-4 h-9 rounded-full text-[13px] font-semibold bg-[#34c759]/12 text-[#34c759] hover:bg-[#34c759] hover:text-white active:scale-95 transition cursor-pointer disabled:opacity-50"
        >
          <el-icon><Download /></el-icon>
          <span>{{ isMobile ? '导出' : '导出 LRC' }}</span>
        </button>

        <!-- 保存并同步 -->
        <button
          v-if="hasToken"
          type="button"
          :disabled="saving"
          @click="saveLyrics"
          class="inline-flex items-center gap-1.5 px-4 md:px-5 h-9 rounded-full text-[13px] font-semibold bg-[#0071e3] hover:bg-[#0062cc] text-white active:scale-95 transition shadow-xs cursor-pointer disabled:opacity-50"
        >
          <el-icon><Check /></el-icon>
          <span>{{ saving ? '保存中...' : isMobile ? '保存' : '保存并同步' }}</span>
        </button>
      </div>
    </header>

    <main class="flex-1 flex overflow-hidden relative">
      <!-- 移动端抽屉遮罩层 -->
      <div
        v-if="isMobile && sidebarDrawer"
        @click="sidebarDrawer = false"
        class="fixed inset-0 bg-black/45 z-20 backdrop-blur-sm transition-opacity"
      ></div>

      <!-- 左侧工具与原始文本栏 -->
      <aside
        :class="[
          'lrc-sidebar bg-[#f5f5f7] flex flex-col shrink-0 transition-transform duration-300 z-30',
          isMobile
            ? 'fixed inset-y-0 left-0 w-[86%] max-w-[340px] shadow-2xl transform ' + (sidebarDrawer ? 'translate-x-0' : '-translate-x-full')
            : 'w-80 lg:w-96 border-r border-black/[0.06] relative translate-x-0'
        ]"
      >
        <!-- 移动端抽屉头部 -->
        <div v-if="isMobile" class="flex justify-between items-center px-4 py-3.5 border-b border-black/[0.06] shrink-0">
          <span class="font-semibold text-[15px] text-[#1d1d1f]">工具与原始文本</span>
          <button
            type="button"
            class="w-7 h-7 rounded-full bg-[#e5e5ea] text-[#6e6e73] flex items-center justify-center cursor-pointer"
            @click="sidebarDrawer = false"
          >
            <el-icon><Close /></el-icon>
          </button>
        </div>

        <div class="flex-1 flex flex-col gap-3.5 p-3.5 md:p-4 overflow-hidden min-h-0">
          <!-- 移动端偏移量卡片 -->
          <div v-if="isMobile" class="lrc-card bg-white rounded-[16px] px-4 py-3 border border-black/[0.05] flex items-center justify-between shrink-0">
            <span class="text-[14px] font-medium text-[#1d1d1f]">打点提前偏移</span>
            <div class="flex items-center gap-1.5">
              <el-input-number v-model="timeOffsetMs" :min="0" :max="5000" :step="10" size="small" controls-position="right" class="w-24" />
              <span class="text-xs font-mono text-[#86868b]">ms</span>
            </div>
          </div>

          <!-- PC端音频播放控制卡片 -->
          <div v-if="!isMobile" class="lrc-card bg-white rounded-[18px] p-4 border border-black/[0.05] shadow-[0_1px_10px_rgba(0,0,0,0.03)] shrink-0">
            <div class="w-full mb-3">
              <el-slider v-model="currentTime" :max="duration" :format-tooltip="formatTime" @change="seekAudio" size="small" class="w-full" />
              <div class="flex justify-between items-center mt-1">
                <span class="text-xs font-mono font-semibold text-[#1d1d1f] tabular-nums">{{ formatTime(currentTime) }}</span>
                <span class="text-xs font-mono text-[#86868b] tabular-nums">{{ formatTime(duration) }}</span>
              </div>
            </div>

            <div class="flex items-center justify-center gap-2 w-full">
              <button type="button" @click="seekRelative(-5)" title="快退 5 秒 (1)" class="lrc-seek-btn">-5s</button>
              <button type="button" @click="seekRelative(-1)" title="快退 1 秒 (2)" class="lrc-seek-btn">-1s</button>

              <button
                type="button"
                @click="togglePlay"
                class="w-12 h-12 mx-1 flex items-center justify-center rounded-full bg-[#0071e3] hover:bg-[#0062cc] text-white shadow-md active:scale-95 transition shrink-0 cursor-pointer"
              >
                <svg v-if="!isPlaying" class="w-6 h-6 ml-0.5" fill="currentColor" viewBox="0 0 24 24"><path d="M8 5v14l11-7z"/></svg>
                <svg v-else class="w-6 h-6" fill="currentColor" viewBox="0 0 24 24"><path d="M6 4h4v16H6V4zm8 0h4v16h-4V4z"/></svg>
              </button>

              <button type="button" @click="seekRelative(1)" title="快进 1 秒 (3)" class="lrc-seek-btn">+1s</button>
              <button type="button" @click="seekRelative(5)" title="快进 5 秒 (4)" class="lrc-seek-btn">+5s</button>
            </div>

            <!-- 倍速控制：iOS 分段 + 微调 -->
            <div class="mt-4 pt-3.5 border-t border-black/[0.06] flex flex-col items-center gap-2.5">
              <div class="ios-segmented w-full justify-between">
                <button
                  v-for="r in [0.5, 1.0, 1.5, 2.0]"
                  :key="r"
                  type="button"
                  @click="setPlaybackRate(r)"
                  class="ios-segmented-item flex-1 text-center font-mono"
                  :class="{ 'is-active': playbackRate === r }"
                >
                  {{ r }}x
                </button>
              </div>
              <div class="flex items-center gap-2 text-xs text-[#86868b]">
                <button type="button" @click="adjustPlaybackRate(-0.1)" class="w-7 h-7 rounded-lg bg-[#f2f2f7] hover:bg-[#e5e5ea] text-[#1d1d1f] flex items-center justify-center cursor-pointer">
                  <el-icon><Minus /></el-icon>
                </button>
                <span class="font-mono font-semibold text-[#1d1d1f] w-14 text-center tabular-nums">{{ playbackRate.toFixed(1) }}x</span>
                <button type="button" @click="adjustPlaybackRate(0.1)" class="w-7 h-7 rounded-lg bg-[#f2f2f7] hover:bg-[#e5e5ea] text-[#1d1d1f] flex items-center justify-center cursor-pointer">
                  <el-icon><Plus /></el-icon>
                </button>
              </div>
            </div>
          </div>

          <!-- 原始文本输入卡片 -->
          <div class="lrc-card flex-1 bg-white rounded-[18px] p-4 border border-black/[0.05] shadow-[0_1px_10px_rgba(0,0,0,0.03)] flex flex-col min-h-0">
            <div class="flex justify-between items-center mb-2.5 shrink-0">
              <h3 class="font-semibold text-[14px] text-[#1d1d1f] flex items-center gap-1.5">
                <el-icon class="text-[#0071e3]"><Document /></el-icon>
                <span>原始文本</span>
              </h3>
              <button
                type="button"
                @click="handleParse"
                class="px-3 py-1 rounded-full text-xs font-semibold bg-[#0071e3]/10 text-[#0071e3] hover:bg-[#0071e3]/18 active:scale-95 transition cursor-pointer"
              >
                <span class="hidden sm:inline">解析到时间轴 →</span>
                <span class="sm:hidden">解析 →</span>
              </button>
            </div>
            <el-input
              v-model="rawText"
              type="textarea"
              class="flex-1 custom-textarea h-full"
              placeholder="粘贴纯文本或 LRC 歌词，点击上方解析..."
              resize="none"
              @paste="handlePaste"
            />
          </div>
        </div>
      </aside>

      <!-- 右侧：歌词打点主轨道区 -->
      <section class="lrc-stage flex-1 flex flex-col relative min-w-0 bg-white">
        <!-- 吸顶毛玻璃轨道工具栏 -->
        <div class="ios-sticky-bar px-3 md:px-7 py-2.5 flex flex-wrap justify-between items-center gap-2 sticky top-0 z-10">
          <div class="flex items-center gap-2">
            <button
              type="button"
              @click="addLine"
              class="inline-flex items-center gap-1 px-3 py-1.5 rounded-full text-xs font-semibold bg-[#0071e3]/10 text-[#0071e3] hover:bg-[#0071e3]/18 active:scale-95 transition cursor-pointer"
            >
              <el-icon><Plus /></el-icon>
              <span>新增行</span>
            </button>
            <button
              type="button"
              @click="resetTimes"
              class="hidden sm:inline-flex items-center gap-1 px-3 py-1.5 rounded-full text-xs font-semibold bg-[#ff3b30]/10 text-[#ff3b30] hover:bg-[#ff3b30]/18 active:scale-95 transition cursor-pointer"
            >
              <el-icon><RefreshLeft /></el-icon>
              <span>重置时间</span>
            </button>
          </div>

          <div class="flex items-center gap-3 md:gap-4">
            <el-tooltip content="开启后，中文歌词将作为翻译，自动与上一句原文时间对齐" placement="bottom">
              <div class="flex items-center gap-1.5">
                <el-switch v-model="chineseAsTranslation" size="small" />
                <span class="text-xs font-medium text-[#6e6e73]">中英翻译</span>
              </div>
            </el-tooltip>

            <span class="text-xs font-medium text-[#86868b] bg-[#f2f2f7] px-2.5 py-0.5 rounded-full hidden md:inline tabular-nums">
              {{ lyrics.filter(l => !l.deleted).length }} 行
            </span>

            <div class="flex items-center gap-1.5">
              <el-switch v-model="autoScroll" size="small" />
              <span class="text-xs font-medium text-[#6e6e73]">跟随预览</span>
            </div>
          </div>
        </div>

        <!-- 歌词打点列表 -->
        <div class="flex-1 overflow-y-auto px-3 py-3 md:px-7 md:py-5 custom-scrollbar" ref="lrcListRef">
          <div v-if="lyrics.length === 0" class="h-full flex flex-col items-center justify-center text-[#86868b] p-6 text-center">
            <el-icon class="text-5xl mb-3 opacity-30"><Document /></el-icon>
            <p class="text-sm md:text-base font-medium">请先在左侧粘贴歌词并点击「解析到时间轴」</p>
          </div>

          <div class="max-w-4xl mx-auto space-y-2">
            <div
              v-for="(item, index) in lyrics"
              :key="index"
              :ref="el => { if (el) lineRefs[index] = el }"
              @click="setEditIndex(index, false)"
              class="lrc-row group flex items-start p-2.5 md:p-3 rounded-[15px] transition-all duration-150 border cursor-pointer"
              :class="editIndex === index
                ? 'lrc-row-active border-[#0071e3] bg-[#0071e3]/[0.06] shadow-xs'
                : item.deleted
                  ? 'bg-[#f2f2f7] border-transparent opacity-40'
                  : 'bg-[#f5f5f7]/70 border-transparent hover:bg-[#f2f2f7]'"
            >
              <!-- 等宽时间戳徽章 -->
              <div class="w-16 md:w-24 shrink-0 flex items-center justify-center md:justify-start pt-0.5">
                <button
                  type="button"
                  class="font-mono text-xs md:text-[13px] px-2 py-1 rounded-[8px] transition-colors select-none tabular-nums cursor-pointer"
                  :class="item.deleted
                    ? 'text-[#86868b] cursor-not-allowed'
                    : editIndex === index
                      ? 'bg-[#0071e3] text-white font-semibold'
                      : 'bg-white text-[#6e6e73] border border-black/[0.06] hover:text-[#1d1d1f]'"
                  @click.stop="!item.deleted && setEditIndex(index, true)"
                >
                  {{ item.timeStr }}
                </button>
              </div>

              <!-- 中间歌词 + 翻译区 -->
              <div class="flex-1 flex flex-col min-w-0">
                <div class="w-full px-2 md:px-3 min-w-0 flex items-center gap-2">
                  <input
                    :value="chineseAsTranslation ? item.text : (item.text || item.translation)"
                    :disabled="item.deleted"
                    class="w-full md:flex-1 bg-transparent border-none outline-none text-[15px] md:text-[16px] leading-snug placeholder-[#b0b0b5]"
                    :class="playingIndex === index ? 'font-semibold text-[#0071e3]' : 'text-[#1d1d1f]'"
                    @focus="setEditIndex(index, false)"
                    @click.stop
                    @input="e => item.text = e.target.value"
                    placeholder="在此输入歌词..."
                  />

                  <!-- PC端并排翻译框 -->
                  <div v-if="chineseAsTranslation && !isMobile" class="flex items-center gap-1.5 min-w-[190px] max-w-56 shrink-0">
                    <span class="text-[11px] font-semibold text-[#86868b] shrink-0">译</span>
                    <input
                      v-model="item.translation"
                      :disabled="item.deleted"
                      class="flex-1 bg-white border border-black/[0.08] rounded-[8px] px-2.5 py-1 text-[13px] outline-none focus:border-[#0071e3] text-[#1d1d1f] placeholder-[#b0b0b5] min-w-0"
                      @focus="setEditIndex(index, false)"
                      @click.stop
                      placeholder="翻译..."
                    />
                  </div>
                </div>

                <!-- 移动端独立翻译行 -->
                <div v-if="chineseAsTranslation && isMobile" class="w-full px-2 mt-1.5">
                  <div class="flex items-center gap-2 bg-white rounded-[9px] px-2.5 py-1.5 border border-black/[0.06]">
                    <span class="text-[11px] font-semibold text-[#0071e3] shrink-0">译</span>
                    <input
                      v-model="item.translation"
                      :disabled="item.deleted"
                      class="flex-1 bg-transparent border-none outline-none text-[13px] text-[#1d1d1f] placeholder-[#b0b0b5] min-w-0"
                      @focus="setEditIndex(index, false)"
                      @click.stop
                      placeholder="翻译..."
                    />
                  </div>
                </div>

                <div v-if="!chineseAsTranslation && isMobile && !item.text && item.translation" class="w-full px-2 mt-1">
                  <div class="text-[13px] text-[#86868b] italic">{{ item.translation }}</div>
                </div>
              </div>

              <!-- 右侧快捷操作 -->
              <div
                class="flex items-center gap-1 shrink-0 opacity-100 md:opacity-0 md:group-hover:opacity-100 transition-opacity ml-1"
                :class="{ 'md:opacity-100': editIndex === index }"
              >
                <button
                  v-if="!item.deleted"
                  type="button"
                  @click.stop="previewLine(item.time)"
                  class="w-7 h-7 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#0071e3] hover:bg-black/[0.06] transition cursor-pointer"
                  title="从此行试听"
                >
                  <el-icon><VideoPlay /></el-icon>
                </button>
                <button
                  v-if="item.deleted"
                  type="button"
                  @click.stop="lyrics[index].deleted = false"
                  class="w-7 h-7 rounded-full flex items-center justify-center text-[#ff9500] hover:bg-[#ff9500]/12 transition cursor-pointer"
                  title="恢复该行"
                >
                  <el-icon><RefreshLeft /></el-icon>
                </button>
                <button
                  v-else
                  type="button"
                  @click.stop="deleteLine(index)"
                  class="w-7 h-7 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#ff3b30] hover:bg-[#ff3b30]/10 transition cursor-pointer"
                  title="删除该行"
                >
                  <el-icon><Delete /></el-icon>
                </button>
              </div>
            </div>
          </div>

          <div class="h-40 md:h-72 w-full flex items-center justify-center text-[#b0b0b5] text-xs tracking-widest uppercase">
            End of Track
          </div>
        </div>

        <!-- 移动端底部毛玻璃打点栏 -->
        <div v-if="isMobile" class="ios-sticky-bar shrink-0 border-t border-black/[0.06] flex flex-col z-20 pb-safe">
          <div class="px-4 pt-2">
            <el-slider v-model="currentTime" :max="duration" size="small" @change="seekAudio" :show-tooltip="false" class="mobile-slider" />
            <div class="flex justify-between text-[11px] text-[#86868b] mt-0.5 font-mono tabular-nums">
              <span>{{ formatTime(currentTime) }}</span>
              <span>{{ formatTime(duration) }}</span>
            </div>
          </div>
          <div class="flex items-center px-4 pb-3 pt-2 gap-2.5">
            <button
              type="button"
              @click="togglePlay"
              class="w-11 h-11 shrink-0 bg-[#f2f2f7] text-[#0071e3] rounded-full flex items-center justify-center active:scale-90 transition cursor-pointer"
            >
              <el-icon size="22"><component :is="isPlaying ? VideoPause : VideoPlay" /></el-icon>
            </button>
            <button
              type="button"
              @click="seekRelative(-1)"
              class="w-11 h-11 shrink-0 bg-[#f2f2f7] text-[#1d1d1f] rounded-full flex items-center justify-center active:scale-90 transition font-semibold text-xs cursor-pointer"
            >
              -1s
            </button>
            <button
              type="button"
              @click="seekRelative(1)"
              class="w-11 h-11 shrink-0 bg-[#f2f2f7] text-[#1d1d1f] rounded-full flex items-center justify-center active:scale-90 transition font-semibold text-xs cursor-pointer"
            >
              +1s
            </button>
            <button
              type="button"
              @click.stop="stampTime"
              class="flex-1 h-11 bg-[#0071e3] hover:bg-[#0062cc] text-white rounded-[13px] flex items-center justify-center gap-1 shadow-sm active:scale-[0.98] transition font-semibold text-[15px] cursor-pointer"
            >
              <el-icon class="text-lg"><Location /></el-icon>
              <span>打点 · 下一行</span>
            </button>
          </div>
        </div>
      </section>
    </main>

    <audio
      ref="audioRef"
      :src="audioStreamUrl"
      @timeupdate="onTimeUpdate"
      @loadedmetadata="onMetadataLoaded"
      @ended="isPlaying = false"
    ></audio>

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, onMounted, onUnmounted, computed, nextTick, watch } from 'vue'
import { useRoute } from 'vue-router'
import { Icon } from '@iconify/vue'
import AppleToast from '../components/AppleToast.vue'
import { Check, VideoPlay, VideoPause, RefreshLeft, Document, Plus, Minus, Delete, Operation, Close, Location, QuestionFilled, Download } from '@element-plus/icons-vue'
import request, { STREAM_BASE_URL } from '../api'
import { useTokenExists } from '../composables/useTokenExists'
import { useTheme } from '../composables/useTheme'
import { usePlayerStore } from '../stores/player'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const hasToken = useTokenExists()
const theme = useTheme()
const route = useRoute()
const playerStore = usePlayerStore()

const track = ref(null)
const audioRef = ref(null)
const rawText = ref('')
const lyrics = ref([])
const isPlaying = ref(false)
const currentTime = ref(0)
const duration = ref(0)
const saving = ref(false)
const exporting = ref(false)

const isMobile = ref(window.innerWidth < 768)
const sidebarDrawer = ref(false)

const handleResize = () => {
  isMobile.value = window.innerWidth < 768
  if (!isMobile.value) {
    sidebarDrawer.value = false
  }
}

const editIndex = ref(-1)
const playingIndex = ref(-1)
const playbackRate = ref(1.0)
const deletedLines = ref([])
const timeOffsetMs = ref(251)
const autoScroll = ref(false)
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')
const chineseAsTranslation = ref(false)

const showToast = (message, type = 'success') => {
  toastVisible.value = false
  toastMessage.value = message
  toastType.value = type
  setTimeout(() => { toastVisible.value = true }, 50)
}

const handlePaste = (e) => {
  const pastedText = e.clipboardData?.getData('text') || ''
  const lines = pastedText.split('\n').filter(line => line.trim() !== '')
  const filteredText = lines.join('\n')
  rawText.value = rawText.value + filteredText
  e.preventDefault()
}

const lrcListRef = ref(null)
const lineRefs = ref([])

const audioStreamUrl = computed(() => {
  return track.value ? `${STREAM_BASE_URL}/stream/${track.value.id}/` : ''
})

const loadTrackData = async () => {
  const trackId = route.query.id
  if (!trackId) {
    showToast('缺少歌曲 ID 参数', 'error')
    return
  }
  try {
    const res = await request.get(`/tracks/${trackId}/`)
    track.value = res.data
    rawText.value = track.value.lyrics || ''
    if (rawText.value.includes('[')) {
      parseRawText()
    }
  } catch (error) {
    showToast('获取歌曲信息失败', 'error')
  }
}

const isChineseText = (text = '') => /[\u4e00-\u9fa5]/.test(text)

const repairBilingualEntries = (entries) => {
  const result = []
  let lastOriginalIndex = -1

  entries.forEach((entry) => {
    if (!entry.isChinese) {
      result.push(createLyricLine({
        time: entry.time,
        timeStr: entry.timeStr,
        text: entry.content
      }))
      lastOriginalIndex = result.length - 1
      return
    }

    if (lastOriginalIndex >= 0 && !result[lastOriginalIndex].translation) {
      result[lastOriginalIndex].translation = entry.content
      result[lastOriginalIndex].translationTime = entry.time
      result[lastOriginalIndex].translationTimeStr = entry.timeStr
      return
    }

    result.push(createLyricLine({
      time: entry.time,
      timeStr: entry.timeStr,
      text: entry.content
    }))
  })

  return result
}

const createLyricLine = ({ time, timeStr, text = '', translation = '', translationTime = null, translationTimeStr = '' }) => ({
  time,
  timeStr,
  text,
  translation,
  translationTime,
  translationTimeStr,
  deleted: false
})

const parseRawText = () => {
  if (!rawText.value.trim()) return
  lineRefs.value = []
  const lines = rawText.value.split('\n')
  const parsedEntries = []

  for (const line of lines) {
    const trimmed = line.trim()
    if (!trimmed) continue

    const match = trimmed.match(/^\[(\d{2}:\d{2}(?::\d{2}(?:\.\d{2,3})?|\.\d{2,3}))\](.*)/)
    if (match) {
      const time = strToSeconds(match[1])
      const timeStr = match[1]
      const content = match[2].trim()

      if (content) {
        parsedEntries.push({
          time,
          timeStr,
          content,
          isChinese: isChineseText(content)
        })
      }
    } else {
      parsedEntries.push({
        time: 0,
        timeStr: '00:00.00',
        content: trimmed,
        isChinese: isChineseText(trimmed)
      })
    }
  }

  if (chineseAsTranslation.value) {
    lyrics.value = repairBilingualEntries(parsedEntries)
  } else {
    lyrics.value = parsedEntries.map(entry => createLyricLine({
      time: entry.time,
      timeStr: entry.timeStr,
      text: entry.content
    }))
  }

  editIndex.value = 0
  showToast('解析完成！', 'success')
}

const handleParse = () => {
  parseRawText()
  if (isMobile.value) {
    sidebarDrawer.value = false
  }
}

const formatTime = (seconds) => {
  if (isNaN(seconds)) return '00:00.00'
  const hours = Math.floor(seconds / 3600)
  const mins = Math.floor((seconds % 3600) / 60).toString().padStart(2, '0')
  const secs = Math.floor(seconds % 60).toString().padStart(2, '0')
  const ms = Math.floor((seconds % 1) * 100).toString().padStart(2, '0')
  return hours > 0 ? `${hours}:${mins}:${secs}.${ms}` : `${mins}:${secs}.${ms}`
}

const strToSeconds = (str) => {
  const parts = str.split(':')
  if (parts.length === 3) {
    if (parts[2].includes('.')) {
      return parseFloat(parts[0]) * 3600 + parseFloat(parts[1]) * 60 + parseFloat(parts[2])
    }
    return parseFloat(parts[0]) * 60 + parseFloat(parts[1]) + parseFloat(parts[2]) / 100
  }
  if (parts.length === 2) {
    return parseFloat(parts[0]) * 60 + parseFloat(parts[1])
  }
  return 0
}

const togglePlay = () => {
  if (!audioRef.value) return
  isPlaying.value ? audioRef.value.pause() : audioRef.value.play()
  isPlaying.value = !isPlaying.value

  if (document.activeElement && document.activeElement.tagName === 'BUTTON') {
    document.activeElement.blur()
  }
}

const seekAudio = (val) => {
  if (audioRef.value) audioRef.value.currentTime = val
}

const seekRelative = (delta) => {
  if (!audioRef.value) return
  const newTime = Math.max(0, Math.min(duration.value, audioRef.value.currentTime + delta))
  audioRef.value.currentTime = newTime
  currentTime.value = newTime
}

const adjustPlaybackRate = (delta) => {
  const newRate = Math.max(0.1, Math.min(2.0, playbackRate.value + delta))
  playbackRate.value = parseFloat(newRate.toFixed(1))
  if (audioRef.value) audioRef.value.playbackRate = playbackRate.value
}

const setPlaybackRate = (rate) => {
  playbackRate.value = rate
  if (audioRef.value) audioRef.value.playbackRate = rate
}

const onMetadataLoaded = () => {
  duration.value = audioRef.value.duration
}

const setEditIndex = (index, blurInputs = true) => {
  if (blurInputs) {
    const active = document.activeElement
    if (active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA')) active.blur()
  }
  editIndex.value = index
}

const onTimeUpdate = () => {
  if (!audioRef.value) return
  currentTime.value = audioRef.value.currentTime

  if (!autoScroll.value) return

  const index = lyrics.value.findIndex((l, i) => {
    const next = lyrics.value[i + 1]
    return currentTime.value >= l.time && (!next || currentTime.value < next.time)
  })

  if (index !== -1 && playingIndex.value !== index) {
    playingIndex.value = index
    scrollToLine(playingIndex.value)
  }
}

const scrollToLine = (index) => {
  nextTick(() => {
    const el = lineRefs.value[index]
    if (el && lrcListRef.value) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' })
    }
  })
}

const stampTime = () => {
  if (!audioRef.value || editIndex.value === -1 || editIndex.value >= lyrics.value.length) return

  const rawTime = audioRef.value.currentTime
  const offsetSeconds = timeOffsetMs.value / 1000
  const time = Math.max(0, rawTime - offsetSeconds)

  const currentItem = lyrics.value[editIndex.value]

  if (chineseAsTranslation.value && !currentItem.text && currentItem.translation) {
    let prevIndex = editIndex.value - 1
    while (prevIndex >= 0 && (!lyrics.value[prevIndex].text || lyrics.value[prevIndex].deleted)) {
      prevIndex--
    }
    if (prevIndex >= 0) {
      currentItem.time = lyrics.value[prevIndex].time
      currentItem.timeStr = lyrics.value[prevIndex].timeStr
    } else {
      currentItem.time = time
      currentItem.timeStr = formatTime(time)
    }
  } else {
    currentItem.time = time
    currentItem.timeStr = formatTime(time)
  }

  const prevItem = lyrics.value[editIndex.value - 1]
  if (chineseAsTranslation.value && currentItem.text && prevItem?.translation) {
    prevItem.translationTime = currentItem.time
    prevItem.translationTimeStr = currentItem.timeStr
  }

  if (editIndex.value < lyrics.value.length - 1) {
    let nextIndex = editIndex.value + 1
    while (nextIndex < lyrics.value.length && lyrics.value[nextIndex].deleted) {
      nextIndex++
    }
    if (nextIndex < lyrics.value.length) {
      editIndex.value = nextIndex
      scrollToLine(editIndex.value)
    }
  }
}

const previewLine = (time) => {
  if (audioRef.value) {
    audioRef.value.currentTime = time
    if (!isPlaying.value) {
      audioRef.value.play()
      isPlaying.value = true
    }
  }
}

const deleteLine = (index) => {
  const line = lyrics.value[index]
  if (line && !line.deleted) {
    line.deleted = true
    deletedLines.value.push(index)
    showToast('已删除', 'success')
  }
}

const addLine = () => {
  const newLine = { time: 0, timeStr: '00:00.00', text: '', translation: '', translationTime: null, translationTimeStr: '', deleted: false }
  let insertIndex = editIndex.value >= 0 ? editIndex.value + 1 : lyrics.value.length
  if (insertIndex > lyrics.value.length) insertIndex = lyrics.value.length

  lyrics.value.splice(insertIndex, 0, newLine)
  editIndex.value = insertIndex
  scrollToLine(editIndex.value)
}

const resetTimes = () => {
  lyrics.value.forEach(l => {
    l.time = 0
    l.timeStr = '00:00.00'
    if (chineseAsTranslation.value) {
      l.translation = ''
      l.translationTime = null
      l.translationTimeStr = ''
    }
  })
  editIndex.value = 0
  showToast('时间已归零', 'success')
}

const buildLrcContent = () => {
  const validLines = lyrics.value.filter(l => !l.deleted)

  if (chineseAsTranslation.value) {
    return validLines
      .filter(l => l.text || l.translation)
      .map(l => {
        if (l.text && l.translation) {
          const translationTimeStr = l.translationTimeStr || l.timeStr
          return `[${l.timeStr}]${l.text}\n[${translationTimeStr}]${l.translation}`
        }
        return `[${l.translationTimeStr || l.timeStr}]${l.text || l.translation}`
      }).join('\n')
  }

  return validLines
    .filter(l => l.text)
    .map(l => `[${l.timeStr}]${l.text}`)
    .join('\n')
}

const exportLyrics = async () => {
  if (!track.value) return

  exporting.value = true
  try {
    const lrcContent = buildLrcContent()
    if (!lrcContent) {
      showToast('暂无可导出的歌词', 'error')
      return
    }

    const sanitize = (s) => (s || '').toString().replace(/[\\/:*?"<>|\r\n\t]/g, '_').trim()
    const artistName = (track.value.all_artists || []).join('/') || track.value.artist_name || '未知歌手'
    const fileName = `${sanitize(track.value.title)} - ${sanitize(artistName)}.lrc`

    const blob = new Blob(['\uFEFF' + lrcContent], { type: 'text/plain;charset=utf-8' })
    const url = URL.createObjectURL(blob)
    const link = document.createElement('a')
    link.href = url
    link.download = fileName
    document.body.appendChild(link)
    link.click()
    document.body.removeChild(link)
    URL.revokeObjectURL(url)

    showToast('LRC 文件已导出', 'success')
  } finally {
    exporting.value = false
  }
}

const saveLyrics = async () => {
  if (!track.value) return

  const lrcContent = buildLrcContent()

  saving.value = true
  try {
    const formData = new FormData()
    formData.append('lyrics', lrcContent)

    const res = await request.patch(`/tracks/${track.value.id}/`, formData, {
      headers: { 'Content-Type': 'multipart/form-data' }
    })

    if (res.data.success === false) {
      const errorMsg = res.data.errors?.join('\n') || res.data.message || '保存失败'
      showToast(errorMsg, 'error')
      return
    }

    showToast('歌词已同步至音频文件！', 'success')
    rawText.value = lrcContent
    deletedLines.value = []
  } catch (error) {
    showToast('保存失败，请检查网络', 'error')
  } finally {
    saving.value = false
  }
}

const handleKeyDown = (e) => {
  const activeTag = document.activeElement.tagName
  const isInput = activeTag === 'TEXTAREA' || activeTag === 'INPUT'

  if (e.code === 'Space') {
    if (!isInput) {
      e.preventDefault()
      e.stopImmediatePropagation()
      togglePlay()
    }
  }

  if (e.code === 'Enter' || e.code === 'NumpadEnter') {
    if (document.activeElement.type === 'textarea') return
    e.preventDefault()
    stampTime()
  }

  if (!isInput) {
    if (e.code === 'Digit1' || e.code === 'Numpad1') { e.preventDefault(); seekRelative(-5) }
    if (e.code === 'Digit2' || e.code === 'Numpad2') { e.preventDefault(); seekRelative(-1) }
    if (e.code === 'Digit3' || e.code === 'Numpad3') { e.preventDefault(); seekRelative(1) }
    if (e.code === 'Digit4' || e.code === 'Numpad4') { e.preventDefault(); seekRelative(5) }

    if (e.code === 'KeyQ') { e.preventDefault(); setPlaybackRate(0.5) }
    if (e.code === 'KeyW') { e.preventDefault(); setPlaybackRate(1.0) }
    if (e.code === 'KeyE') { e.preventDefault(); setPlaybackRate(1.5) }
    if (e.code === 'KeyR') { e.preventDefault(); setPlaybackRate(2.0) }
  }
}

onMounted(() => {
  window.addEventListener('resize', handleResize)
  if (playerStore.audioElement) playerStore.audioElement.pause()
  playerStore.isPlaying = false
  loadTrackData()
  window.addEventListener('keydown', handleKeyDown)
})

onUnmounted(() => {
  window.removeEventListener('resize', handleResize)
  window.removeEventListener('keydown', handleKeyDown)
  document.title = 'NasMusic'
})

watch(track, (newTrack) => {
  if (newTrack) {
    const artistName = (newTrack.all_artists || []).join('/') || newTrack.artist_name || '未知歌手'
    document.title = `编辑：${newTrack.title} - ${artistName}`
  }
})

watch(chineseAsTranslation, () => {
  if (rawText.value.trim()) {
    parseRawText()
  }
})
</script>

<style scoped>
.lrc-kbd {
  display: inline-flex;
  align-items: center;
  padding: 1px 6px;
  border-radius: 6px;
  background-color: #ffffff;
  border: 1px solid rgba(0, 0, 0, 0.08);
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
  font-weight: 600;
  color: #1d1d1f;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.04);
}
.lrc-kbd-accent {
  color: #0071e3;
  border-color: rgba(0, 113, 227, 0.25);
}

.lrc-seek-btn {
  padding: 6px 10px;
  border-radius: 10px;
  font-size: 12px;
  font-weight: 600;
  color: #1d1d1f;
  background-color: #f2f2f7;
  transition: all 0.15s ease;
  cursor: pointer;
}
.lrc-seek-btn:hover {
  background-color: #e5e5ea;
  color: #0071e3;
}
.lrc-seek-btn:active {
  transform: scale(0.95);
}

.custom-textarea :deep(.el-textarea__inner) {
  height: 100% !important;
  border-radius: 12px;
  background-color: #f2f2f7;
  border: 1px solid transparent;
  box-shadow: none !important;
  font-size: 13.5px;
  line-height: 1.6;
  padding: 12px 14px;
  color: #1d1d1f;
}
.custom-textarea :deep(.el-textarea__inner:focus) {
  background-color: #ffffff;
  border-color: rgba(0, 113, 227, 0.5);
  box-shadow: 0 0 0 3px rgba(0, 113, 227, 0.12) !important;
}

.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.12); border-radius: 20px; }

.mobile-slider :deep(.el-slider__runway) { margin: 0; }
.pb-safe { padding-bottom: env(safe-area-inset-bottom); }
</style>
