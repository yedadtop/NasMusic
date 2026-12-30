<template>
  <div class="app-shell fixed inset-0 flex flex-col bg-white text-gray-800 overflow-hidden font-sans overscroll-contain">
    <div class="flex flex-1 overflow-hidden" v-show="!isFullScreen">
      <aside class="app-sidebar hidden landscape:flex md:flex flex-col w-[68px] bg-[#f5f5f7]/90 backdrop-blur-xl border border-black/[0.05] rounded-[20px] m-2 ml-2 shrink-0 items-center py-4 gap-1.5 shadow-[0_2px_12px_rgba(0,0,0,0.03)]">
        <router-link to="/" class="sidebar-icon group" active-class="sidebar-icon-active" exact-active-class="sidebar-icon-active">
          <Icon icon="mdi:music-box-multiple" class="w-6 h-6" />
          <span class="sidebar-tooltip">本地音乐</span>
        </router-link>
        <router-link to="/playlists" class="sidebar-icon group" active-class="sidebar-icon-active">
          <Icon icon="mdi:playlist-star" class="w-6 h-6" />
          <span class="sidebar-tooltip">播放列表</span>
        </router-link>
        <router-link to="/artists" class="sidebar-icon group" active-class="sidebar-icon-active">
          <Icon icon="mdi:account-music" class="w-6 h-6" />
          <span class="sidebar-tooltip">艺人</span>
        </router-link>
        <router-link to="/albums" class="sidebar-icon group" active-class="sidebar-icon-active">
          <Icon icon="mdi:album" class="w-6 h-6" />
          <span class="sidebar-tooltip">专辑</span>
        </router-link>
        <router-link to="/search" class="sidebar-icon group" active-class="sidebar-icon-active">
          <Icon icon="mdi:magnify" class="w-6 h-6" />
          <span class="sidebar-tooltip">发现与搜索</span>
        </router-link>
        <router-link to="/settings" class="sidebar-icon group" active-class="sidebar-icon-active">
          <Icon icon="mdi:cog" class="w-6 h-6" />
          <span class="sidebar-tooltip">设置</span>
        </router-link>

        <!-- 底部黑夜/浅色模式一键切换 -->
        <button
          type="button"
          @click="theme.toggleDark()"
          class="sidebar-icon group mt-auto cursor-pointer"
          :title="theme.isDark.value ? '切换到浅色模式' : '切换到黑夜模式'"
        >
          <Icon :icon="theme.isDark.value ? 'mdi:weather-sunny' : 'mdi:weather-night'" class="w-5 h-5" />
          <span class="sidebar-tooltip">{{ theme.isDark.value ? '浅色模式' : '黑夜模式' }}</span>
        </button>
      </aside>

      <main class="flex-1 flex flex-col min-w-0 bg-white relative">
        <header class="h-14 sm:h-16 ios-sticky-bar flex items-center justify-between px-4 sm:px-6 md:px-8 shrink-0 landscape:hidden md:hidden z-20">
          <div class="flex items-center space-x-1.5 sm:space-x-3 shrink-0">
            <router-link to="/" class="mobile-nav-icon" active-class="mobile-nav-icon-active" exact-active-class="mobile-nav-icon-active">
              <Icon icon="mdi:music-box-multiple" class="w-5 h-5" />
            </router-link>
            <router-link to="/playlists" class="mobile-nav-icon" active-class="mobile-nav-icon-active">
              <Icon icon="mdi:playlist-star" class="w-5 h-5" />
            </router-link>
            <router-link to="/artists" class="mobile-nav-icon" active-class="mobile-nav-icon-active">
              <Icon icon="mdi:account-music" class="w-5 h-5" />
            </router-link>
            <router-link to="/albums" class="mobile-nav-icon" active-class="mobile-nav-icon-active">
              <Icon icon="mdi:album" class="w-5 h-5" />
            </router-link>
          </div>
          <div class="flex items-center space-x-1.5 sm:space-x-3">
            <router-link 
              v-if="!showSearch"
              to="/search"
              class="mobile-nav-icon shrink-0"
              active-class="mobile-nav-icon-active"
            >
              <Icon icon="mdi:magnify" class="w-5 h-5" />
            </router-link>
            <div v-else class="absolute right-16 sm:right-24 md:right-32 top-2 sm:top-3 z-50" ref="searchContainer">
              <div class="bg-[#f2f2f7] rounded-full px-4 py-2 flex items-center shadow-lg border border-black/[0.06]">
                <Search class="w-4 h-4 text-[#86868b] mr-2" />
                <input 
                  type="text" 
                  placeholder="搜索歌曲..." 
                  v-model="searchKeyword"
                  @input="handleSearch"
                  @keydown.escape="closeSearch"
                  ref="searchInput"
                  class="bg-transparent outline-none w-40 sm:w-64 text-sm text-[#1d1d1f]"
                >
                <button @click.stop="closeSearch" class="ml-2 text-[#86868b] hover:text-[#1d1d1f]">
                  <Icon icon="mdi:close" class="w-4 h-4" />
                </button>
              </div>
            </div>
            <button
              type="button"
              @click.stop="theme.toggleDark()"
              class="mobile-nav-icon shrink-0 cursor-pointer"
              :title="theme.isDark.value ? '切换浅色模式' : '切换黑夜模式'"
            >
              <Icon :icon="theme.isDark.value ? 'mdi:weather-sunny' : 'mdi:weather-night'" class="w-5 h-5" />
            </button>
            <router-link to="/settings" class="mobile-nav-icon shrink-0" active-class="mobile-nav-icon-active" @click.stop>
              <Icon icon="mdi:cog" class="w-5 h-5" />
            </router-link>
          </div>
        </header>

        <div
          ref="mainScrollRef"
          class="flex-1 custom-scrollbar"
          :class="showPlayerDetail ? 'overflow-hidden' : 'overflow-y-auto'"
        >
          <router-view v-slot="{ Component }">
            <transition name="fade" mode="out-in">
              <keep-alive include="Search">
                <component :is="Component" ref="libraryRef" @play="handlePlayTrack" />
              </keep-alive>
            </transition>
          </router-view>
        </div>
      </main>
    </div>

    <router-view v-if="isFullScreen" v-slot="{ Component }">
      <transition name="fade" mode="out-in">
        <component :is="Component" />
      </transition>
    </router-view>

    <footer v-show="!isFullScreen" class="app-footer bg-white/85 backdrop-blur-2xl border-t border-black/[0.06] flex items-center justify-between px-4 sm:px-6 shrink-0 z-10 relative">

      <div class="flex items-center cursor-pointer group flex-1 md:flex-none md:w-1/3 min-w-0 pr-3 h-full" @click="showPlayerDetail = true">
        <div class="relative w-11 h-11 sm:w-14 sm:h-14 bg-gray-100 rounded-[10px] shadow-sm mr-3 sm:mr-4 shrink-0 overflow-hidden group-hover:shadow-md transition-shadow">
           <img v-if="player.currentTrack?.track_cover && player.currentTrack.track_cover !== ''" :src="player.currentTrack?.is_bilibili ? (player.biliCoverCache.get(player.currentTrack.bvid) || player.currentTrack?._coverUrlSmall || getBiliImageUrl(player.currentTrack.track_cover, 'small')) : (player.currentTrack?._coverUrlSmall || player.currentTrack.track_cover)" alt="cover" class="w-full h-full object-cover" referrerpolicy="no-referrer" @error="$event.target.src = DEFAULT_TRACK_COVER">
           <img v-else :src="DEFAULT_TRACK_COVER" alt="cover" class="w-full h-full object-cover">
           <div class="absolute inset-0 border border-black/5 rounded-[10px]"></div>
        </div>
        <div class="flex flex-col truncate min-w-0 justify-center">
          <span class="font-semibold text-[15px] sm:text-base text-gray-900 truncate tracking-tight leading-tight">{{ player.currentTrack?.title || '未选择歌曲' }}</span>
          <span class="text-[12px] sm:text-sm text-gray-500 truncate mt-0.5 font-medium">{{ player.currentTrack?.artist_name || '未知歌手' }}</span>
        </div>
      </div>

      <div class="flex items-center justify-end md:absolute md:left-1/2 md:top-1/2 md:transform md:-translate-x-1/2 md:-translate-y-1/2 space-x-3 sm:space-x-6 shrink-0 pr-1">
        
        <button 
          class="text-gray-500 hover:text-gray-900 active:scale-90 transition-all p-2"
          :class="{ 'opacity-30 cursor-not-allowed': !player.hasPrev }"
          @click.stop="prevTrack"
        >
          <Icon icon="mdi:skip-previous" class="w-6 h-6" />
        </button>
        
        <button 
          class="text-gray-900 active:scale-90 transition-transform flex items-center justify-center w-10 h-10 sm:w-12 sm:h-12"
          :class="{ 'opacity-30 cursor-not-allowed': !player.currentTrack }"
          @click.stop="togglePlay"
        >
          <Icon v-if="!player.isPlaying" icon="mdi:play" class="w-8 h-8 sm:w-9 sm:h-9 ml-1" />
          <Icon v-else icon="mdi:pause" class="w-8 h-8 sm:w-9 sm:h-9" />
        </button>
        
        <button 
          class="text-gray-500 hover:text-gray-900 active:scale-90 transition-all p-2"
          :class="{ 'opacity-30 cursor-not-allowed': !player.hasNext }"
          @click.stop="nextTrack"
        >
          <Icon icon="mdi:skip-next" class="w-6 h-6 sm:w-7 sm:h-7" />
        </button>
      </div>

      <div class="hidden md:flex items-center justify-end space-x-3 lg:space-x-4 w-1/3 text-gray-500">
        <!-- 多设备同步：Apple AirPlay 风格波纹图标 + 微型在线台数角标 -->
        <router-link
          v-if="sync.enabled.value"
          to="/settings"
          class="relative p-2 rounded-xl transition-colors shrink-0 flex items-center justify-center"
          :class="sync.status.value === 'connected' ? 'text-[#0071e3] hover:bg-[#0071e3]/10' : 'text-[#86868b] hover:bg-black/[0.05]'"
          :title="sync.status.value === 'connected' ? `多设备同步 · 在线 ${sync.online.value} 台 · 本机为${sync.isLeader.value ? '主机' : '从机'}` : '多设备同步连接中…'"
        >
          <svg class="w-5 h-5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M5.6 17.4a8.5 8.5 0 1 1 12.8 0" />
            <path d="M8.5 14.5a4.8 4.8 0 1 1 7 0" />
            <polygon points="12 13.8 15.8 19.5 8.2 19.5" fill="currentColor" stroke="none" />
          </svg>
          <span
            v-if="sync.status.value === 'connected' && sync.online.value > 0"
            class="absolute -top-0.5 -right-0.5 min-w-[15px] h-[15px] px-1 rounded-full bg-[#0071e3] text-white text-[9.5px] font-bold leading-none flex items-center justify-center ring-2 ring-white tabular-nums"
          >{{ sync.online.value }}</span>
          <span
            v-else
            class="absolute top-1 right-1 w-2 h-2 rounded-full bg-[#ff9500] ring-2 ring-white animate-pulse"
          ></span>
        </router-link>

        <!-- 桌面端音量控制 -->
        <div class="hidden lg:flex items-center gap-1.5 group/vol">
          <button
            class="hover:text-[#1d1d1f] transition p-1.5 cursor-pointer"
            @click="toggleMute"
            :title="player.volume === 0 ? '取消静音' : '静音'"
          >
            <Icon :icon="player.volume === 0 ? 'mdi:volume-off' : 'mdi:volume-high'" class="w-5 h-5" />
          </button>
          <input
            type="range"
            min="0"
            max="1"
            step="0.02"
            :value="player.volume"
            @input="handleVolumeInput"
            class="w-20 h-1 accent-[#0071e3] cursor-pointer"
          />
        </div>

        <button
          class="hover:text-[#1d1d1f] active:scale-90 transition-all p-2 rounded-xl cursor-pointer"
          :class="player.playMode === 'shuffle' || player.playMode === 'single' ? 'text-[#0071e3] bg-[#0071e3]/10' : ''"
          @click.stop="player.togglePlayMode()"
          title="切换播放模式"
        >
          <Icon v-if="player.playMode === 'shuffle'" icon="mdi:shuffle-variant" class="w-5 h-5" />
          <Icon v-else-if="player.playMode === 'single'" icon="mdi:repeat-once" class="w-5 h-5" />
          <Icon v-else icon="mdi:repeat" class="w-5 h-5" />
        </button>

        <button
          class="hover:text-[#1d1d1f] transition p-2 rounded-xl cursor-pointer"
          :class="[showQueueDrawer ? 'text-[#0071e3] bg-[#0071e3]/10' : '', player.playlist.length === 0 ? 'opacity-30 cursor-not-allowed' : '']"
          @click.stop="showQueueDrawer = !showQueueDrawer"
          title="播放队列"
        >
          <Icon icon="mdi:playlist-music" class="w-5 h-5" />
        </button>

        <button 
          class="hover:text-[#1d1d1f] transition p-2 rounded-xl cursor-pointer"
          :class="{ 'opacity-30 cursor-not-allowed': !player.currentTrack }"
          @click="scrollToCurrentTrack"
          title="定位当前歌曲"
        >
          <Icon icon="lucide:crosshair" class="w-5 h-5" />
        </button>
      </div>

      <div 
        class="absolute top-0 left-0 w-full h-[2px] bg-transparent cursor-pointer hover:h-1.5 transition-all duration-200 group/progress"
        @click="handleSeek"
        ref="progressBar"
        @mousedown="startDrag"
        @mousemove="onDrag"
        @mouseup="endDrag"
        @mouseleave="endDrag"
      >
        <div class="absolute top-0 left-0 h-full bg-gray-200/50 w-full rounded-full"></div>
        <div class="h-full bg-[#0071e3] relative transition-all rounded-full" :style="{ width: footerProgress + '%' }">
          <div 
            class="absolute w-3 h-3 bg-[#0071e3] rounded-full shadow-md transition-all duration-150"
            :class="isDragging ? 'opacity-100 scale-125' : 'opacity-0 group-hover/progress:opacity-100 group-hover/progress:scale-110'"
            :style="{ right: '-6px', top: '50%', transform: 'translateY(-50%)' }"
          ></div>
        </div>
      </div>
    </footer>
    
    <!-- 播放队列抽屉 -->
    <Transition name="fade">
      <div v-if="showQueueDrawer" class="fixed inset-0 z-40" @click="showQueueDrawer = false">
        <div
          class="app-queue-drawer absolute right-4 bottom-24 w-80 sm:w-96 max-h-[65vh] bg-white/95 backdrop-blur-2xl rounded-[22px] shadow-[0_24px_64px_rgba(0,0,0,0.16)] border border-black/[0.06] flex flex-col overflow-hidden"
          @click.stop
        >
          <div class="px-4 py-3.5 border-b border-black/[0.06] flex items-center justify-between shrink-0">
            <div class="flex items-center gap-2">
              <span class="font-semibold text-[#1d1d1f] text-[15px] tracking-tight">待播清单</span>
              <span class="text-xs text-[#86868b] bg-[#f2f2f7] px-2 py-0.5 rounded-full tabular-nums">{{ player.playlist.length }} 首</span>
            </div>
            <button @click="showQueueDrawer = false" class="w-7 h-7 rounded-full bg-[#f2f2f7] text-[#86868b] hover:text-[#1d1d1f] flex items-center justify-center transition cursor-pointer">
              <Icon icon="mdi:close" class="w-4 h-4" />
            </button>
          </div>
          <div class="flex-1 overflow-y-auto custom-scrollbar p-1.5 space-y-0.5">
            <div
              v-for="(item, idx) in player.playlist"
              :key="item.id || item.bvid || idx"
              @click="playFromQueue(item, idx)"
              class="flex items-center px-2.5 py-2 rounded-[12px] cursor-pointer hover:bg-[#f5f5f7] transition"
              :class="{ 'bg-[#0071e3]/[0.08]': player.currentTrack?.id === item.id }"
            >
              <div class="relative w-9 h-9 rounded-[8px] overflow-hidden bg-[#f2f2f7] mr-3 shrink-0 ring-1 ring-inset ring-black/[0.05]">
                <img
                  :src="item.track_cover || DEFAULT_TRACK_COVER"
                  alt=""
                  loading="lazy"
                  referrerpolicy="no-referrer"
                  @error="$event.target.src = DEFAULT_TRACK_COVER"
                  class="w-full h-full object-cover"
                />
                <div
                  v-if="player.currentTrack?.id === item.id"
                  class="absolute inset-0 bg-black/40 flex items-center justify-center text-white"
                >
                  <PlayingBars :playing="player.isPlaying" size="sm" />
                </div>
              </div>
              <div class="min-w-0 flex-1">
                <div class="text-[13.5px] font-medium truncate" :class="player.currentTrack?.id === item.id ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">
                  {{ item.title }}
                </div>
                <div class="text-xs text-[#86868b] truncate">{{ item.artist_name || item.author }}</div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </Transition>

    <Transition name="slide-up">
      <PlayerDetail
        v-if="showPlayerDetail"
        @close="showPlayerDetail = false"
        @track-updated="handleTrackUpdated"
        @switch-source="handleSwitchOnlineSource"
      />
    </Transition>

    <VolumeTooltip :visible="showVolumeTooltip" />

    <!-- 系统首次初始化向导（仅在服务端尚未初始化时弹出） -->
    <FirstVisitSetupModal
      v-model="showFirstVisitModal"
      :initial-music-path="initialMusicPath"
      @completed="handleFirstVisitCompleted"
    />

    <!-- 令牌失效全局提示 -->
    <Transition name="fade">
      <div
        v-if="tokenToastVisible"
        class="fixed top-4 left-1/2 -translate-x-1/2 z-[9999] bg-gray-900/90 text-white text-sm px-4 py-2 rounded-lg shadow-lg flex items-center gap-2 backdrop-blur"
      >
        <Icon icon="mdi:shield-alert" class="w-4 h-4" />
        <span>访问令牌无效或缺失，请前往「设置」填写</span>
      </div>
    </Transition>

    <!-- 多设备同步：自动播放被浏览器拦截时，需一次用户手势加入同步播放 -->
    <Transition name="fade">
      <button
        v-if="sync.needJoin.value"
        @click="sync.joinPlayback()"
        class="fixed top-4 left-1/2 -translate-x-1/2 z-[9998] bg-[#0071e3] text-white text-sm px-4 py-2 rounded-lg shadow-lg flex items-center gap-2 hover:bg-[#0062cc] transition-colors cursor-pointer"
      >
        <Icon icon="mdi:music-note" class="w-4 h-4" />
        <span>点击加入同步播放</span>
      </button>
    </Transition>

    <AppleToast
      v-model="appToastVisible"
      :message="appToastMessage"
      :type="appToastType"
    />

    <audio 
      ref="audioRef" 
      @timeupdate="handleTimeUpdate"
      @loadedmetadata="handleLoadedMetadata"
      @ended="handleEnded"
      @error="handleAudioError"
    ></audio>
  </div>
</template>

<script setup>
import { ref, watch, onMounted, onUnmounted, computed, nextTick } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import PlayerDetail from './components/PlayerDetail.vue'
import PlayingBars from './components/PlayingBars.vue'
import VolumeTooltip from './components/VolumeTooltip.vue'
import FirstVisitSetupModal from './components/FirstVisitSetupModal.vue'
import AppleToast from './components/AppleToast.vue'
import { usePlayerStore } from './stores/player'
import { Search } from '@element-plus/icons-vue'
import request, { getBiliImageUrl, getToken, setToken } from './api'
import { getStreamUrl } from './utils/streamUrl'
import { useSyncPlayback } from './composables/useSyncPlayback'
import { useTheme } from './composables/useTheme'
import { useMediaSession } from './composables/useMediaSession'
import { setAuthDisabled } from './composables/useTokenExists'
import { DEFAULT_TRACK_COVER } from './utils/placeholderCover'

const theme = useTheme()

const showPlayerDetail = ref(false)
const showQueueDrawer = ref(false)
const mainScrollRef = ref(null)
let savedMainScrollTop = 0
let lastVolumeBeforeMute = 1

watch(showPlayerDetail, async (open) => {
  const el = mainScrollRef.value
  if (!el) return
  if (open) {
    savedMainScrollTop = el.scrollTop
  } else {
    await nextTick()
    el.scrollTop = savedMainScrollTop
  }
})

const handleVolumeInput = (e) => {
  const val = parseFloat(e.target.value)
  player.setVolume(val)
  if (audioRef.value) audioRef.value.volume = val
}

const toggleMute = () => {
  if (player.volume > 0) {
    lastVolumeBeforeMute = player.volume
    player.setVolume(0)
    if (audioRef.value) audioRef.value.volume = 0
  } else {
    const restore = lastVolumeBeforeMute > 0 ? lastVolumeBeforeMute : 0.8
    player.setVolume(restore)
    if (audioRef.value) audioRef.value.volume = restore
  }
}

const playFromQueue = (track, index) => {
  handlePlayTrack({ track, index, tracks: player.playlist })
}
const searchKeyword = ref('')
const showSearch = ref(false)
const showVolumeTooltip = ref(false)
const searchInput = ref(null)
const libraryRef = ref(null)
const progressBar = ref(null)
const isDragging = ref(false)
const dragPercent = ref(0)
const footerProgress = computed(() => (isDragging.value ? dragPercent.value * 100 : player.progress))
const route = useRoute()
const router = useRouter()
const player = usePlayerStore()
const pendingLocateTrackId = ref(null)
const appToastVisible = ref(false)
const appToastMessage = ref('')
const appToastType = ref('info')

const showAppToast = (message, type = 'info') => {
  appToastMessage.value = message
  appToastType.value = type
  appToastVisible.value = true
}

const resolveLocalTrackId = (track) => {
  if (!track || track.is_bilibili) return null
  if (track.is_online) return track.local_track_id || null
  return track.id ?? null
}
// 先恢复本地快照，再建立同步连接：后端会话为空（服务器刚重启/没人播放）时保留
// 本地状态；后端已有 track 时，随后 SSE 推送的 state 会正常覆盖。
// 必须在 useSyncPlayback() 之前执行，否则可能被空会话状态冲掉。
const restoredSnapshot = player.restoreFromSnapshot()
const sync = useSyncPlayback()
const audioRef = ref(null)
const windowWidth = ref(window.innerWidth)
const isMobile = computed(() => windowWidth.value < 768)
const isFullScreen = computed(() => route.meta?.fullScreen === true)
const searchContainer = ref(null)
let volumeTimer = null

// ===== 系统首次初始化检测与本机残留令牌校验 =====
const showFirstVisitModal = ref(false)
const initialMusicPath = ref('')

const handleFirstVisitCompleted = () => {
  showFirstVisitModal.value = false
}

const checkFirstVisitAndToken = async () => {
  try {
    const statusRes = await request.get('/system/setup-status/')
    const st = statusRes.data || {}

    if (st.initialized === false) {
      setAuthDisabled(false)
      if (getToken()) setToken('')
      initialMusicPath.value = st.music_path || ''
      if (!isFullScreen.value) {
        showFirstVisitModal.value = true
      }
      return
    }

    if (st.token_configured === false) {
      setAuthDisabled(true)
      return
    }

    setAuthDisabled(false)
  } catch {
    // 后端暂不可达或旧版后端无此接口时降级为原逻辑
  }

  // 若本机已保存旧令牌，启动时静默校验一次，防止残留失效令牌导致误显示写按钮并报 403
  const saved = getToken()
  if (saved) {
    try {
      await request.post(
        '/auth/verify/',
        {},
        {
          headers: { Authorization: `Bearer ${saved}` },
          skipTokenInvalidToast: true
        }
      )
    } catch (err) {
      const status = err?.response?.status
      if (status === 401 || status === 403) {
        setToken('')
      }
    }
  }
}

// ===== 令牌失效全局提示 =====
const tokenToastVisible = ref(false)
let tokenToastTimer = null

const handleTokenInvalid = () => {
  tokenToastVisible.value = true
  if (tokenToastTimer) clearTimeout(tokenToastTimer)
  tokenToastTimer = setTimeout(() => {
    tokenToastVisible.value = false
  }, 3000)
}

const handleResize = () => {
  windowWidth.value = window.innerWidth
}

const closeSearch = () => {
  const hadKeyword = searchKeyword.value
  showSearch.value = false
  searchKeyword.value = ''
  
  if (libraryRef.value && route.path === '/' && hadKeyword) {
    libraryRef.value.searchKeyword = ''
    libraryRef.value.page = 1
    libraryRef.value.allLoaded = false
    libraryRef.value.fetchTracks()
  }
}

watch(showSearch, async (isShowing) => {
  if (isShowing) {
    await nextTick()
    searchInput.value?.focus()
  }
})

watch(libraryRef, async (ref) => {
  if (ref && route.path === '/') {
    player.setLoadMoreCallback(async () => {
      await ref.loadMore()
      if (ref?.tracks) {
        player.syncPlaylist(ref.tracks)
      }
    })
    if (pendingLocateTrackId.value != null) {
      const targetId = pendingLocateTrackId.value
      pendingLocateTrackId.value = null
      const found = await ref.scrollToCurrentTrack?.(targetId)
      if (found === false) {
        showAppToast('未在本地音乐库中找到该歌曲', 'info')
      }
    }
  } else {
    player.setLoadMoreCallback(null)
  }
})

watch(() => route.path, (newPath) => {
  if (newPath === '/') {
    searchKeyword.value = ''
    if (libraryRef.value) {
      player.setLoadMoreCallback(async () => {
        await libraryRef.value?.loadMore()
        if (libraryRef.value?.tracks) {
          player.syncPlaylist(libraryRef.value.tracks)
        }
      })
    }
  } else {
    player.setLoadMoreCallback(null)
  }
})

watch(() => player.refreshLibraryTrigger, () => {
  if (route.path === '/' && libraryRef.value) {
    libraryRef.value.searchKeyword = ''
    libraryRef.value.page = 1
    libraryRef.value.allLoaded = false
    libraryRef.value.fetchTracks()
    if (libraryRef.value.tracks) {
      player.syncPlaylist(libraryRef.value.tracks)
    }
  }
})

const handleClickOutside = (e) => {
  if (showSearch.value && searchContainer.value && !searchContainer.value.contains(e.target)) {
    closeSearch()
  }
}

onMounted(() => {
  window.addEventListener('resize', handleResize)
  window.addEventListener('keydown', handleKeydown)
  window.addEventListener('click', handleClickOutside)
  window.addEventListener('nasmusic:token-invalid', handleTokenInvalid)
  window.addEventListener('pagehide', handlePageHide)
  document.addEventListener('visibilitychange', handleVisibilityChange)
  player.setAudioElement(audioRef.value)
  // 音量随快照恢复后要同步到 <audio>（音量只在本组件内应用，store 不直接操作元素）
  if (audioRef.value) audioRef.value.volume = player.volume
  // 拉取在线音源配置中的「本地曲库优先」偏好
  request.get('/online/config/').then((res) => {
    if (res.data?.config) {
      player.setOnlineLocalFirst(res.data.config.local_first !== false)
    }
  }).catch(() => {})
  checkFirstVisitAndToken()
  if (restoredSnapshot && !sync.enabled.value) restoreAudioFromSnapshot(restoredSnapshot)
})

onUnmounted(() => {
  window.removeEventListener('resize', handleResize)
  window.removeEventListener('keydown', handleKeydown)
  window.removeEventListener('click', handleClickOutside)
  window.removeEventListener('nasmusic:token-invalid', handleTokenInvalid)
  window.removeEventListener('pagehide', handlePageHide)
  document.removeEventListener('visibilitychange', handleVisibilityChange)
  if (tokenToastTimer) clearTimeout(tokenToastTimer)
  if (searchTimer) clearTimeout(searchTimer)
  if (volumeTimer) clearTimeout(volumeTimer)
  if (restoreSeekTimer) clearTimeout(restoreSeekTimer)
})

// ===== 本地快照：恢复音频与落盘时机 =====

// 从快照恢复 <audio>：设 src 后在 loadedmetadata 里定位进度（元数据就绪前设置
// currentTime 会被忽略）。这里不调用 play()：无用户手势的播放会被浏览器拦截，
// 恢复成暂停态，用户点播放按钮即可从上次进度续播。
let restoreSeekTimer = null

const restoreAudioFromSnapshot = async (snap) => {
  const track = player.currentTrack
  const audio = audioRef.value
  if (!track || !audio) return
  const target = Number(snap.currentTime) || 0

  // 上次的曲目可能已被删除/移出曲库：加载失败时清掉恢复状态，
  // 否则每次进页面都卡在一首放不出来的歌上
  const cleanupRestoreListeners = () => {
    audio.removeEventListener('error', onRestoreError)
    audio.removeEventListener('loadedmetadata', onRestoreReady)
  }
  const onRestoreError = () => {
    cleanupRestoreListeners()
    player.setRestoringPosition(false)
    console.warn('[播放快照] 上次的曲目已无法播放，已清除恢复状态')
    player.resetPlayer()
  }
  const onRestoreReady = () => cleanupRestoreListeners()
  audio.addEventListener('error', onRestoreError)
  audio.addEventListener('loadedmetadata', onRestoreReady)

  try {
    const url = await getStreamUrl(track)
    if (!url) {
      cleanupRestoreListeners()
      return
    }
    // 加载期间用户已手动切歌：放弃这次恢复，避免覆盖新的播放
    if (player.currentTrack !== track) {
      cleanupRestoreListeners()
      return
    }

    if (target > 0) {
      player.setRestoringPosition(true)
      const finishSeek = () => {
        if (restoreSeekTimer) {
          clearTimeout(restoreSeekTimer)
          restoreSeekTimer = null
        }
        audio.removeEventListener('loadedmetadata', onLoaded)
        audio.removeEventListener('seeked', onSeeked)
        player.setRestoringPosition(false)
      }
      const onSeeked = () => finishSeek()
      const onLoaded = () => {
        audio.removeEventListener('loadedmetadata', onLoaded)
        if (restoreSeekTimer) clearTimeout(restoreSeekTimer)
        try {
          audio.currentTime = target
        } catch {
          finishSeek() // 进度超出时长等异常：放弃定位，从头开始
          return
        }
        // 进度本就在目标位置时浏览器可能不触发 seeked，兜底解除屏蔽
        restoreSeekTimer = window.setTimeout(finishSeek, 1500)
      }
      audio.addEventListener('loadedmetadata', onLoaded)
      audio.addEventListener('seeked', onSeeked)
      // 元数据迟迟加载不出来时的总兜底，避免进度条一直冻结
      restoreSeekTimer = window.setTimeout(finishSeek, 10000)
    }

    audio.src = url
    audio.load()
  } catch (error) {
    cleanupRestoreListeners()
    player.setRestoringPosition(false)
    console.error('恢复上次播放失败:', error)
  }
}

// 页面隐藏/卸载前立即落盘：去抖窗口内可能还有未写入的状态
const handlePageHide = () => {
  player.persistNow()
}

const handleVisibilityChange = () => {
  if (document.visibilityState === 'hidden') player.persistNow()
}

const handleKeydown = (e) => {
  if (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA') return
  
  switch (e.code) {
    case 'Space':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        togglePlay()
      }
      break
    case 'KeyP':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        togglePlay()
      }
      break
    case 'KeyQ':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        prevTrack()
      }
      break
    case 'KeyE':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        nextTrack()
      }
      break
    case 'KeyM':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        player.togglePlayMode()
      }
      break
    case 'KeyZ':
      e.preventDefault()
      showPlayerDetail.value = !showPlayerDetail.value
      break
    case 'ArrowLeft':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        prevTrack()
      }
      break
    case 'ArrowRight':
      e.preventDefault()
      if (!showPlayerDetail.value) {
        nextTrack()
      }
      break
    case 'ArrowUp':
      e.preventDefault()
      adjustVolume(0.1)
      break
    case 'ArrowDown':
      e.preventDefault()
      adjustVolume(-0.1)
      break
  }
}

let searchTimer = null

const handleSearch = () => {
  if (searchTimer) clearTimeout(searchTimer)
  searchTimer = setTimeout(() => {
    if (libraryRef.value && route.path === '/') {
      libraryRef.value.searchKeyword = searchKeyword.value
      libraryRef.value.page = 1
      libraryRef.value.allLoaded = false
      libraryRef.value.fetchTracks()
    }
  }, 300)
}

// 在线曲目解析失败时的自动降级记录（按单次播放重置）
const failedOnlineSources = ref([])
let onlineFallbackBusy = false
let streamLoadSeq = 0

const loadAndPlayTrack = async (track, { preferSource = '', exclude = [], seekTo = 0, shouldPlay = true } = {}) => {
  if (!audioRef.value || !track) return false
  const mySeq = ++streamLoadSeq
  // 异步解析流地址前立即暂停旧音频并屏蔽其残留 timeupdate，避免旧歌进度把新歌进度条拉长
  player.setLoadingStream(true)
  audioRef.value.pause()
  if (seekTo <= 0) {
    player.setCurrentTime(0)
  }

  try {
    const streamUrl = await getStreamUrl(track, {
      preferSource,
      exclude,
      localFirst: player.onlineLocalFirst,
    })
    if (!streamUrl) throw new Error('无效的播放链接')
    // 若异步解析期间已经切到别的歌，放弃本次结果
    if (player.currentTrack !== track || mySeq !== streamLoadSeq) return false
    player.setOnlineSource(track._resolvedSource || null)
    audioRef.value.src = streamUrl
    if (seekTo > 0) {
      const onMeta = () => {
        audioRef.value?.removeEventListener('loadedmetadata', onMeta)
        if (audioRef.value && mySeq === streamLoadSeq) {
          try { audioRef.value.currentTime = seekTo } catch {}
        }
      }
      audioRef.value.addEventListener('loadedmetadata', onMeta)
    } else {
      player.setCurrentTime(0)
    }
    if (mySeq === streamLoadSeq) {
      player.setLoadingStream(false)
    }
    if (shouldPlay) {
      await audioRef.value.play().catch(() => {})
    }
    return true
  } finally {
    if (mySeq === streamLoadSeq) {
      player.setLoadingStream(false)
    }
  }
}

const handleSwitchOnlineSource = async (sourceId) => {
  const track = player.currentTrack
  if (!track || !track.is_online) return
  failedOnlineSources.value = []
  if (sync.enabled.value) {
    sync.unlockAudio()
    try {
      const url = await getStreamUrl(track, {
        preferSource: sourceId,
        localFirst: player.onlineLocalFirst,
      })
      if (!url || player.currentTrack !== track) return
      player.setOnlineSource(track._resolvedSource || null)
      await sync.submitStateWithStreamUrl(url)
    } catch (error) {
      console.error('同步模式切换音源失败:', error)
    }
    return
  }
  if (!audioRef.value) return
  const resumeTime = audioRef.value.currentTime || 0
  const wasPlaying = player.isPlaying
  try {
    await loadAndPlayTrack(track, {
      preferSource: sourceId,
      seekTo: resumeTime,
      shouldPlay: wasPlaying,
    })
  } catch (error) {
    console.error('切换音源失败:', error)
  }
}

const handleAudioError = async () => {
  const track = player.currentTrack
  if (!track || !track.is_online || onlineFallbackBusy) return
  const curSrc = player.currentOnlineSource?.source
  if (!curSrc || failedOnlineSources.value.includes(curSrc)) return
  if (failedOnlineSources.value.length >= 4) return

  failedOnlineSources.value = [...failedOnlineSources.value, curSrc]
  onlineFallbackBusy = true
  try {
    console.warn(`[在线音源] ${curSrc} 播放失败，自动尝试下一个源...`)
    await loadAndPlayTrack(track, {
      exclude: failedOnlineSources.value,
      shouldPlay: player.isPlaying,
    })
  } catch (error) {
    console.error('在线音源全部降级失败:', error)
    player.isPlaying = false
  } finally {
    onlineFallbackBusy = false
  }
}

const handlePlayTrack = async ({ track, index, tracks, source }) => {
  const wasSearching = showSearch.value && searchKeyword.value

  if (wasSearching) {
    showSearch.value = false
    searchKeyword.value = ''
  }

  failedOnlineSources.value = []
  if (sync.enabled.value) sync.unlockAudio()
  player.playTrack(track, index, tracks)

  // 同步模式开启时，由同步引擎统一走「prepare → ready → go」，发起端绝不抢跑 <audio>.play()
  if (sync.enabled.value) {
    if (libraryRef.value && route.path === '/' && !wasSearching) {
      libraryRef.value.scrollToCurrentTrack?.()
    }
    return
  }

  if (audioRef.value) {
    try {
      await loadAndPlayTrack(track, { shouldPlay: true })
    } catch (error) {
      console.error('获取播放链接出错:', error)
      if (audioRef.value) audioRef.value.src = ''
      player.isPlaying = false
      if (track.is_bilibili) {
        setTimeout(() => nextTrack(), 1000)
      }
      return
    }
  }

  if (libraryRef.value && route.path === '/' && !wasSearching) {
    libraryRef.value.scrollToCurrentTrack?.()
  }
}

const togglePlay = () => {
  if (!player.currentTrack) return
  if (sync.enabled.value) {
    sync.unlockAudio()
    player.togglePlay()
    return
  }
  player.togglePlay()
  if (audioRef.value) {
    if (player.isPlaying) {
      // 从快照恢复后 <audio> 可能还没拿到流地址（异步加载中）：先补加载再播，
      // 否则直接 play() 会因 src 为空静默失败
      if (!audioRef.value.src) {
        getStreamUrl(player.currentTrack).then((url) => {
          if (!url || !audioRef.value) return
          audioRef.value.src = url
          const target = player.currentTime || 0
          if (target > 0) audioRef.value.currentTime = target
          audioRef.value.play().catch(() => { player.isPlaying = false })
        }).catch(() => { player.isPlaying = false })
        return
      }
      audioRef.value.play()
    } else {
      audioRef.value.pause()
    }
  }
}

const handleTimeUpdate = () => {
  // Web Audio 同步引擎接管期间由 rAF 刷新进度，忽略原生 <audio> 的 timeupdate
  if (sync.enabled.value && sync.engineMode.value === 'webaudio') return
  // 恢复定位完成前或新曲流地址解析期间，忽略旧 <audio> 的残留 currentTime
  if (!audioRef.value || player.restoringPosition || player.isLoadingStream) return
  player.setCurrentTime(audioRef.value.currentTime)
}

const handleLoadedMetadata = () => {
  if (sync.enabled.value && sync.engineMode.value === 'webaudio') return
  if (audioRef.value) {
    const dur = audioRef.value.duration
    if (Number.isFinite(dur) && dur > 0) {
      player.setDuration(dur)
    }
  }
}

const handleEnded = async () => {
  if (sync.enabled.value) {
    sync.onHtmlAudioEnded()
    return
  }
  const hasNext = await player.nextTrack()
  if (!hasNext) {
    player.stop()
  } else if (audioRef.value) {
    try {
      failedOnlineSources.value = []
      await loadAndPlayTrack(player.currentTrack, { shouldPlay: true })
    } catch (error) {
      console.error('获取播放链接出错:', error)
      player.isPlaying = false
    }
  }
}

const handleSeek = (e) => {
  if (!player.duration || isDragging.value) return
  const rect = e.currentTarget.getBoundingClientRect()
  const percent = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width))
  if (sync.enabled.value) sync.unlockAudio()
  player.seek(percent * player.duration)
}

const startDrag = (e) => {
  if (!player.duration || !progressBar.value) return
  isDragging.value = true
  const rect = progressBar.value.getBoundingClientRect()
  dragPercent.value = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width))
}

const onDrag = (e) => {
  if (!isDragging.value || !player.duration || !progressBar.value) return
  const rect = progressBar.value.getBoundingClientRect()
  dragPercent.value = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width))
}

const endDrag = () => {
  if (!isDragging.value) return
  const pct = dragPercent.value
  isDragging.value = false
  if (player.duration) {
    if (sync.enabled.value) sync.unlockAudio()
    player.seek(pct * player.duration)
  }
}

const prevTrack = async () => {
  const wasPlaying = player.isPlaying
  if (sync.enabled.value) {
    sync.unlockAudio()
    if (player.playMode === 'single') {
      sync.restartCurrentTrack()
      return
    }
    player.prevTrack()
    return
  }
  if (player.prevTrack() && audioRef.value) {
    try {
      failedOnlineSources.value = []
      await loadAndPlayTrack(player.currentTrack, { shouldPlay: wasPlaying })
    } catch (error) {
      console.error('获取播放链接出错:', error)
      player.isPlaying = false
    }
  }
}

const nextTrack = async () => {
  const wasPlaying = player.isPlaying
  if (sync.enabled.value) {
    sync.unlockAudio()
    if (player.playMode === 'single') {
      sync.restartCurrentTrack()
      return
    }
    await player.nextTrack()
    return
  }
  const hasNext = await player.nextTrack()
  if (hasNext && audioRef.value) {
    try {
      failedOnlineSources.value = []
      await loadAndPlayTrack(player.currentTrack, { shouldPlay: wasPlaying })
    } catch (error) {
      console.error('获取播放链接出错:', error)
      player.isPlaying = false
    }
  }
}

const scrollToCurrentTrack = async () => {
  if (!player.currentTrack) return
  const targetId = resolveLocalTrackId(player.currentTrack)
  if (!targetId) {
    showAppToast('当前歌曲尚未保存到本地音乐库', 'info')
    return
  }
  if (route.path !== '/') {
    pendingLocateTrackId.value = targetId
    await router.push('/')
    return
  }
  if (libraryRef.value?.scrollToCurrentTrack) {
    const found = await libraryRef.value.scrollToCurrentTrack(targetId)
    if (found === false) {
      showAppToast('未在本地音乐库中找到该歌曲', 'info')
    }
  }
}

const handleTrackUpdated = () => {
  if (libraryRef.value && route.path === '/') {
    libraryRef.value.fetchTracks()
  }
}

const adjustVolume = (delta) => {
  const newVolume = Math.max(0, Math.min(1, player.volume + delta))
  player.setVolume(newVolume)
  if (audioRef.value) {
    audioRef.value.volume = newVolume
  }
  showVolumeTooltip.value = true
  if (volumeTimer) clearTimeout(volumeTimer)
  volumeTimer = setTimeout(() => {
    showVolumeTooltip.value = false
  }, 1500)
}

useMediaSession({
  onPlay: () => {
    if (player.currentTrack && !player.isPlaying) togglePlay()
  },
  onPause: () => {
    if (player.currentTrack && player.isPlaying) togglePlay()
  },
  onPrev: () => {
    prevTrack()
  },
  onNext: () => {
    nextTrack()
  },
  onSeek: (time) => {
    if (!player.currentTrack) return
    if (sync.enabled.value) sync.unlockAudio()
    player.seek(time)
  },
  onStop: () => {
    player.stop()
  }
})

watch(() => player.currentTrack, (track) => {
  if (track) {
    document.title = `${track.title} - ${track.artist_name || '未知歌手'}`
  } else {
    document.title = 'NasMusic'
  }
}, { immediate: true })
</script>

<style>
@reference "./style.css";

.overscroll-contain {
  overscroll-behavior: contain;
}

/* 底部迷你播放条：适配移动端底部手势条安全区，配合 fixed inset-0 杜绝 Chrome 地址栏截断 */
.app-footer {
  height: calc(4rem + env(safe-area-inset-bottom, 0px));
  padding-bottom: env(safe-area-inset-bottom, 0px);
}
@media (min-width: 640px) {
  .app-footer {
    height: calc(5rem + env(safe-area-inset-bottom, 0px));
  }
}

.sidebar-icon {
  @apply w-11 h-11 flex items-center justify-center rounded-[13px] text-[#86868b] hover:bg-black/[0.05] hover:text-[#1d1d1f] transition-all relative;
}
.sidebar-icon-active {
  @apply bg-white text-[#0071e3] shadow-[0_2px_8px_rgba(0,0,0,0.08)] hover:bg-white hover:text-[#0071e3];
}
.sidebar-tooltip {
  @apply absolute left-full ml-3 px-2.5 py-1 bg-[#1d1d1f]/90 backdrop-blur-md text-white text-xs font-medium rounded-lg opacity-0 pointer-events-none group-hover:opacity-100 transition-opacity whitespace-nowrap z-50 shadow-lg;
}

.custom-scrollbar::-webkit-scrollbar { width: 6px; }
.custom-scrollbar::-webkit-scrollbar-track { background: transparent; }
.custom-scrollbar::-webkit-scrollbar-thumb { background-color: rgba(0, 0, 0, 0.1); border-radius: 20px; }

/* 基础样式适配 */
.nav-btn { @apply p-3 rounded-xl hover:bg-gray-200 transition hover:text-black flex items-center justify-center; }
.nav-btn.active { @apply bg-[#0071e3] text-white shadow-md; }
.tab-link { @apply transition pb-1 border-b-2 border-transparent; }
.tab-active { @apply text-black font-bold border-black; }

.mobile-nav-icon { @apply p-2 rounded-[11px] text-[#86868b] hover:bg-black/[0.05] hover:text-[#1d1d1f] transition-all; }
.mobile-nav-icon-active { @apply text-[#0071e3] bg-[#0071e3]/10; }

/* 页面淡入淡出动画 */
.fade-enter-active, .fade-leave-active { transition: opacity 0.2s ease; }
.fade-enter-from, .fade-leave-to { opacity: 0; }

.slide-up-enter-active, .slide-up-leave-active { transition: transform 0.4s cubic-bezier(0.25, 1, 0.5, 1), opacity 0.4s ease; }
.slide-up-enter-from, .slide-up-leave-to { transform: translateY(100%); opacity: 0; }
</style>
