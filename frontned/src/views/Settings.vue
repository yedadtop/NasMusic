<template>
  <div class="settings-page-canvas min-h-full bg-[#f5f5f7] apple-font text-[#1d1d1f]">
  <div class="max-w-3xl mx-auto px-4 sm:px-6 pt-6 sm:pt-8 pb-32">
    <div class="mb-6">
      <h1 class="text-[26px] sm:text-[30px] font-bold tracking-tight text-[#1d1d1f] mb-4">设置</h1>
      <div class="inline-flex items-center p-1 rounded-[13px] bg-[#e8e8ed]/85 max-w-full overflow-x-auto gap-0.5">
        <button
          v-if="hasToken"
          type="button"
          @click="activeTab = 'settings'"
          class="px-4 py-1.5 rounded-[10px] text-[14px] font-medium whitespace-nowrap transition-all cursor-pointer"
          :class="activeTab === 'settings' ? 'settings-tab-active bg-white text-[#1d1d1f] font-semibold shadow-xs' : 'text-[#6e6e73] hover:text-[#1d1d1f]'"
        >
          通用设置
        </button>
        <button
          v-if="hasToken"
          type="button"
          @click="activeTab = 'online'"
          class="px-4 py-1.5 rounded-[10px] text-[14px] font-medium whitespace-nowrap transition-all cursor-pointer"
          :class="activeTab === 'online' ? 'settings-tab-active bg-white text-[#1d1d1f] font-semibold shadow-xs' : 'text-[#6e6e73] hover:text-[#1d1d1f]'"
        >
          在线音源
        </button>
        <button
          v-if="hasToken"
          type="button"
          @click="activeTab = 'scraper'"
          class="px-4 py-1.5 rounded-[10px] text-[14px] font-medium whitespace-nowrap transition-all cursor-pointer"
          :class="activeTab === 'scraper' ? 'settings-tab-active bg-white text-[#1d1d1f] font-semibold shadow-xs' : 'text-[#6e6e73] hover:text-[#1d1d1f]'"
        >
          刮削
        </button>
        <button
          type="button"
          @click="activeTab = 'auth'"
          class="px-4 py-1.5 rounded-[10px] text-[14px] font-medium whitespace-nowrap transition-all cursor-pointer"
          :class="activeTab === 'auth' ? 'settings-tab-active bg-white text-[#1d1d1f] font-semibold shadow-xs' : 'text-[#6e6e73] hover:text-[#1d1d1f]'"
        >
          鉴权
        </button>
        <button
          v-if="hasToken"
          type="button"
          @click="activeTab = 'trash'"
          class="px-4 py-1.5 rounded-[10px] text-[14px] font-medium whitespace-nowrap transition-all cursor-pointer"
          :class="activeTab === 'trash' ? 'settings-tab-active bg-white text-[#1d1d1f] font-semibold shadow-xs' : 'text-[#6e6e73] hover:text-[#1d1d1f]'"
        >
          回收站
        </button>
      </div>
    </div>

    <AppleToast v-if="toastVisible" v-model="toastVisible" :message="toastMessage" :type="toastType" />
    <AppleConfirmModal
      v-if="activeTab === 'settings'"
      v-model="showConfirmModal"
      :title="confirmTitle"
      :message="confirmMessage"
      :confirm-text="confirmConfirmText"
      cancel-text="取消"
      @confirm="handleConfirm"
    />

    <div v-if="hasToken" v-show="activeTab === 'settings'" class="min-h-[600px]">

      <!-- 外观与黑夜模式 -->
      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex flex-wrap items-center justify-between gap-4">
          <div class="flex items-center">
            <div class="w-10 h-10 bg-[#1d1d1f] text-white rounded-[10px] flex items-center justify-center mr-4 shrink-0">
              <Icon :icon="theme.isDark.value ? 'mdi:weather-night' : 'mdi:weather-sunny'" class="w-5 h-5" />
            </div>
            <div>
              <h2 class="text-xl font-semibold tracking-tight">外观模式</h2>
              <p class="text-[13px] text-[#86868b] mt-0.5">切换浅色与 OLED 纯黑夜览界面</p>
            </div>
          </div>
          <div class="ios-segmented">
            <button
              type="button"
              @click="theme.setDark(false)"
              class="ios-segmented-item"
              :class="{ 'is-active': !theme.isDark.value }"
            >
              浅色模式
            </button>
            <button
              type="button"
              @click="theme.setDark(true)"
              class="ios-segmented-item"
              :class="{ 'is-active': theme.isDark.value }"
            >
              黑夜模式
            </button>
          </div>
        </div>
      </section>

      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex items-center mb-3">
          <div class="w-10 h-10 bg-[#fdf2e9] text-[#ff9500] rounded-[10px] flex items-center justify-center mr-4">
            <Upload class="w-5 h-5" />
          </div>
          <h2 class="text-xl font-semibold tracking-tight">上传歌曲</h2>
        </div>

        <p class="text-[15px] text-[#86868b] mb-6 leading-relaxed">
          将本地音乐文件分片上传到服务器，支持大文件（>100MB）传输，上传后自动入库。
        </p>

        <div
          class="border-2 border-dashed border-[#d2d2d7] rounded-[16px] p-8 text-center transition-all cursor-pointer"
          :class="isDragging ? 'border-[#0071e3] bg-[#f5f5f7]' : 'hover:border-[#0071e3] hover:bg-[#fafafa]'"
          @dragover.prevent="isDragging = true"
          @dragleave.prevent="isDragging = false"
          @drop.prevent="handleDrop"
          @click="triggerFileInput"
        >
          <input
            ref="fileInputRef"
            type="file"
            multiple
            accept=".mp3,.flac,.ogg,.m4a"
            class="hidden"
            @change="handleFileSelect"
          />
          <Upload class="w-12 h-12 text-[#86868b] mx-auto mb-4" />
          <p class="text-[15px] font-medium text-[#1d1d1f] mb-2">
            拖拽文件到此处，或<span class="text-[#0071e3]">点击选择</span>
          </p>
          <p class="text-[13px] text-[#86868b]">
            支持 MP3、FLAC、OGG、M4A 格式
          </p>
        </div>

        <div v-if="uploadQueue.length > 0" class="mt-6 space-y-3">
          <div
            v-for="item in uploadQueue"
            :key="item.id"
            class="bg-[#f5f5f7] rounded-[12px] p-4"
          >
            <div class="flex items-center justify-between mb-2">
              <div class="flex items-center gap-3 min-w-0">
                <span class="text-[14px] font-medium truncate">{{ item.filename }}</span>
              </div>
              <button
                v-if="item.status === 'pending' || item.status === 'uploading'"
                @click.stop="cancelUpload(item)"
                class="text-[#86868b] hover:text-[#ff3b30] transition-colors ml-2 flex-shrink-0"
              >
                <Close class="w-4 h-4" />
              </button>
              <span v-else-if="item.status === 'completed'" class="text-[#34c759]">
                <CircleCheck class="w-5 h-5" />
              </span>
              <span v-else-if="item.status === 'error'" class="text-[#ff3b30]">
                <Close class="w-5 h-5" />
              </span>
            </div>
            <div class="flex items-center gap-3">
              <el-progress
                :percentage="item.progress"
                :status="item.status === 'completed' ? 'success' : item.status === 'error' ? 'exception' : ''"
                :stroke-width="6"
                :show-text="false"
                color="#0071e3"
              />
              <span class="text-[12px] text-[#86868b] w-12 text-right flex-shrink-0">
                {{ item.progress }}%
              </span>
            </div>
            <p v-if="item.error" class="text-[12px] text-[#ff3b30] mt-1">{{ item.error }}</p>
          </div>
        </div>
      </section>

      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex items-center mb-3">
          <div class="w-10 h-10 bg-[#e8f2ff] text-[#0071e3] rounded-[10px] flex items-center justify-center mr-4">
            <FolderOpened class="w-5 h-5" />
          </div>
          <h2 class="text-xl font-semibold tracking-tight">媒体库路径</h2>
        </div>
        
        <p class="text-[15px] text-[#86868b] mb-6 leading-relaxed">
          配置服务器扫描音乐文件的本地物理路径。支持多级目录递归扫描。
        </p>

        <div class="flex flex-col gap-4">
          <el-input
            v-model="musicPath"
            placeholder="例如: /home/music 或 C:\Music"
            class="flex-1 custom-apple-input"
          />
          <div class="flex flex-col sm:flex-row gap-4">
            <div class="w-full sm:w-auto">
              <el-button
                type="primary"
                :loading="saving"
                @click="saveConfig"
                class="w-full custom-apple-button"
              >
                保存路径
              </el-button>
            </div>
            <div class="w-full sm:w-auto">
              <el-button
                type="primary"
                :loading="scanning"
                @click="startScan"
                class="w-full custom-apple-button"
              >
                立即扫描
              </el-button>
            </div>
          </div>
        </div>
      </section>

      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex items-center justify-between mb-3">
          <div class="flex items-center">
            <div class="w-10 h-10 bg-[#e8f8f0] text-[#34c759] rounded-[10px] flex items-center justify-center mr-4">
              <Icon icon="mdi:music-box-multiple" class="w-5 h-5" />
            </div>
            <h2 class="text-xl font-semibold tracking-tight">多设备同步播放</h2>
          </div>
          <el-switch
            :model-value="syncEnabled"
            @update:model-value="onSyncToggle"
          />
        </div>

        <p class="text-[15px] text-[#86868b] mb-4 leading-relaxed">
          开启后，家庭内网中所有开启此功能的设备将同步播放同一首歌、同一进度；任意设备均可控制播放、暂停、切歌与进度。控制操作需要令牌。
        </p>

        <div v-if="syncEnabled" class="space-y-3">
          <div class="flex flex-wrap items-center justify-between gap-2 text-[13px] text-[#86868b] bg-[#f5f5f7] rounded-[12px] px-4 py-3">
            <div class="flex items-center gap-3">
              <span class="w-2 h-2 rounded-full flex-shrink-0" :class="statusDotClass"></span>
              <span>{{ statusTextSync }}</span>
            </div>
            <span v-if="syncMetricsText" class="text-[12px] font-mono text-[#86868b]">
              {{ syncMetricsText }}
            </span>
          </div>

          <div class="bg-[#f5f5f7] rounded-[12px] px-4 py-3.5 space-y-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <span class="text-[14px] font-medium text-[#1d1d1f]">本机延迟微调</span>
                <span class="text-[12px] font-mono px-2 py-0.5 rounded-md bg-white text-[#1d1d1f] border border-gray-200/70">
                  {{ manualOffsetLabel }}
                </span>
              </div>
              <div class="flex items-center gap-2">
                <button
                  v-if="sync.manualOffsetMs.value !== 0"
                  type="button"
                  @click="sync.setManualOffsetMs(0)"
                  class="text-[12px] px-2.5 py-1 rounded-lg bg-white text-[#86868b] hover:text-[#1d1d1f] border border-gray-200/70 transition-colors cursor-pointer"
                >
                  归零
                </button>
                <button
                  type="button"
                  @click="onToggleCalibration"
                  class="text-[12px] font-medium px-3 py-1 rounded-lg transition-colors cursor-pointer"
                  :class="sync.calibrating.value
                    ? 'bg-[#ff3b30] text-white hover:bg-[#e03228]'
                    : 'bg-[#0071e3] text-white hover:bg-[#0062cc]'"
                >
                  {{ sync.calibrating.value ? '停止校准' : '节拍校准' }}
                </button>
              </div>
            </div>

            <div class="flex items-center gap-3">
              <span class="text-[11px] font-mono text-[#86868b] w-11">-300ms</span>
              <input
                type="range"
                min="-300"
                max="300"
                step="1"
                :value="sync.manualOffsetMs.value"
                @input="onOffsetSliderInput"
                class="flex-1 h-1.5 accent-[#0071e3] cursor-pointer"
              />
              <span class="text-[11px] font-mono text-[#86868b] w-11 text-right">+300ms</span>
            </div>

            <div class="flex flex-wrap items-center gap-1.5">
              <button
                v-for="delta in [-10, -5, -1, 1, 5, 10]"
                :key="delta"
                type="button"
                @click="nudgeManualOffset(delta)"
                class="text-[12px] font-mono px-2.5 py-1 rounded-lg bg-white text-[#1d1d1f] hover:bg-gray-100 active:scale-95 border border-gray-200/70 transition cursor-pointer"
              >
                {{ delta > 0 ? `+${delta}ms` : `${delta}ms` }}
              </button>
            </div>

            <p class="text-[12px] text-[#86868b] leading-relaxed">
              两台设备同时点「节拍校准」会每秒同步发出提示音。若听到两声「哒-哒」，在偏慢的设备上点「+」提前出声，调至完全重合为一声「哒」即可（仅保存于本机）。
            </p>
          </div>
        </div>
      </section>

      <!-- 数据备份与自动清理 -->
      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex items-center justify-between gap-4 mb-3">
          <div class="flex items-center">
            <div class="w-10 h-10 bg-[#e8f2ff] text-[#0071e3] rounded-[10px] flex items-center justify-center mr-4 shrink-0">
              <Icon icon="mdi:database-check" class="w-5 h-5" />
            </div>
            <div>
              <h2 class="text-xl font-semibold tracking-tight">数据备份与自动清理</h2>
              <p class="text-[13px] text-[#86868b] mt-0.5">SQLite WAL 热备（不中断听歌）与回收站过期清理</p>
            </div>
          </div>
          <el-switch
            :model-value="backupAutoEnabled"
            :disabled="savingBackupConfig"
            @update:model-value="onToggleBackupAuto"
          />
        </div>

        <div class="space-y-4 mt-5">
          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div class="bg-[#f5f5f7] rounded-[12px] px-4 py-3 flex items-center justify-between gap-2">
              <span class="text-[13.5px] font-medium text-[#1d1d1f]">保留备份份数</span>
              <div class="flex items-center gap-1">
                <button
                  v-for="n in [3, 7, 14, 30]"
                  :key="n"
                  type="button"
                  :disabled="savingBackupConfig"
                  @click="updateBackupKeepCount(n)"
                  class="px-2.5 py-1 rounded-[8px] text-[12px] font-semibold transition cursor-pointer"
                  :class="backupKeepCount === n
                    ? 'bg-[#0071e3] text-white'
                    : 'bg-white text-[#6e6e73] hover:text-[#1d1d1f]'"
                >
                  {{ n }}份
                </button>
              </div>
            </div>

            <div class="bg-[#f5f5f7] rounded-[12px] px-4 py-3 flex items-center justify-between gap-2">
              <span class="text-[13.5px] font-medium text-[#1d1d1f]">回收站清理</span>
              <div class="flex items-center gap-1 flex-wrap justify-end">
                <button
                  v-for="opt in trashRetentionOptions"
                  :key="opt.value"
                  type="button"
                  :disabled="savingBackupConfig"
                  @click="updateTrashRetention(opt.value)"
                  class="px-2 py-1 rounded-[8px] text-[12px] font-semibold transition cursor-pointer"
                  :class="trashRetentionDays === opt.value
                    ? 'bg-[#0071e3] text-white'
                    : 'bg-white text-[#6e6e73] hover:text-[#1d1d1f]'"
                >
                  {{ opt.label }}
                </button>
              </div>
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-3 pt-1">
            <el-button
              type="primary"
              :loading="creatingBackup"
              @click="triggerBackupNow"
              class="custom-apple-button"
            >
              立即备份
            </el-button>
            <span class="text-[12.5px] text-[#86868b] tabular-nums">
              已保存 {{ backups.length }} 份备份
            </span>
          </div>

          <div v-if="backups.length > 0" class="space-y-2 pt-1">
            <div
              v-for="item in backups"
              :key="item.filename"
              class="flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-[12px] bg-[#f5f5f7]"
            >
              <div class="min-w-0 flex-1">
                <div class="text-[13.5px] font-medium text-[#1d1d1f] truncate font-mono">{{ item.filename }}</div>
                <div class="text-[12px] text-[#86868b] mt-0.5 tabular-nums">
                  {{ formatBackupSize(item.size) }} · {{ formatBackupTime(item.created_at) }}
                </div>
              </div>
              <div class="flex items-center gap-1.5 shrink-0">
                <button
                  type="button"
                  @click="downloadBackupFile(item.filename)"
                  class="px-3 py-1.5 rounded-[9px] text-[12.5px] font-semibold bg-[#0071e3]/10 text-[#0071e3] hover:bg-[#0071e3] hover:text-white transition cursor-pointer"
                >
                  下载
                </button>
                <button
                  type="button"
                  @click="openDeleteBackupConfirm(item.filename)"
                  class="px-2.5 py-1.5 rounded-[9px] text-[12.5px] font-semibold bg-[#ff3b30]/10 text-[#ff3b30] hover:bg-[#ff3b30] hover:text-white transition cursor-pointer"
                >
                  删除
                </button>
              </div>
            </div>
          </div>
          <p v-else class="text-[12.5px] text-[#86868b]">
            暂无历史备份，点击「立即备份」即可生成第一份 SQLite 热备文件。
          </p>
        </div>
      </section>

      <section class="mb-10 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50">
        <div class="flex items-center justify-between mb-6">
          <div class="flex items-center">
            <Loading v-if="scanning" class="w-5 h-5 text-[#0071e3] animate-spin mr-3" />
            <CircleCheck v-else class="w-5 h-5 text-[#34c759] mr-3" />
            <span class="text-[17px] font-semibold">{{ statusText }}</span>
          </div>
          <span class="text-[13px] font-mono text-[#86868b] bg-[#f5f5f7] px-2 py-1 rounded-md">ID: #{{ scanTask.id }}</span>
        </div>

        <div class="space-y-6">
          <div>
            <div class="flex justify-between text-[13px] font-medium mb-2 text-[#86868b]">
              <span>总体进度</span>
              <span>{{ scanTask.progress }}%</span>
            </div>
            <el-progress 
              :percentage="scanTask.progress" 
              :status="scanTask.status === 'completed' ? 'success' : ''"
              :stroke-width="8"
              :show-text="false"
              color="#0071e3"
            />
          </div>

          <div class="grid grid-cols-5 gap-0 py-5 bg-[#f5f5f7] rounded-[14px]">
            <div class="text-center">
              <div class="text-[11px] font-semibold text-[#86868b] uppercase tracking-wider mb-1">已处理</div>
              <div class="text-[22px] font-bold text-[#1d1d1f]">{{ scanTask.processed }}</div>
            </div>
            <div class="text-center border-x border-gray-200/60">
              <div class="text-[11px] font-semibold text-[#86868b] uppercase tracking-wider mb-1">新增</div>
              <div class="text-[22px] font-bold text-[#34c759]">{{ scanTask.added }}</div>
            </div>
            <div class="text-center border-x border-gray-200/60">
              <div class="text-[11px] font-semibold text-[#86868b] uppercase tracking-wider mb-1">更新</div>
              <div class="text-[22px] font-bold text-[#0071e3]">{{ scanTask.updated }}</div>
            </div>
            <div class="text-center border-x border-gray-200/60">
              <div class="text-[11px] font-semibold text-[#86868b] uppercase tracking-wider mb-1">删除</div>
              <div class="text-[22px] font-bold text-[#ff3b30]">{{ scanTask.deleted }}</div>
            </div>
            <div class="text-center">
              <div class="text-[11px] font-semibold text-[#86868b] uppercase tracking-wider mb-1">总计</div>
              <div class="text-[22px] font-bold text-[#1d1d1f]">{{ scanTask.total }}</div>
            </div>
          </div>

          <div v-if="scanTask.current_file" class="text-[13px] text-[#86868b] truncate pb-1">
            正在处理: {{ scanTask.current_file }}
          </div>
        </div>
      </section>

      <section class="mt-12">
        <h2 class="text-[13px] font-semibold text-[#86868b] uppercase tracking-widest mb-4 ml-2">快捷键说明</h2>
        <div class="bg-white rounded-[20px] shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 overflow-hidden">
          <div class="divide-y divide-gray-100">
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">播放 / 暂停</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">Space</kbd>
                <span class="text-gray-400">/</span>
                <kbd class="apple-kbd">P</kbd>
              </div>
            </div>
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">上一首</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">Q</kbd>
                <span class="text-gray-400">/</span>
                <kbd class="apple-kbd">←</kbd>
              </div>
            </div>
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">下一首</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">E</kbd>
                <span class="text-gray-400">/</span>
                <kbd class="apple-kbd">→</kbd>
              </div>
            </div>
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">切换播放模式</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">M</kbd>
              </div>
            </div>
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">音量增加 / 减少</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">↑</kbd>
                <span class="text-gray-400">/</span>
                <kbd class="apple-kbd">↓</kbd>
              </div>
            </div>
            <div class="flex justify-between items-center p-4 sm:px-6">
              <span class="text-[15px] font-medium">打开 / 关闭播放详情</span>
              <div class="flex gap-2">
                <kbd class="apple-kbd">Z</kbd>
              </div>
            </div>
          </div>
        </div>
      </section>
    </div>

    <div v-show="activeTab === 'auth'" class="min-h-[600px]">
      <section class="mb-8 bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50 transition-all">
        <div class="flex items-center mb-3">
          <div class="w-10 h-10 bg-[#e8f2ff] text-[#0071e3] rounded-[10px] flex items-center justify-center mr-4">
            <Lock class="w-5 h-5" />
          </div>
          <h2 class="text-xl font-semibold tracking-tight">访问令牌</h2>
        </div>

        <p class="text-[15px] text-[#86868b] mb-6 leading-relaxed">
          修改、删除、上传等写操作接口需要令牌鉴权。输入服务器配置的访问令牌并保存，仅保存在本机浏览器中。
        </p>

        <div class="flex flex-col gap-4">
          <el-input
            v-model="tokenInput"
            type="password"
            placeholder="输入访问令牌"
            show-password
            class="flex-1 custom-apple-input"
          />
          <div class="flex flex-col sm:flex-row gap-4">
            <div class="w-full sm:w-auto">
              <el-button
                type="primary"
                :loading="verifyingToken"
                @click="saveToken"
                class="w-full custom-apple-button"
              >
                验证并保存
              </el-button>
            </div>
            <div class="w-full sm:w-auto">
              <el-button
                @click="clearToken"
                :disabled="!hasToken"
                class="w-full custom-apple-button"
              >
                清除已保存令牌
              </el-button>
            </div>
          </div>
          <p v-if="hasToken" class="text-[13px] text-[#34c759]">本机已保存访问令牌</p>
        </div>
      </section>
    </div>

    <div v-if="hasToken" v-show="activeTab === 'trash'" class="min-h-[600px]">
      <TrashContent @track-restored="handleTrackRestored" />
    </div>

    <div v-if="hasToken" v-show="activeTab === 'online'" class="min-h-[600px]">
      <OnlineSourceContent />
    </div>

    <div v-if="hasToken" v-show="activeTab === 'scraper'" class="min-h-[600px]">
      <ScraperContent @task-started="handleTaskStarted" />
    </div>
  </div>
  </div>
</template>

<script setup>
import { ref, onMounted, onUnmounted, computed, watch, defineAsyncComponent } from 'vue'
import { FolderOpened, Loading, CircleCheck, Upload, Close, Lock } from '@element-plus/icons-vue'
import { Icon } from '@iconify/vue'
import AppleToast from '../components/AppleToast.vue'
import AppleConfirmModal from '../components/AppleConfirmModal.vue'
import request, { getToken, setToken } from '../api'
import { useTokenExists } from '../composables/useTokenExists'
import { useSyncPlayback } from '../composables/useSyncPlayback'
import { useTheme } from '../composables/useTheme'
import { usePlayerStore } from '../stores/player'

const theme = useTheme()
const playerStore = usePlayerStore()

const TrashContent = defineAsyncComponent(() => import('../components/TrashContent.vue'))
const ScraperContent = defineAsyncComponent(() => import('../components/ScraperContent.vue'))
const OnlineSourceContent = defineAsyncComponent(() => import('../components/OnlineSourceContent.vue'))

const handleTrackRestored = () => {
  playerStore.triggerLibraryRefresh()
}

// ===== 访问令牌 =====
const tokenInput = ref('')
const verifyingToken = ref(false)
const hasToken = useTokenExists()

const activeTab = ref(hasToken.value ? 'settings' : 'auth')

// 无令牌时仅剩「鉴权」选项卡可用；令牌被清除时强制切回鉴权，令牌验证成功后切回设置
watch(hasToken, (exists) => {
  activeTab.value = exists ? 'settings' : 'auth'
  if (exists) {
    fetchBackupInfo()
  }
})

const musicPath = ref('')
const scanning = ref(false)

// ===== 多设备同步播放 =====
const sync = useSyncPlayback()
const syncEnabled = computed(() => sync.enabled.value)

const onSyncToggle = (value) => {
  sync.setEnabled(value)
}

const statusDotClass = computed(() => {
  switch (sync.status.value) {
    case 'connected': return 'bg-[#34c759]'
    case 'connecting': return 'bg-[#ff9500]'
    default: return 'bg-[#86868b]'
  }
})

const statusTextSync = computed(() => {
  switch (sync.status.value) {
    case 'connected': {
      const role = sync.isLeader.value ? '主机' : '从机'
      return `已连接 · 在线 ${sync.online.value} 台设备 · 本机为${role}`
    }
    case 'connecting': return '连接中…'
    default: return '未连接'
  }
})

const syncMetricsText = computed(() => {
  if (sync.status.value !== 'connected') return ''
  const parts = [sync.engineMode.value === 'webaudio' ? 'Web Audio' : 'HTMLAudio']
  if (sync.clockRttMs.value !== null) parts.push(`RTT ${sync.clockRttMs.value}ms`)
  if (sync.lastDriftMs.value !== null) {
    const sign = sync.lastDriftMs.value > 0 ? '+' : ''
    parts.push(`偏差 ${sign}${sync.lastDriftMs.value}ms`)
  }
  return parts.join(' · ')
})

const manualOffsetLabel = computed(() => {
  const v = sync.manualOffsetMs.value
  if (v === 0) return '0 ms（默认）'
  return v > 0 ? `+${v} ms（提前出声）` : `${v} ms（延后出声）`
})

const onOffsetSliderInput = (e) => {
  sync.setManualOffsetMs(Number(e.target.value))
}

const nudgeManualOffset = (delta) => {
  sync.setManualOffsetMs(sync.manualOffsetMs.value + delta)
}

const onToggleCalibration = async () => {
  const ok = await sync.toggleCalibration()
  if (!ok && sync.calibrating.value === false) {
    // 停止校准或浏览器未解锁音频时不额外打扰
  }
}

const saveToken = async () => {
  const token = tokenInput.value.trim()
  if (!token) {
    showToast('请输入访问令牌', 'info')
    return
  }
  try {
    verifyingToken.value = true
    const res = await request.post('/auth/verify/', {}, {
      headers: { Authorization: `Bearer ${token}` },
      skipTokenInvalidToast: true
    })
    setToken(token)
    tokenInput.value = ''
    if (res.data.token_configured === false) {
      showToast('后端未启用令牌校验，已保存令牌', 'info')
    } else {
      showToast('令牌验证成功，已保存', 'success')
    }
  } catch (err) {
    showToast('令牌无效，未保存', 'error')
  } finally {
    verifyingToken.value = false
  }
}

const clearToken = () => {
  setToken('')
  tokenInput.value = ''
  showToast('已清除本机保存的令牌', 'success')
}

const saving = ref(false)
let timer = null

const isDragging = ref(false)
const fileInputRef = ref(null)
const uploadQueue = ref([])
let uploadIdCounter = 0

const triggerFileInput = () => {
  fileInputRef.value?.click()
}

const handleDrop = (e) => {
  isDragging.value = false
  const files = Array.from(e.dataTransfer.files).filter(f =>
    /\.(mp3|flac|ogg|m4a)$/i.test(f.name)
  )
  if (files.length === 0) {
    showToast('请上传 MP3、FLAC、OGG 或 M4A 格式的文件', 'error')
    return
  }
  files.forEach(file => addToQueue(file))
}

const handleFileSelect = (e) => {
  const files = Array.from(e.target.files)
  files.forEach(file => addToQueue(file))
  e.target.value = ''
}

const addToQueue = (file) => {
  const item = {
    id: ++uploadIdCounter,
    filename: file.name,
    file: file,
    status: 'pending',
    progress: 0,
    error: null,
    uploadId: null
  }
  uploadQueue.value.push(item)
  processQueue()
}

const processQueue = async () => {
  const pending = uploadQueue.value.find(u => u.status === 'pending')
  if (!pending) return

  pending.status = 'uploading'
  await uploadFile(pending)
}

const uploadFile = async (item) => {
  const CHUNK_SIZE = 1024 * 1024
  const file = item.file
  const totalChunks = Math.ceil(file.size / CHUNK_SIZE)

  try {
    const initRes = await request.post('/upload/init/', {
      filename: file.name,
      total_chunks: totalChunks,
      file_size: file.size
    })

    item.uploadId = initRes.data.upload_id
    const chunkSize = initRes.data.chunk_size

    for (let i = 0; i < totalChunks; i++) {
      const start = i * chunkSize
      const end = Math.min(start + chunkSize, file.size)
      const chunk = file.slice(start, end)

      const formData = new FormData()
      formData.append('upload_id', item.uploadId)
      formData.append('chunk_index', i)
      formData.append('chunk', chunk)

      await request.post('/upload/upload_chunk/', formData, {
        headers: { 'Content-Type': 'multipart/form-data' }
      })

      item.progress = Math.round(((i + 1) / totalChunks) * 100)
    }

    await request.post('/upload/complete/', {
      upload_id: item.uploadId
    })

    item.status = 'completed'
    item.progress = 100
    item.file = null
    showToast(`${item.filename} 上传成功`, 'success')

  } catch (err) {
    item.status = 'error'
    item.error = err.response?.data?.detail || err.response?.data?.error || err.message || '上传失败'
    item.file = null
    showToast(`${item.filename} 上传失败: ${item.error}`, 'error')
  }

  processQueue()
}

const cancelUpload = async (item) => {
  if (item.uploadId) {
    try {
      await request.delete('/upload/cancel/', {
        params: { upload_id: item.uploadId }
      })
    } catch (e) {
      console.error('取消上传失败', e)
    }
  }
  item.file = null
  uploadQueue.value = uploadQueue.value.filter(u => u.id !== item.id)
}

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (message, type = 'success') => {
  toastMessage.value = message
  toastType.value = type
  toastVisible.value = true
}

const showConfirmModal = ref(false)
const confirmTitle = ref('')
const confirmMessage = ref('')
const confirmConfirmText = ref('')
const confirmAction = ref(null)
const confirmFile = ref(null)

const handleConfirm = async () => {
  showConfirmModal.value = false
  if (confirmAction.value === 'delete_backup' && confirmFile.value) {
    await deleteBackupFile(confirmFile.value)
  }
  confirmAction.value = null
  confirmFile.value = null
}

// ===== 数据备份与回收站保留策略 =====
const backups = ref([])
const backupAutoEnabled = ref(true)
const backupKeepCount = ref(7)
const trashRetentionDays = ref(30)
const creatingBackup = ref(false)
const savingBackupConfig = ref(false)
const trashRetentionOptions = [
  { label: '7天', value: 7 },
  { label: '15天', value: 15 },
  { label: '30天', value: 30 },
  { label: '90天', value: 90 },
  { label: '永不', value: 0 }
]

const fetchBackupInfo = async () => {
  if (!hasToken.value) return
  try {
    const res = await request.get('/system/backups/')
    backupAutoEnabled.value = res.data?.auto_enabled !== false
    backupKeepCount.value = res.data?.keep_count || 7
    trashRetentionDays.value = res.data?.trash_retention_days ?? 30
    backups.value = res.data?.backups || []
  } catch (err) {
    console.error('获取备份信息失败:', err)
  }
}

const triggerBackupNow = async () => {
  if (creatingBackup.value) return
  creatingBackup.value = true
  try {
    const res = await request.post('/system/backups/')
    if (Array.isArray(res.data?.backups)) {
      backups.value = res.data.backups
    } else {
      await fetchBackupInfo()
    }
    showToast('数据库热备份完成', 'success')
  } catch (err) {
    showToast(err?.response?.data?.detail || '备份失败，请稍后重试', 'error')
  } finally {
    creatingBackup.value = false
  }
}

const saveBackupConfig = async (payload, successMsg) => {
  savingBackupConfig.value = true
  try {
    const res = await request.put('/system/backups/config/', payload)
    backupAutoEnabled.value = res.data?.auto_enabled !== false
    backupKeepCount.value = res.data?.keep_count || 7
    trashRetentionDays.value = res.data?.trash_retention_days ?? 30
    if (Array.isArray(res.data?.backups)) {
      backups.value = res.data.backups
    }
    showToast(successMsg, 'success')
  } catch (err) {
    showToast(err?.response?.data?.detail || '保存配置失败', 'error')
  } finally {
    savingBackupConfig.value = false
  }
}

const onToggleBackupAuto = (val) => {
  saveBackupConfig({ auto_enabled: !!val }, val ? '已开启每日自动备份' : '已关闭自动备份')
}

const updateBackupKeepCount = (n) => {
  if (backupKeepCount.value === n) return
  saveBackupConfig({ keep_count: n }, `备份保留份数已设为最近 ${n} 份`)
}

const updateTrashRetention = (days) => {
  if (trashRetentionDays.value === days) return
  saveBackupConfig(
    { trash_retention_days: days },
    days === 0 ? '已关闭回收站自动清理' : `回收站将自动清理 ${days} 天前的文件`
  )
}

const downloadBackupFile = (filename) => {
  const token = getToken()
  const qs = token ? `?token=${encodeURIComponent(token)}` : ''
  const a = document.createElement('a')
  a.href = `/api/system/backups/${encodeURIComponent(filename)}/download/${qs}`
  document.body.appendChild(a)
  a.click()
  document.body.removeChild(a)
  showToast(`正在下载 ${filename}`, 'success')
}

const openDeleteBackupConfirm = (filename) => {
  confirmTitle.value = '删除备份'
  confirmMessage.value = `确定删除备份文件「${filename}」吗？`
  confirmConfirmText.value = '删除'
  confirmAction.value = 'delete_backup'
  confirmFile.value = filename
  showConfirmModal.value = true
}

const deleteBackupFile = async (filename) => {
  try {
    await request.delete(`/system/backups/${encodeURIComponent(filename)}/`)
    backups.value = backups.value.filter((b) => b.filename !== filename)
    showToast('备份已删除', 'success')
  } catch (err) {
    showToast(err?.response?.data?.detail || '删除备份失败', 'error')
  }
}

const formatBackupSize = (bytes) => {
  if (!bytes || bytes < 1024) return `${bytes || 0} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / 1024 / 1024).toFixed(2)} MB`
}

const formatBackupTime = (iso) => {
  if (!iso) return ''
  return iso.replace('T', ' ')
}

const scanTask = ref({
  id: null,
  status: '',
  progress: 0,
  processed: 0,
  total: 0,
  added: 0,
  updated: 0,
  deleted: 0,
  current_file: ''
})

const statusText = computed(() => {
  const map = {
    'pending': '排队中',
    'running': '正在解析元数据...',
    'completed': '扫描已完成',
    'error': '扫描出错'
  }
  return map[scanTask.value.status] || '未开始'
})

const saveConfig = async () => {
  if (!musicPath.value) {
    showToast('请输入媒体库路径', 'info')
    return
  }
  try {
    saving.value = true
    await request.put('/scanner/config/', {
      key: 'music_path',
      value: musicPath.value,
      description: '音乐文件路径'
    })
    showToast('路径保存成功', 'success')
  } catch (error) {
    showToast(error.response?.data?.detail || '保存失败，请检查后端服务', 'error')
  } finally {
    saving.value = false
  }
}

const startScan = async () => {
  try {
    scanning.value = true
    const res = await request.post('/scanner/run/')
    scanTask.value.id = res.data.task_id
    showToast('扫描任务已在后台启动', 'success')
    startPolling()
  } catch (error) {
    const msg = error.response?.data?.detail || error.response?.data?.message || '启动失败，请检查后端服务'
    showToast(msg, 'error')
    scanning.value = false
  }
}

const handleTaskStarted = (taskId) => {
  scanTask.value.id = taskId
  startPolling()
}

const fetchStatus = async () => {
  if (!scanTask.value.id) return
  try {
    const res = await request.get('/scanner/status/', {
      params: { task_id: scanTask.value.id }
    })

    const data = res.data
    scanTask.value.status = data.status
    scanTask.value.progress = data.progress
    scanTask.value.processed = data.processed_files
    scanTask.value.total = data.total_files
    scanTask.value.added = data.added_count
    scanTask.value.updated = data.updated_count || 0
    scanTask.value.deleted = data.deleted_count || 0
    scanTask.value.current_file = data.current_file

    if (data.status === 'completed') {
      stopPolling()
      scanning.value = false
    } else if (data.status === 'error') {
      stopPolling()
      scanning.value = false
      const errMsg = data.error_message || '扫描发生未知错误'
      showToast(errMsg, 'error')
    }
  } catch (error) {
    console.error('获取状态失败', error)
  }
}

const startPolling = () => {
  if (timer) clearInterval(timer)
  timer = setInterval(fetchStatus, 2000)
}

const stopPolling = () => {
  if (timer) clearInterval(timer)
}

onMounted(async () => {
  try {
    const res = await request.get('/scanner/config/')
    if (res.data.music_path) {
      musicPath.value = res.data.music_path.value
    }
  } catch (error) {
    console.error('获取配置失败', error)
  }
  fetchStatus()
  fetchBackupInfo()
})

onUnmounted(() => {
  stopPolling()
  if (sync.calibrating.value) {
    sync.toggleCalibration()
  }
})
</script>

<style scoped>
/* 必须加上这行来让 Tailwind v4 在 scoped 样式中识别 @apply 使用的工具类 */
@reference "../style.css";

/* 强制应用 Apple 系统原生字体，渲染更加细腻 */
.apple-font {
  font-family: -apple-system, BlinkMacSystemFont, "SF Pro Text", "SF Pro Display", "Helvetica Neue", Helvetica, Arial, sans-serif;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

/* KBD 标签拟物化样式 */
.apple-kbd {
  @apply px-2 py-1 bg-[#f5f5f7] border border-[#d2d2d7] rounded-md text-[13px] font-mono text-[#1d1d1f] shadow-[0_1px_1px_rgba(0,0,0,0.05)];
}

/* 覆写 Element Plus 输入框样式：修复下划线截断、添加圆角和背景 */
:deep(.custom-apple-input .el-input__wrapper) {
  @apply rounded-[12px] bg-[#f5f5f7] border border-transparent shadow-none px-4 py-[10px] transition-all duration-300;
}
:deep(.custom-apple-input .el-input__wrapper.is-focus) {
  @apply bg-white border-[#0071e3] shadow-[0_0_0_4px_rgba(0,113,227,0.1)];
}
:deep(.custom-apple-input .el-input__inner) {
  @apply text-[#1d1d1f] font-medium text-[15px];
  line-height: normal !important; /* 强制修改行高，防止下划线 '_' 被截断 */
  padding-bottom: 1px; /* 微调底部间距，给下划线留出空间 */
}

/* 覆写 Element Plus 按钮样式：Apple 风格 */
:deep(.custom-apple-button) {
  @apply rounded-[12px] px-8 h-[44px] font-semibold text-[15px] transition-all duration-300 bg-[#0071e3] border-none shadow-sm;
}
:deep(.custom-apple-button:hover) {
  @apply bg-[#0077ED] transform scale-[1.02];
}
:deep(.custom-apple-button:active) {
  @apply transform scale-[0.98];
}

/* 覆写进度条样式，使其更贴近 iOS 进度条 */
:deep(.el-progress-bar__outer) {
  @apply bg-[#e5e5ea] rounded-full;
}
:deep(.el-progress-bar__inner) {
  @apply rounded-full transition-all duration-500;
}
</style>