<template>
  <div class="relative w-full h-full overflow-hidden bg-white">
    <!-- 单一滚动容器 -->
    <div class="relative z-10 w-full h-full overflow-y-auto custom-scrollbar" @scroll="handleScroll" ref="scrollContainer">
      
      <!-- 吸顶层：iOS 毛玻璃搜索栏 -->
      <div class="ios-sticky-bar sticky top-0 z-30 w-full flex justify-center py-3.5 px-4">
        <div class="w-full max-w-2xl" ref="searchContainer">
          <div class="ios-search-field px-3.5 py-2.5 rounded-[14px]">
            <Icon icon="mdi:magnify" class="w-5 h-5 text-[#86868b] mr-2.5 shrink-0" />
            <input
              type="text"
              placeholder="搜索本地曲库、在线音乐或 Bilibili..."
              v-model="searchKeyword"
              @input="handleSearch"
              ref="searchInput"
              class="bg-transparent outline-none flex-1 text-[15px] sm:text-base text-[#1d1d1f] placeholder-[#86868b]"
            >
            <button
              v-if="searchKeyword"
              @click="clearSearch"
              class="ml-2 text-[#86868b] hover:text-[#1d1d1f] transition p-0.5 cursor-pointer"
            >
              <Icon icon="mdi:close-circle" class="w-5 h-5" />
            </button>
          </div>
        </div>
      </div>

      <!-- 主内容区 -->
      <div class="max-w-6xl mx-auto px-4 sm:px-6 md:px-8 pb-12 pt-5">
        
        <!-- ==================== 0. 未输入关键词：发现推荐页 ==================== -->
        <div v-if="!searchKeyword.trim()" class="space-y-8">
          <!-- 最近搜索（紧凑展示） -->
          <div v-if="searchHistory.length > 0" class="max-w-2xl mx-auto">
            <div class="flex items-center justify-between mb-2 px-1">
              <span class="text-xs font-semibold text-[#86868b] tracking-wide">最近搜索</span>
              <button @click="clearHistory" class="text-xs text-[#0071e3] hover:opacity-75 transition cursor-pointer">清空</button>
            </div>
            <div class="flex flex-wrap gap-2">
              <button
                v-for="kw in searchHistory"
                :key="kw"
                @click="applyHistoryKeyword(kw)"
                class="px-3 py-1 rounded-full bg-[#f2f2f7] hover:bg-[#e5e5ea] text-xs sm:text-[13px] font-medium text-[#1d1d1f] transition cursor-pointer"
              >
                {{ kw }}
              </button>
            </div>
          </div>

          <!-- 发现加载态 -->
          <div v-if="discoverLoading && !discoverLoaded" class="flex flex-col items-center justify-center py-16">
            <div class="animate-spin rounded-full h-7 w-7 border-2 border-[#0071e3]/20 border-t-[#0071e3] mb-3"></div>
            <span class="text-sm text-[#86868b]">正在加载音乐发现...</span>
          </div>

          <template v-else>
            <!-- 登录后专属：每日推荐 -->
            <section v-if="discover.logged_in && discover.daily_songs.length > 0">
              <div class="flex items-center justify-between mb-3 px-1">
                <div class="flex items-center gap-2">
                  <span class="w-1.5 h-5 rounded-full bg-[#e7000b]"></span>
                  <h2 class="text-base sm:text-lg font-bold text-gray-900">每日推荐</h2>
                  <span class="text-xs text-gray-400">根据你的网易云账号生成</span>
                </div>
                <button
                  @click="playOnlineList(discover.daily_songs, 0)"
                  class="inline-flex items-center gap-1 px-3 py-1 rounded-full bg-blue-50 text-blue-600 hover:bg-blue-100 text-xs font-medium transition cursor-pointer"
                >
                  <Icon icon="mdi:play" class="w-3.5 h-3.5" />
                  <span>播放全部</span>
                </button>
              </div>
              <div class="grid grid-cols-1 md:grid-cols-2 gap-1 bg-[#f5f5f7]/75 rounded-[20px] p-2 sm:p-2.5 border border-black/[0.04]">
                <div
                  v-for="(track, idx) in discover.daily_songs.slice(0, 10)"
                  :key="track.id"
                  @click="playOnlineList(discover.daily_songs, idx)"
                  class="flex items-center justify-between py-2 px-2.5 rounded-[12px] transition cursor-pointer"
                  :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                >
                  <div class="flex items-center flex-1 min-w-0 pr-2">
                    <div class="relative w-10 h-10 rounded-[9px] bg-[#f2f2f7] overflow-hidden mr-3 shrink-0 ring-1 ring-inset ring-black/[0.06]">
                      <img
                        :src="track.track_cover ? getNeteaseImageUrl(track.track_cover, 120) : DEFAULT_TRACK_COVER"
                        alt=""
                        loading="lazy"
                        referrerpolicy="no-referrer"
                        @error="$event.target.src = DEFAULT_TRACK_COVER"
                        class="w-full h-full object-cover"
                      />
                      <div v-if="isPlayingTrack(track)" class="absolute inset-0 bg-black/40 flex items-center justify-center text-white">
                        <PlayingBars :playing="player.isPlaying" size="sm" />
                      </div>
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-1.5">
                        <span class="text-sm font-medium truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                        <span
                          v-if="track.local_track_id"
                          class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                        >本地</span>
                      </div>
                      <div class="text-xs text-[#86868b] truncate">{{ track.artist_name }}</div>
                    </div>
                  </div>
                  <button
                    type="button"
                    @click.stop="openTrackMenu(track, 'online')"
                    class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                    title="更多操作"
                  >
                    <span class="more-dots"><i></i><i></i><i></i></span>
                  </button>
                </div>
              </div>
            </section>

            <!-- 板块 1：推荐歌单 -->
            <section v-if="discover.playlists.length > 0">
              <div class="flex items-center justify-between mb-3 px-1">
                <h2 class="text-base sm:text-lg font-bold text-gray-900">推荐歌单</h2>
                <button
                  @click="loadDiscoverHome(true)"
                  class="text-xs text-gray-400 hover:text-gray-600 transition cursor-pointer"
                >
                  刷新
                </button>
              </div>
              <div class="flex gap-3.5 overflow-x-auto pb-2 md:grid md:grid-cols-6 md:overflow-visible hide-scrollbar">
                <div
                  v-for="pl in discover.playlists.slice(0, 12)"
                  :key="pl.id"
                  @click="openDiscoverDetail('playlist', pl.id)"
                  class="w-32 sm:w-36 md:w-auto shrink-0 group cursor-pointer"
                >
                  <div class="relative aspect-square rounded-2xl overflow-hidden bg-gray-100 shadow-sm group-hover:shadow-md transition-shadow">
                    <img
                      :src="pl.cover ? getNeteaseImageUrl(pl.cover, 300) : DEFAULT_TRACK_COVER"
                      :alt="pl.name"
                      loading="lazy"
                      referrerpolicy="no-referrer"
                      @error="$event.target.src = DEFAULT_TRACK_COVER"
                      class="w-full h-full object-cover"
                    />
                    <div
                      v-if="pl.play_count"
                      class="absolute top-1.5 right-1.5 px-1.5 py-0.5 rounded-full bg-black/50 text-white text-[10px] font-medium backdrop-blur-sm"
                    >
                      {{ formatPlayCount(pl.play_count) }}
                    </div>
                  </div>
                  <div class="mt-2 text-xs sm:text-[13px] font-medium text-gray-800 line-clamp-2 leading-snug group-hover:text-blue-600 transition-colors">
                    {{ pl.name }}
                  </div>
                </div>
              </div>
            </section>

            <!-- 板块 2：新碟上架 -->
            <section v-if="discover.new_albums.length > 0">
              <div class="flex items-center justify-between mb-3 px-1">
                <h2 class="text-base sm:text-lg font-bold text-gray-900">新碟上架</h2>
              </div>
              <div class="flex gap-3.5 overflow-x-auto pb-2 md:grid md:grid-cols-6 md:overflow-visible hide-scrollbar">
                <div
                  v-for="al in discover.new_albums.slice(0, 12)"
                  :key="al.id"
                  @click="openDiscoverDetail('album', al.id)"
                  class="w-32 sm:w-36 md:w-auto shrink-0 group cursor-pointer"
                >
                  <div class="relative aspect-square rounded-2xl overflow-hidden bg-gray-100 shadow-sm group-hover:shadow-md transition-shadow">
                    <img
                      :src="al.cover ? getNeteaseImageUrl(al.cover, 300) : DEFAULT_TRACK_COVER"
                      :alt="al.name"
                      loading="lazy"
                      referrerpolicy="no-referrer"
                      @error="$event.target.src = DEFAULT_TRACK_COVER"
                      class="w-full h-full object-cover"
                    />
                  </div>
                  <div class="mt-2 text-xs sm:text-[13px] font-semibold text-gray-800 truncate group-hover:text-blue-600 transition-colors">
                    {{ al.name }}
                  </div>
                  <div class="text-[11px] text-gray-400 truncate mt-0.5">
                    {{ al.artist_name }}
                  </div>
                </div>
              </div>
            </section>

            <!-- 板块 3：热门榜单 -->
            <section v-if="discover.toplists.length > 0">
              <div class="flex flex-wrap items-center justify-between gap-2 mb-3 px-1">
                <div class="flex flex-wrap items-center gap-2.5">
                  <h2 class="text-base sm:text-lg font-bold text-[#1d1d1f]">热门榜单</h2>
                  <div class="ios-segmented">
                    <button
                      v-for="(tl, idx) in discover.toplists"
                      :key="tl.id"
                      type="button"
                      @click="activeToplistIdx = idx"
                      class="ios-segmented-item"
                      :class="{ 'is-active': activeToplistIdx === idx }"
                    >
                      {{ tl.name }}
                    </button>
                  </div>
                </div>
                <div class="flex items-center gap-2" v-if="currentToplist">
                  <button
                    @click="playOnlineList(currentToplist.tracks, 0)"
                    class="inline-flex items-center gap-1 px-3 py-1 rounded-full bg-[#0071e3]/10 text-[#0071e3] hover:bg-[#0071e3]/15 text-xs font-semibold transition cursor-pointer"
                  >
                    <Icon icon="mdi:play" class="w-3.5 h-3.5" />
                    <span>播放榜单</span>
                  </button>
                  <button
                    @click="openDiscoverDetail('playlist', currentToplist.id)"
                    class="text-xs font-medium text-[#86868b] hover:text-[#0071e3] transition cursor-pointer"
                  >
                    查看全部 →
                  </button>
                </div>
              </div>

              <div
                v-if="currentToplist"
                class="grid grid-cols-1 md:grid-cols-2 gap-1 bg-[#f5f5f7]/75 rounded-[20px] p-2 sm:p-2.5 border border-black/[0.04]"
              >
                <div
                  v-for="(track, idx) in currentToplist.tracks"
                  :key="track.id"
                  @click="playOnlineList(currentToplist.tracks, idx)"
                  class="flex items-center justify-between py-2 px-2.5 rounded-[12px] transition cursor-pointer"
                  :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                >
                  <div class="flex items-center flex-1 min-w-0 pr-2">
                    <span
                      class="w-6 text-center text-xs font-bold tabular-nums shrink-0 mr-2 flex items-center justify-center"
                      :class="isPlayingTrack(track) ? 'text-[#0071e3]' : idx < 3 ? 'text-[#ff9500]' : 'text-[#86868b]'"
                    >
                      <PlayingBars v-if="isPlayingTrack(track)" :playing="player.isPlaying" size="sm" />
                      <template v-else>{{ idx + 1 }}</template>
                    </span>
                    <div class="w-10 h-10 rounded-[9px] bg-[#f2f2f7] overflow-hidden mr-3 shrink-0 ring-1 ring-inset ring-black/[0.06]">
                      <img
                        :src="track.track_cover ? getNeteaseImageUrl(track.track_cover, 120) : DEFAULT_TRACK_COVER"
                        alt=""
                        loading="lazy"
                        referrerpolicy="no-referrer"
                        @error="$event.target.src = DEFAULT_TRACK_COVER"
                        class="w-full h-full object-cover"
                      />
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-1.5">
                        <span class="text-sm font-medium truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                        <span
                          v-if="track.local_track_id"
                          class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                        >本地</span>
                      </div>
                      <div class="text-xs text-[#86868b] truncate">{{ track.artist_name }}</div>
                    </div>
                  </div>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <span class="text-xs text-[#86868b] tabular-nums">{{ formatDuration(track.duration) }}</span>
                    <button
                      type="button"
                      @click.stop="openTrackMenu(track, 'online')"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                      title="更多操作"
                    >
                      <span class="more-dots"><i></i><i></i><i></i></span>
                    </button>
                  </div>
                </div>
              </div>
            </section>

            <!-- 板块 4：推荐新歌 -->
            <section v-if="discover.new_songs.length > 0">
              <div class="flex items-center justify-between mb-3 px-1">
                <h2 class="text-base sm:text-lg font-bold text-gray-900">推荐新歌</h2>
                <button
                  @click="playOnlineList(discover.new_songs, 0)"
                  class="inline-flex items-center gap-1 px-3 py-1 rounded-full bg-blue-50 text-blue-600 hover:bg-blue-100 text-xs font-medium transition cursor-pointer"
                >
                  <Icon icon="mdi:play" class="w-3.5 h-3.5" />
                  <span>播放全部</span>
                </button>
              </div>
              <div class="grid grid-cols-1 md:grid-cols-2 gap-1 bg-[#f5f5f7]/75 rounded-[20px] p-2 sm:p-2.5 border border-black/[0.04]">
                <div
                  v-for="(track, idx) in discover.new_songs"
                  :key="track.id"
                  @click="playOnlineList(discover.new_songs, idx)"
                  class="flex items-center justify-between py-2 px-2.5 rounded-[12px] transition cursor-pointer"
                  :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                >
                  <div class="flex items-center flex-1 min-w-0 pr-2">
                    <div class="relative w-10 h-10 rounded-[9px] bg-[#f2f2f7] overflow-hidden mr-3 shrink-0 ring-1 ring-inset ring-black/[0.06]">
                      <img
                        :src="track.track_cover ? getNeteaseImageUrl(track.track_cover, 120) : DEFAULT_TRACK_COVER"
                        alt=""
                        loading="lazy"
                        referrerpolicy="no-referrer"
                        @error="$event.target.src = DEFAULT_TRACK_COVER"
                        class="w-full h-full object-cover"
                      />
                      <div v-if="isPlayingTrack(track)" class="absolute inset-0 bg-black/40 flex items-center justify-center text-white">
                        <PlayingBars :playing="player.isPlaying" size="sm" />
                      </div>
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-1.5">
                        <span class="text-sm font-medium truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                        <span
                          v-if="track.local_track_id"
                          class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                        >本地</span>
                      </div>
                      <div class="text-xs text-[#86868b] truncate">
                        {{ track.artist_name }}<template v-if="track.album_title"> · {{ track.album_title }}</template>
                      </div>
                    </div>
                  </div>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <span class="text-xs text-[#86868b] tabular-nums">{{ formatDuration(track.duration) }}</span>
                    <button
                      type="button"
                      @click.stop="openTrackMenu(track, 'online')"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                      title="更多操作"
                    >
                      <span class="more-dots"><i></i><i></i><i></i></span>
                    </button>
                  </div>
                </div>
              </div>
            </section>
          </template>
        </div>

        <!-- ==================== 1. 已输入关键词：聚合搜索结果 ==================== -->
        <div v-else class="space-y-6">
          <!-- 本地音乐（置顶） -->
          <div v-if="localLoading && localTracks.length === 0" class="flex items-center justify-center py-6">
            <div class="animate-spin rounded-full h-5 w-5 border-b-2 border-blue-500"></div>
            <span class="ml-2.5 text-sm text-gray-500">正在检索本地曲库...</span>
          </div>

          <div v-if="localTracks.length > 0">
            <div class="text-sm font-semibold text-[#1d1d1f] mb-2 px-1 flex items-center gap-2">
              <span>本地音乐</span>
              <span class="text-xs font-medium text-[#86868b] bg-[#f2f2f7] px-2 py-0.5 rounded-full tabular-nums">{{ localCount }} 首</span>
            </div>
            <div class="bg-[#f5f5f7]/75 rounded-[20px] p-1.5 sm:p-2 border border-black/[0.04] space-y-0.5">
              <div
                v-for="(track, index) in localTracks"
                :key="track.id"
                :data-track-id="track.id"
                class="group flex items-center justify-between py-2.5 px-2.5 rounded-[12px] transition cursor-pointer"
                :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                @click="playTrack(track, index, 'local')"
              >
                <div class="flex items-center flex-1 min-w-0">
                  <div class="relative w-10 h-10 sm:w-11 sm:h-11 bg-[#f2f2f7] rounded-[9px] mr-3 shrink-0 overflow-hidden ring-1 ring-inset ring-black/[0.06]">
                    <img :src="track.track_cover || DEFAULT_TRACK_COVER" alt="cover" loading="lazy" @error="$event.target.src = DEFAULT_TRACK_COVER" class="w-full h-full object-cover">
                    <div v-if="isPlayingTrack(track)" class="absolute inset-0 bg-black/40 flex items-center justify-center text-white">
                      <PlayingBars :playing="player.isPlaying" size="sm" />
                    </div>
                  </div>
                  <div class="flex flex-col truncate min-w-0">
                    <span class="font-medium text-sm sm:text-[15px] truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                    <span class="text-xs text-[#86868b] truncate">{{ track.artist_name }}</span>
                  </div>
                </div>
                <div class="hidden sm:block w-24 md:w-1/4 text-xs sm:text-sm text-[#86868b] truncate mx-2">{{ track.album_title || '未知专辑' }}</div>
                <div class="hidden lg:flex w-16 justify-center">
                  <span
                    class="uppercase tracking-wider tabular-nums"
                    :class="isLossless(track.format)
                      ? 'px-1.5 py-[1px] rounded-[4px] text-[10px] font-medium text-[#6e6e73] border border-black/[0.14]'
                      : 'text-[10px] font-medium text-[#a1a1a6]'"
                  >{{ track.format || '-' }}</span>
                </div>
                <div class="w-14 sm:w-16 text-xs sm:text-sm text-[#86868b] text-right pr-2 tabular-nums">{{ formatDuration(track.duration) }}</div>
                <button
                  type="button"
                  @click.stop="openTrackMenu(track, 'local')"
                  class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                  title="更多操作"
                >
                  <span class="more-dots"><i></i><i></i><i></i></span>
                </button>
              </div>
            </div>
          </div>

          <!-- 在线搜索 iOS 分段控制器 -->
          <div>
            <div class="flex flex-wrap items-center justify-between gap-2 mb-3 px-1">
              <div class="ios-segmented">
                <button
                  type="button"
                  @click="switchSearchTab('online')"
                  class="ios-segmented-item"
                  :class="{ 'is-active': activeSearchTab === 'online' }"
                >
                  在线曲库
                  <span v-if="onlineTotal > 0" class="ml-1 opacity-70 text-xs tabular-nums">({{ onlineTotal }})</span>
                </button>
                <button
                  type="button"
                  @click="switchSearchTab('bili')"
                  class="ios-segmented-item"
                  :class="{ 'is-active': activeSearchTab === 'bili' }"
                >
                  Bilibili 原生
                  <span v-if="biliCount > 0" class="ml-1 opacity-70 text-xs tabular-nums">({{ biliCount }})</span>
                </button>
              </div>

              <!-- B站过滤状态栏（切到 B站 Tab 时显示） -->
              <div v-if="activeSearchTab === 'bili'" class="flex flex-wrap items-center gap-1.5 text-xs">
                <span
                  v-if="!biliBypassFilter && biliMeta.append_keyword"
                  class="px-2 py-0.5 rounded-full bg-blue-50 text-blue-600"
                >
                  附加: {{ biliMeta.append_keyword }}
                </span>
                <span
                  v-if="!biliBypassFilter && biliMeta.max_duration_min > 0"
                  class="px-2 py-0.5 rounded-full bg-gray-100 text-gray-600"
                >
                  ≤{{ biliMeta.max_duration_min }}分钟
                </span>
                <span
                  v-if="!biliBypassFilter && biliMeta.filtered_out > 0"
                  class="px-2 py-0.5 rounded-full bg-gray-100 text-gray-500"
                >
                  已过滤 {{ biliMeta.filtered_out }} 条
                </span>
                <span
                  v-if="!biliBypassFilter && biliMeta.fallback_used"
                  class="px-2 py-0.5 rounded-full bg-[#fff7ed] text-orange-500"
                >
                  附加词无结果，已回落原词
                </span>
                <button
                  @click="toggleBiliBypassFilter"
                  class="px-2.5 py-0.5 rounded-full border border-gray-200 bg-white text-gray-600 hover:text-blue-600 hover:border-blue-200 transition cursor-pointer"
                >
                  {{ biliBypassFilter ? '恢复过滤规则' : '本次关闭过滤' }}
                </button>
              </div>
            </div>

            <!-- Tab 1：在线曲库（网易云精准结果） -->
            <div v-show="activeSearchTab === 'online'">
              <div v-if="onlineLoading && onlineTracks.length === 0" class="flex items-center justify-center py-12">
                <div class="animate-spin rounded-full h-6 w-6 border-b-2 border-blue-500"></div>
                <span class="ml-3 text-sm text-gray-500">正在检索在线曲库...</span>
              </div>
              <div v-else-if="!onlineLoading && onlineTracks.length === 0" class="text-center py-12 text-sm text-gray-400">
                未找到匹配的在线歌曲
              </div>
              <div v-else class="bg-[#f5f5f7]/75 rounded-[20px] p-1.5 sm:p-2 border border-black/[0.04] space-y-0.5">
                <div
                  v-for="(track, index) in onlineTracks"
                  :key="track.id"
                  @click="playOnlineList(onlineTracks, index)"
                  class="group flex items-center justify-between py-2.5 px-2.5 rounded-[12px] transition cursor-pointer"
                  :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                >
                  <div class="flex items-center flex-1 min-w-0 pr-2">
                    <div class="relative w-10 h-10 sm:w-11 sm:h-11 bg-[#f2f2f7] rounded-[9px] mr-3 shrink-0 overflow-hidden ring-1 ring-inset ring-black/[0.06]">
                      <img
                        :src="track.track_cover ? getNeteaseImageUrl(track.track_cover, 120) : DEFAULT_TRACK_COVER"
                        alt="cover"
                        loading="lazy"
                        referrerpolicy="no-referrer"
                        @error="$event.target.src = DEFAULT_TRACK_COVER"
                        class="w-full h-full object-cover"
                      />
                      <div v-if="isPlayingTrack(track)" class="absolute inset-0 bg-black/40 flex items-center justify-center text-white">
                        <PlayingBars :playing="player.isPlaying" size="sm" />
                      </div>
                    </div>
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-1.5 min-w-0">
                        <span class="font-medium text-sm sm:text-[15px] truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                        <span
                          v-if="track.local_track_id"
                          class="px-1.5 py-0.5 rounded text-[10px] font-semibold bg-[#e8f8f0] text-green-600 shrink-0"
                        >本地</span>
                      </div>
                      <div class="text-xs text-[#86868b] truncate">{{ track.artist_name }}</div>
                    </div>
                  </div>
                  <div class="hidden sm:block w-28 md:w-1/4 text-xs sm:text-sm text-[#86868b] truncate mx-2">
                    {{ track.album_title || '-' }}
                  </div>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <span class="text-xs text-[#86868b] tabular-nums w-10 text-right">{{ formatDuration(track.duration) }}</span>
                    <button
                      type="button"
                      @click.stop="openTrackMenu(track, 'online')"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                      title="更多操作"
                    >
                      <span class="more-dots"><i></i><i></i><i></i></span>
                    </button>
                  </div>
                </div>
              </div>

              <!-- 在线搜索分页加载更多 -->
              <div v-if="onlineHasMore && onlineTracks.length > 0" class="flex justify-center mt-4">
                <button
                  @click="loadMoreOnline"
                  :disabled="onlineLoading"
                  class="px-5 py-2 rounded-full bg-white border border-gray-200 text-xs sm:text-sm text-gray-600 hover:text-blue-600 hover:border-blue-200 transition cursor-pointer disabled:opacity-50"
                >
                  {{ onlineLoading ? '加载中...' : '加载更多结果' }}
                </button>
              </div>
            </div>

            <!-- Tab 2：Bilibili 原生搜索 -->
            <div v-show="activeSearchTab === 'bili'">
              <div v-if="biliLoading && biliTracks.length === 0" class="flex items-center justify-center py-12">
                <div class="animate-spin rounded-full h-6 w-6 border-b-2 border-pink-400"></div>
                <span class="ml-3 text-sm text-gray-500">正在检索 Bilibili...</span>
              </div>
              <div v-else-if="!biliLoading && biliTracks.length === 0" class="text-center py-12 text-sm text-gray-400">
                未找到匹配的 Bilibili 视频
              </div>
              <div v-else class="bg-[#f5f5f7]/75 rounded-[20px] p-1.5 sm:p-2 border border-black/[0.04] space-y-0.5">
                <div
                  v-for="(track, index) in biliTracks"
                  :key="track.id"
                  :data-track-id="track.id"
                  class="group flex items-center justify-between py-2.5 px-2.5 rounded-[12px] transition cursor-pointer"
                  :class="isPlayingTrack(track) ? 'bg-[#0071e3]/[0.08]' : 'hover:bg-white'"
                  @click="playTrack(track, index, 'bili')"
                >
                  <div class="flex items-center flex-1 min-w-0 pr-2">
                    <div class="relative w-10 h-10 sm:w-11 sm:h-11 bg-[#f2f2f7] rounded-[9px] mr-3 shrink-0 overflow-hidden ring-1 ring-inset ring-black/[0.06]">
                      <img
                        :src="track.track_cover ? getBiliImageUrl(track.track_cover, 'small') : DEFAULT_TRACK_COVER"
                        alt="cover"
                        loading="lazy"
                        referrerpolicy="no-referrer"
                        @error="$event.target.src = DEFAULT_TRACK_COVER"
                        class="w-full h-full object-cover"
                      />
                      <div v-if="isPlayingTrack(track)" class="absolute inset-0 bg-black/40 flex items-center justify-center text-white">
                        <PlayingBars :playing="player.isPlaying" size="sm" />
                      </div>
                    </div>
                    <div class="flex flex-col truncate min-w-0">
                      <span class="font-medium text-sm sm:text-[15px] truncate" :class="isPlayingTrack(track) ? 'text-[#0071e3] font-semibold' : 'text-[#1d1d1f]'">{{ track.title }}</span>
                      <span class="text-xs text-[#86868b] truncate">{{ track.author }}</span>
                    </div>
                  </div>
                  <div class="flex items-center gap-1.5 shrink-0">
                    <span v-if="track.original_duration" class="text-xs text-[#86868b] tabular-nums">{{ track.original_duration }}</span>
                    <button
                      type="button"
                      @click.stop="openTrackMenu(track, 'bili')"
                      class="w-8 h-8 rounded-full flex items-center justify-center text-[#86868b] hover:text-[#1d1d1f] hover:bg-black/[0.06] active:scale-90 transition cursor-pointer shrink-0"
                      title="更多操作"
                    >
                      <span class="more-dots"><i></i><i></i><i></i></span>
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>

      </div>
    </div>

    <!-- iOS 统一歌曲操作弹窗 -->
    <IosActionSheet
      v-model="showActionSheet"
      :title="activeMenuTrack?.title || ''"
      :subtitle="activeMenuTrack?.artist_name || activeMenuTrack?.author || ''"
      :cover="activeMenuCover"
      :items="actionSheetItems"
      @select="handleActionSheetSelect"
    />

    <TrackDetailModal v-model="showDetailModal" :track="activeMenuTrack" />
    <EditTrackModal v-model="showEditModal" :track="activeMenuTrack" @success="handleLocalEditSuccess" />
    <AddToPlaylistModal v-model="showAddToPlaylistModal" :track="activeMenuTrack" />

    <!-- 保存/下载结果提示 -->
    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, reactive, computed, onMounted, onActivated, onDeactivated } from 'vue'
import { useRouter } from 'vue-router'
import { Icon } from '@iconify/vue'
import request, { getBiliImageUrl, getNeteaseImageUrl } from '../api'
import AppleToast from '../components/AppleToast.vue'
import PlayingBars from '../components/PlayingBars.vue'
import IosActionSheet from '../components/IosActionSheet.vue'
import TrackDetailModal from '../components/TrackDetailModal.vue'
import EditTrackModal from '../components/EditTrackModal.vue'
import AddToPlaylistModal from '../components/AddToPlaylistModal.vue'
import { useTokenExists } from '../composables/useTokenExists'
import { usePlayerStore } from '../stores/player'
import { trackFingerprint } from '../utils/streamUrl'
import { directDownloadTrack } from '../utils/directDownload'
import { DEFAULT_TRACK_COVER } from '../utils/placeholderCover'

const emit = defineEmits(['play'])
const router = useRouter()
const hasToken = useTokenExists()
const player = usePlayerStore()

const isLossless = (fmt) => {
  return ['FLAC', 'WAV', 'ALAC', 'APE'].includes(String(fmt || '').toUpperCase())
}

// ===== 统一 iOS 操作弹窗（保存到 NAS + 直接下载） =====
const showActionSheet = ref(false)
const activeMenuTrack = ref(null)
const activeMenuKind = ref('online') // 'local' | 'online' | 'bili'
const downloadingDirect = ref(false)
const showDetailModal = ref(false)
const showEditModal = ref(false)
const showAddToPlaylistModal = ref(false)

const activeMenuCover = computed(() => {
  const t = activeMenuTrack.value
  if (!t || !t.track_cover) return DEFAULT_TRACK_COVER
  if (activeMenuKind.value === 'bili') return getBiliImageUrl(t.track_cover, 'small')
  if (activeMenuKind.value === 'online') return getNeteaseImageUrl(t.track_cover, 120)
  return t.track_cover
})

const actionSheetItems = computed(() => {
  const t = activeMenuTrack.value
  if (!t) return []
  if (activeMenuKind.value === 'local') {
    const items = [
      { id: 'detail', label: '歌曲详情', icon: 'mdi:information-outline', chevron: true },
      { id: 'direct_download', label: '直接下载', icon: 'mdi:cloud-download' },
    ]
    if (hasToken.value) {
      items.push({ id: 'add-to-playlist', label: '添加到播放列表', icon: 'mdi:playlist-plus', chevron: true })
      items.push({ id: 'edit', label: '编辑歌曲信息', icon: 'mdi:pencil', chevron: true })
    }
    return items
  }

  const items = []
  if (hasToken.value) {
    const alreadyLocal = !!(t.local_track_id || t.saved)
    items.push({
      id: 'save_nas',
      label: t.saving ? '正在保存到 NAS…' : alreadyLocal ? '已在 NAS 曲库中' : '保存到 NAS 曲库',
      sublabel: alreadyLocal ? '本地已有无损副本' : '自动匹配高清封面与歌词并入库',
      icon: alreadyLocal ? 'mdi:check-circle' : 'mdi:content-save-outline',
      accent: alreadyLocal ? 'green' : undefined,
      loading: !!t.saving,
      disabled: alreadyLocal,
      keepOpen: true,
    })
  }
  items.push({
    id: 'direct_download',
    label: downloadingDirect.value ? '正在封装封面与歌词…' : '直接下载',
    sublabel: '自动内嵌封面与歌词，直接保存到本机',
    icon: 'mdi:cloud-download',
    loading: downloadingDirect.value,
    keepOpen: false,
  })
  return items
})

const openTrackMenu = (track, kind) => {
  activeMenuTrack.value = track
  activeMenuKind.value = kind
  showActionSheet.value = true
}

const handleActionSheetSelect = async (item) => {
  const track = activeMenuTrack.value
  if (!track) return
  if (item.id === 'detail') {
    showDetailModal.value = true
  } else if (item.id === 'add-to-playlist') {
    showAddToPlaylistModal.value = true
  } else if (item.id === 'edit') {
    showEditModal.value = true
  } else if (item.id === 'save_nas') {
    if (activeMenuKind.value === 'bili') {
      await saveBiliTrack(track)
    } else {
      await saveOnlineTrack(track)
    }
  } else if (item.id === 'direct_download') {
    await handleDirectDownload(track, activeMenuKind.value)
  }
}

const handleDirectDownload = async (track, kind) => {
  if (downloadingDirect.value) return
  downloadingDirect.value = true
  const needPack = !(kind === 'local' || (kind === 'online' && track.local_track_id))
  if (needPack) {
    showToast(`正在为「${track.title}」封装封面与歌词，请稍候…`, 'info')
  }
  try {
    const msg = await directDownloadTrack(track, kind)
    showToast(msg, 'success')
  } catch (err) {
    showToast(err?.message || '下载失败，请稍后重试', 'error')
  } finally {
    downloadingDirect.value = false
  }
}

const handleLocalEditSuccess = (updated) => {
  if (!updated) return
  const target = localTracks.value.find((t) => t.id === updated.id)
  if (target) Object.assign(target, updated)
}

const isPlayingTrack = (track) => {
  if (!player.currentTrack || !track) return false
  return trackFingerprint(player.currentTrack) === trackFingerprint(track)
}

// ===== 搜索历史 =====
const SEARCH_HISTORY_KEY = 'nasmusic_search_history'
const loadSearchHistory = () => {
  try {
    const raw = JSON.parse(localStorage.getItem(SEARCH_HISTORY_KEY) || '[]')
    return Array.isArray(raw) ? raw.slice(0, 12) : []
  } catch {
    return []
  }
}
const searchHistory = ref(loadSearchHistory())

const saveSearchHistory = (kw) => {
  const s = (kw || '').trim()
  if (!s) return
  const next = [s, ...searchHistory.value.filter(item => item !== s)].slice(0, 12)
  searchHistory.value = next
  try { localStorage.setItem(SEARCH_HISTORY_KEY, JSON.stringify(next)) } catch {}
}

const clearHistory = () => {
  searchHistory.value = []
  try { localStorage.removeItem(SEARCH_HISTORY_KEY) } catch {}
}

const applyHistoryKeyword = (kw) => {
  searchKeyword.value = kw
  handleSearch()
}

// ===== 首页发现推荐 =====
const discoverLoading = ref(false)
const discoverLoaded = ref(false)
const activeToplistIdx = ref(0)
const discover = reactive({
  logged_in: false,
  daily_songs: [],
  playlists: [],
  new_albums: [],
  toplists: [],
  new_songs: [],
})

const currentToplist = computed(() => discover.toplists[activeToplistIdx.value] || null)

const decorateOnlineTrack = (t) => ({
  ...t,
  saving: false,
  saved: !!t.local_track_id,
})

const loadDiscoverHome = async (force = false) => {
  if (discoverLoading.value) return
  if (discoverLoaded.value && !force) return
  discoverLoading.value = true
  try {
    const res = await request.get('/discover/home/', { timeout: 20000 })
    const d = res.data || {}
    discover.logged_in = !!d.logged_in
    discover.daily_songs = (d.daily_songs || []).map(decorateOnlineTrack)
    discover.playlists = d.playlists || []
    discover.new_albums = d.new_albums || []
    discover.toplists = (d.toplists || []).map((tl) => ({
      ...tl,
      tracks: (tl.tracks || []).map(decorateOnlineTrack),
    }))
    discover.new_songs = (d.new_songs || []).map(decorateOnlineTrack)
    discoverLoaded.value = true
  } catch (err) {
    console.error('加载发现页失败:', err)
  } finally {
    discoverLoading.value = false
  }
}

const openDiscoverDetail = (type, id) => {
  router.push(`/discover/${type}/${id}`)
}

// ===== 搜索状态 =====
const searchKeyword = ref('')
const activeSearchTab = ref('online') // 'online' | 'bili'
const searchInput = ref(null)
const scrollContainer = ref(null)
const searchContainer = ref(null)
const highlightedTrackId = ref(null)
const scrollPosition = ref(0)
let searchTimer = null
let currentController = null

// 本地搜索
const localTracks = ref([])
const localCount = ref(0)
const localPage = ref(1)
const localAllLoaded = ref(false)
const localLoading = ref(false)

// 网易云在线搜索
const onlineTracks = ref([])
const onlineTotal = ref(0)
const onlinePage = ref(1)
const onlineHasMore = ref(false)
const onlineLoading = ref(false)

// B站原生搜索
const biliTracks = ref([])
const biliCount = ref(0)
const biliLoading = ref(false)
const biliSearchedKeyword = ref('')
const biliBypassFilter = ref(false)
const biliMeta = reactive({
  append_keyword: '',
  filtered_out: 0,
  fallback_used: false,
  max_duration_min: 0,
})

const handleSearch = () => {
  if (searchTimer) {
    clearTimeout(searchTimer)
    searchTimer = null
  }
  searchTimer = setTimeout(() => {
    if (currentController) {
      currentController.abort()
      currentController = null
    }
    const kw = searchKeyword.value.trim()
    if (!kw) {
      resetSearchResults()
      return
    }
    saveSearchHistory(kw)
    currentController = new AbortController()
    localPage.value = 1
    localAllLoaded.value = false
    onlinePage.value = 1
    onlineHasMore.value = false
    biliSearchedKeyword.value = ''
    biliBypassFilter.value = false

    fetchLocalTracks(currentController.signal)
    fetchOnlineTracks(currentController.signal, 1)
    if (activeSearchTab.value === 'bili') {
      fetchBiliTracks(currentController.signal)
    }
  }, 450)
}

const resetSearchResults = () => {
  localTracks.value = []
  localCount.value = 0
  onlineTracks.value = []
  onlineTotal.value = 0
  onlineHasMore.value = false
  biliTracks.value = []
  biliCount.value = 0
  biliSearchedKeyword.value = ''
}

const fetchLocalTracks = async (signal) => {
  if (localLoading.value) return
  localLoading.value = true
  try {
    const res = await request
      .get('/tracks/', {
        params: {
          page: localPage.value,
          size: 50,
          ordering: '-added_at',
          search: searchKeyword.value.trim(),
        },
        signal,
      })
      .catch(() => ({ data: { results: [], count: 0 } }))
    const rows = res.data?.results || []
    localTracks.value = localPage.value > 1 ? [...localTracks.value, ...rows] : rows
    localCount.value = res.data?.count || localTracks.value.length
    if (rows.length < 50 || !res.data?.next) {
      localAllLoaded.value = true
    }
  } catch (err) {
    if (err.name !== 'CanceledError' && err.name !== 'AbortError') {
      console.error('搜索本地曲库失败:', err)
    }
  } finally {
    localLoading.value = false
  }
}

const fetchOnlineTracks = async (signal, pageNum = 1) => {
  onlineLoading.value = true
  try {
    const res = await request
      .get('/discover/search/', {
        params: { q: searchKeyword.value.trim(), page: pageNum, limit: 25 },
        signal,
        timeout: 15000,
      })
      .catch(() => ({ data: { results: [], total: 0, has_more: false } }))
    const rows = (res.data?.results || []).map(decorateOnlineTrack)
    onlineTracks.value = pageNum > 1 ? [...onlineTracks.value, ...rows] : rows
    onlineTotal.value = res.data?.total || onlineTracks.value.length
    onlineHasMore.value = !!res.data?.has_more
    onlinePage.value = pageNum
  } catch (err) {
    if (err.name !== 'CanceledError' && err.name !== 'AbortError') {
      console.error('在线曲库搜索失败:', err)
    }
  } finally {
    onlineLoading.value = false
  }
}

const loadMoreOnline = () => {
  if (onlineLoading.value || !onlineHasMore.value) return
  fetchOnlineTracks(undefined, onlinePage.value + 1)
}

const fetchBiliTracks = async (signal) => {
  const kw = searchKeyword.value.trim()
  if (!kw) return
  biliLoading.value = true
  try {
    const params = { keyword: kw }
    if (biliBypassFilter.value) params.raw = '1'
    const res = await request
      .get('/scraper/bili/search/', { params, signal, timeout: 15000 })
      .catch(() => ({ data: { results: [], count: 0 } }))
    biliTracks.value = (res.data?.results || []).map((item) => ({
      id: item.bvid,
      title: item.title,
      author: item.author,
      artist_name: item.author,
      track_cover: item.pic || item.cover || item.track_cover || '',
      duration: 0,
      is_bilibili: true,
      bvid: item.bvid,
      original_duration: item.duration,
      saving: false,
      saved: false,
    }))
    biliCount.value = res.data?.count || biliTracks.value.length
    biliMeta.append_keyword = res.data?.append_keyword || ''
    biliMeta.filtered_out = res.data?.filtered_out || 0
    biliMeta.fallback_used = !!res.data?.fallback_used
    biliMeta.max_duration_min = res.data?.max_duration_min || 0
    biliSearchedKeyword.value = kw
  } catch (err) {
    if (err.name !== 'CanceledError' && err.name !== 'AbortError') {
      console.error('B站搜索失败:', err)
    }
  } finally {
    biliLoading.value = false
  }
}

const switchSearchTab = (tab) => {
  activeSearchTab.value = tab
  const kw = searchKeyword.value.trim()
  if (tab === 'bili' && kw && biliSearchedKeyword.value !== kw) {
    fetchBiliTracks()
  }
}

const toggleBiliBypassFilter = () => {
  biliBypassFilter.value = !biliBypassFilter.value
  fetchBiliTracks()
}

const handleScroll = (e) => {
  if (!searchKeyword.value.trim()) return
  const { scrollTop, clientHeight, scrollHeight } = e.target
  if (scrollTop + clientHeight >= scrollHeight - 60) {
    if (!localAllLoaded.value && !localLoading.value && localTracks.value.length > 0) {
      localPage.value++
      fetchLocalTracks()
    }
  }
}

const playTrack = (track, index, source) => {
  emit('play', { track, index, tracks: source === 'bili' ? biliTracks.value : localTracks.value, source })
}

const playOnlineList = (list, index) => {
  if (!list || !list[index]) return
  emit('play', { track: list[index], index, tracks: list, source: 'online' })
}

// ===== 保存歌曲到 NAS =====
const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (message, type = 'success') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

const saveOnlineTrack = async (track) => {
  if (track.saving || track.saved) return
  track.saving = true
  try {
    const res = await request.post(
      '/online/download/',
      {
        netease_id: track.netease_id,
        title: track.title,
        artist_name: track.artist_name,
        album_title: track.album_title,
        track_cover: track.track_cover,
        duration_ms: track.duration_ms || Math.round((track.duration || 0) * 1000),
      },
      { timeout: 180000 }
    )
    track.saved = true
    if (res.data?.track_id) {
      track.local_track_id = res.data.track_id
      track.local_format = res.data.format || 'mp3'
    }
    showToast(res.data?.message || '已保存到音乐库', 'success')
    player.triggerLibraryRefresh()
  } catch (err) {
    showToast(err?.response?.data?.message || '保存失败，请稍后重试', 'error')
  } finally {
    track.saving = false
  }
}

const saveBiliTrack = async (track) => {
  if (track.saving || track.saved) return
  track.saving = true
  try {
    const res = await request.post(
      '/scraper/bili/download/',
      {
        bvid: track.bvid,
        title: track.title,
        author: track.author,
        cover: track.track_cover,
      },
      { timeout: 180000 }
    )
    track.saved = true
    showToast(res.data?.message || '已保存到音乐库', 'success')
    player.triggerLibraryRefresh()
  } catch (err) {
    showToast(err?.response?.data?.message || '保存失败，请稍后重试', 'error')
  } finally {
    track.saving = false
  }
}

const formatDuration = (seconds) => {
  if (!seconds) return '0:00'
  const mins = Math.floor(seconds / 60)
  const secs = Math.floor(seconds % 60)
  return `${mins}:${secs.toString().padStart(2, '0')}`
}

const formatPlayCount = (n) => {
  if (!n) return ''
  if (n >= 100000000) return `${(n / 100000000).toFixed(1)}亿`
  if (n >= 10000) return `${Math.round(n / 10000)}万`
  return String(n)
}

const clearSearch = () => {
  searchKeyword.value = ''
  resetSearchResults()
  searchInput.value?.focus()
}

onMounted(() => {
  loadDiscoverHome()
})

onActivated(() => {
  loadDiscoverHome()
  requestAnimationFrame(() => {
    if (scrollContainer.value) {
      scrollContainer.value.scrollTop = scrollPosition.value
    }
  })
})

onDeactivated(() => {
  if (searchTimer) {
    clearTimeout(searchTimer)
    searchTimer = null
  }
  if (scrollContainer.value) {
    scrollPosition.value = scrollContainer.value.scrollTop
  }
  if (currentController) {
    currentController.abort()
    currentController = null
  }
})
</script>

<style scoped>
.custom-scrollbar::-webkit-scrollbar {
  width: 6px;
}
.custom-scrollbar::-webkit-scrollbar-track {
  background: transparent;
}
.custom-scrollbar::-webkit-scrollbar-thumb {
  background-color: rgba(0, 0, 0, 0.1);
  border-radius: 20px;
}
.hide-scrollbar {
  -ms-overflow-style: none;
  scrollbar-width: none;
}
.hide-scrollbar::-webkit-scrollbar {
  display: none;
}
.more-dots {
  display: flex;
  align-items: center;
  gap: 2.5px;
  line-height: 0;
}
.more-dots i {
  display: block;
  width: 3.5px;
  height: 3.5px;
  border-radius: 50%;
  background-color: currentColor;
}
</style>
