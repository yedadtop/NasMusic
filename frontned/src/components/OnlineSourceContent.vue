<template>
  <div class="space-y-8">
    <!-- 1. 网易云音乐账号 -->
    <section class="bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50">
      <div class="flex items-center justify-between mb-3">
        <div class="flex items-center">
          <div class="w-10 h-10 bg-[#fee2e2] text-[#e7000b] rounded-[10px] flex items-center justify-center mr-4 shrink-0">
            <Icon icon="mdi:music-circle" class="w-5 h-5" />
          </div>
          <div>
            <h2 class="text-xl font-semibold tracking-tight">网易云音乐账号</h2>
          </div>
        </div>
        <button
          @click="loadAccount"
          :disabled="accountLoading"
          class="text-[13px] text-[#0071e3] hover:underline disabled:opacity-50 cursor-pointer"
        >
          {{ accountLoading ? '检测中...' : '刷新状态' }}
        </button>
      </div>

      <p class="text-[14px] text-[#86868b] mb-5 leading-relaxed">
        未登录也能使用发现推荐、榜单、搜索与多源播放；登录后额外解锁<strong>每日推荐</strong>，黑胶 VIP 账号可优先获取官方高音质直链。
      </p>

      <!-- 已登录状态 -->
      <div
        v-if="account.logged_in"
        class="flex items-center justify-between bg-[#f5f5f7] rounded-[14px] p-4 mb-5"
      >
        <div class="flex items-center gap-3 min-w-0">
          <img
            v-if="account.avatar"
            :src="account.avatar"
            alt="avatar"
            referrerpolicy="no-referrer"
            class="w-11 h-11 rounded-full object-cover bg-gray-200 shrink-0"
          />
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="font-semibold text-[15px] text-[#1d1d1f] truncate">{{ account.nickname }}</span>
              <span
                v-if="account.vip_type && account.vip_type > 0"
                class="px-1.5 py-0.5 text-[11px] font-semibold rounded bg-[#fee2e2] text-[#e7000b]"
              >VIP</span>
            </div>
            <p class="text-[12px] text-[#00a63e] mt-0.5">已连接 · 每日推荐已解锁</p>
          </div>
        </div>
        <button
          @click="logoutNetease"
          :disabled="loggingOut"
          class="px-3.5 py-1.5 text-[13px] font-medium rounded-lg bg-white border border-gray-200 text-gray-700 hover:text-red-600 hover:border-red-200 transition cursor-pointer shrink-0"
        >
          {{ loggingOut ? '退出中...' : '退出登录' }}
        </button>
      </div>

      <div
        v-else-if="account.expired"
        class="text-[13px] text-orange-500 bg-[#fff7ed] rounded-[12px] px-4 py-3 mb-5"
      >
        之前保存的网易云 Cookie 已失效，请重新扫码或粘贴最新 Cookie。
      </div>

      <!-- 登录方式切换 -->
      <div class="flex items-center gap-2 mb-4">
        <button
          @click="loginMode = 'qr'"
          class="px-3.5 py-1.5 rounded-full text-[13px] font-medium transition cursor-pointer"
          :class="loginMode === 'qr' ? 'bg-[#0071e3] text-white' : 'bg-[#f5f5f7] text-[#4a5565] hover:bg-gray-200'"
        >
          扫码登录
        </button>
        <button
          @click="loginMode = 'cookie'"
          class="px-3.5 py-1.5 rounded-full text-[13px] font-medium transition cursor-pointer"
          :class="loginMode === 'cookie' ? 'bg-[#0071e3] text-white' : 'bg-[#f5f5f7] text-[#4a5565] hover:bg-gray-200'"
        >
          手动填 Cookie
        </button>
      </div>

      <!-- 扫码登录 -->
      <div v-if="loginMode === 'qr'" class="bg-[#f5f5f7] rounded-[14px] p-5 flex flex-col sm:flex-row items-center gap-5">
        <div
          class="w-44 h-44 rounded-[12px] bg-white border border-gray-200/80 flex items-center justify-center overflow-hidden shrink-0"
        >
          <div v-if="qrSvg" class="w-40 h-40 [&>svg]:w-full [&>svg]:h-full" v-html="qrSvg"></div>
          <div v-else class="text-center px-3 text-[12px] text-[#86868b]">
            点击右侧按钮生成网易云登录二维码
          </div>
        </div>
        <div class="flex-1 text-center sm:text-left space-y-3">
          <div class="text-[14px] font-medium text-[#1d1d1f]">
            {{ qrStatusText }}
          </div>
          <p class="text-[12px] text-[#86868b] leading-relaxed">
            打开手机端「网易云音乐」App 扫一扫确认登录，服务端将自动保存凭证。
          </p>
          <div class="flex flex-wrap justify-center sm:justify-start gap-2.5">
            <el-button
              type="primary"
              :loading="qrLoading"
              @click="startQrLogin"
              class="custom-apple-button"
            >
              {{ qrSvg ? '刷新二维码' : '生成二维码' }}
            </el-button>
            <el-button
              v-if="qrPolling"
              @click="stopQrPolling"
              class="custom-apple-button"
            >
              停止等待
            </el-button>
          </div>
        </div>
      </div>

      <!-- 手动填 Cookie -->
      <div v-else class="space-y-3">
        <el-input
          v-model="cookieInput"
          type="textarea"
          :rows="3"
          placeholder="粘贴完整 Cookie（如 MUSIC_U=...; __csrf=...）或直接粘贴 MUSIC_U 的值"
        />
        <div class="flex items-center gap-3">
          <el-button
            type="primary"
            :loading="savingCookie"
            @click="saveManualCookie"
            class="custom-apple-button"
          >
            保存并验证 Cookie
          </el-button>
        </div>
      </div>
    </section>

    <!-- 2. 播放源开关与优先级 -->
    <section class="bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50">
      <div class="flex items-center mb-3">
        <div class="w-10 h-10 bg-[#e8f2ff] text-[#0071e3] rounded-[10px] flex items-center justify-center mr-4 shrink-0">
          <Icon icon="mdi:tune-variant" class="w-5 h-5" />
        </div>
        <h2 class="text-xl font-semibold tracking-tight">在线播放源与优先级</h2>
      </div>

      <p class="text-[14px] text-[#86868b] mb-5 leading-relaxed">
        播放或保存发现页 / 搜索页的在线歌曲时，后端按以下顺序自动解析可用音源；某个源失败会自动尝试下一个。
      </p>

      <!-- 全局策略开关 -->
      <div class="grid grid-cols-1 sm:grid-cols-2 gap-3 mb-5">
        <div class="flex items-center justify-between bg-[#f5f5f7] rounded-[12px] px-4 py-3">
          <div class="pr-3">
            <div class="text-[14px] font-medium text-[#1d1d1f]">本地曲库优先</div>
            <div class="text-[12px] text-[#86868b]">命中本地曲目时直接播无损</div>
          </div>
          <el-switch v-model="config.local_first" />
        </div>
        <div class="flex items-center justify-between bg-[#f5f5f7] rounded-[12px] px-4 py-3">
          <div class="pr-3">
            <div class="text-[14px] font-medium text-[#1d1d1f]">优先无损音质</div>
            <div class="text-[12px] text-[#86868b]">各音源优先请求 FLAC / 最高码率</div>
          </div>
          <el-switch v-model="config.prefer_flac" />
        </div>
      </div>

      <!-- 音源优先级列表 -->
      <div class="divide-y divide-gray-100 border border-gray-100 rounded-[14px] overflow-hidden mb-5">
        <div
          v-for="(src, idx) in config.sources"
          :key="src.id"
          class="flex items-center justify-between px-4 py-3 bg-white hover:bg-gray-50/70 transition"
        >
          <div class="flex items-center gap-3 min-w-0">
            <span
              class="w-6 h-6 rounded-full text-[12px] font-semibold flex items-center justify-center shrink-0"
              :class="src.enabled ? 'bg-blue-50 text-blue-600' : 'bg-gray-100 text-gray-400'"
            >
              {{ idx + 1 }}
            </span>
            <div class="min-w-0">
              <div class="text-[14px] font-medium" :class="src.enabled ? 'text-[#1d1d1f]' : 'text-gray-400 line-through'">
                {{ src.name }}
              </div>
              <div class="text-[11px] text-[#86868b] font-mono">{{ src.id }}</div>
            </div>
          </div>

          <div class="flex items-center gap-2 shrink-0">
            <button
              @click="moveSource(idx, -1)"
              :disabled="idx === 0"
              title="上移优先级"
              class="p-1.5 rounded-lg text-gray-500 hover:bg-gray-100 hover:text-gray-900 disabled:opacity-25 transition cursor-pointer"
            >
              <Icon icon="mdi:chevron-up" class="w-4 h-4" />
            </button>
            <button
              @click="moveSource(idx, 1)"
              :disabled="idx === config.sources.length - 1"
              title="下移优先级"
              class="p-1.5 rounded-lg text-gray-500 hover:bg-gray-100 hover:text-gray-900 disabled:opacity-25 transition cursor-pointer"
            >
              <Icon icon="mdi:chevron-down" class="w-4 h-4" />
            </button>
            <el-switch v-model="src.enabled" class="ml-1" />
          </div>
        </div>
      </div>
    </section>

    <!-- 3. Bilibili 搜索过滤规则 -->
    <section class="bg-white rounded-[20px] p-6 sm:p-8 shadow-[0_2px_20px_rgba(0,0,0,0.04)] border border-gray-100/50">
      <div class="flex items-center mb-3">
        <div class="w-10 h-10 bg-[#fce7f3] text-[#fb64b6] rounded-[10px] flex items-center justify-center mr-4 shrink-0">
          <Icon icon="mdi:filter-variant" class="w-5 h-5" />
        </div>
        <h2 class="text-xl font-semibold tracking-tight">B 站搜索过滤设置</h2>
      </div>

      <p class="text-[14px] text-[#86868b] mb-6 leading-relaxed">
        同时作用于「搜索页 → Bilibili 原生」以及多源引擎里的 B 站兜底匹配，可定向搜索指定音乐 UP 主并自动剔除超长单曲循环。
      </p>

      <div class="space-y-5">
        <!-- 附加关键词 -->
        <div>
          <label class="block text-[14px] font-medium text-[#1d1d1f] mb-1.5">
            搜索自带附加关键词
          </label>
          <el-input
            v-model="config.bili_append_keyword"
            placeholder="例如：JLRS（留空表示不附加）"
            clearable
            class="custom-apple-input"
          />
          <p class="text-[12px] text-[#86868b] mt-1.5">
            填写后搜索“晴天”会自动按“晴天 {{ config.bili_append_keyword || 'JLRS' }}”检索。
          </p>
        </div>

        <!-- 自动回落开关 -->
        <div class="flex items-center justify-between bg-[#f5f5f7] rounded-[12px] px-4 py-3">
          <div class="pr-3">
            <div class="text-[14px] font-medium text-[#1d1d1f]">附加词无结果时自动回落普通搜索</div>
            <div class="text-[12px] text-[#86868b]">如果该 UP 主未上传这首歌，自动去掉附加词重搜一次</div>
          </div>
          <el-switch v-model="config.bili_append_fallback" />
        </div>

        <!-- 排除关键词 -->
        <div>
          <label class="block text-[14px] font-medium text-[#1d1d1f] mb-2">
            排除关键词（标题包含以下任一词将自动过滤）
          </label>
          <div class="flex flex-wrap gap-2 mb-3" v-if="config.bili_exclude_keywords.length > 0">
            <span
              v-for="(kw, i) in config.bili_exclude_keywords"
              :key="kw + i"
              class="inline-flex items-center gap-1 px-3 py-1 rounded-full bg-gray-100 text-[13px] text-gray-700"
            >
              <span>{{ kw }}</span>
              <button
                @click="removeExcludeKeyword(i)"
                class="text-gray-400 hover:text-red-500 transition cursor-pointer ml-0.5"
                title="移除"
              >
                <Icon icon="mdi:close" class="w-3.5 h-3.5" />
              </button>
            </span>
          </div>
          <div class="flex gap-2">
            <el-input
              v-model="newExcludeInput"
              placeholder="输入排除词，支持逗号分隔（如：单曲循环, 钢琴版, 伴奏）"
              @keyup.enter="addExcludeKeywords"
              class="flex-1 custom-apple-input"
            />
            <el-button @click="addExcludeKeywords" class="custom-apple-button">添加</el-button>
          </div>
        </div>

        <!-- 最大时长限制 -->
        <div class="flex flex-col sm:flex-row sm:items-center justify-between gap-3 bg-[#f5f5f7] rounded-[12px] px-4 py-3">
          <div>
            <div class="text-[14px] font-medium text-[#1d1d1f]">最大视频时长限制（分钟）</div>
            <div class="text-[12px] text-[#86868b]">超过此时长的 B 站视频自动过滤（如 1 小时循环）；填 0 表示不限制</div>
          </div>
          <div class="flex items-center gap-2 shrink-0">
            <el-input-number
              v-model="config.bili_max_duration_min"
              :min="0"
              :max="180"
              :step="5"
              size="small"
            />
            <span class="text-[13px] text-[#86868b]">分钟</span>
          </div>
        </div>
      </div>

      <div class="mt-6 pt-5 border-t border-gray-100 flex flex-wrap gap-3">
        <el-button
          type="primary"
          :loading="savingConfig"
          @click="saveOnlineConfig"
          class="custom-apple-button"
        >
          保存音源与过滤配置
        </el-button>
        <el-button @click="resetDefaultConfig" class="custom-apple-button">
          恢复默认
        </el-button>
      </div>
    </section>

    <AppleToast v-model="toastVisible" :message="toastMessage" :type="toastType" />
  </div>
</template>

<script setup>
import { ref, reactive, onMounted, onUnmounted } from 'vue'
import { Icon } from '@iconify/vue'
import request from '../api'
import AppleToast from './AppleToast.vue'

const toastVisible = ref(false)
const toastMessage = ref('')
const toastType = ref('success')

const showToast = (msg, type = 'success') => {
  toastMessage.value = msg
  toastType.value = type
  toastVisible.value = true
}

// ===== 网易云账号 =====
const accountLoading = ref(false)
const loggingOut = ref(false)
const account = reactive({
  logged_in: false,
  has_cookie: false,
  expired: false,
  nickname: '',
  avatar: '',
  vip_type: 0,
})

const loginMode = ref('qr')
const qrSvg = ref('')
const qrKey = ref('')
const qrLoading = ref(false)
const qrPolling = ref(false)
const qrStatusText = ref('使用网易云音乐 App 扫码登录')
let qrPollTimer = null

const cookieInput = ref('')
const savingCookie = ref(false)

const loadAccount = async () => {
  accountLoading.value = true
  try {
    const res = await request.get('/online/netease/account/')
    Object.assign(account, {
      logged_in: !!res.data?.logged_in,
      has_cookie: !!res.data?.has_cookie,
      expired: !!res.data?.expired,
      nickname: res.data?.nickname || '',
      avatar: res.data?.avatar || '',
      vip_type: res.data?.vip_type || 0,
    })
  } catch (e) {
    console.error('获取网易云账号状态失败:', e)
  } finally {
    accountLoading.value = false
  }
}

const stopQrPolling = () => {
  if (qrPollTimer) {
    clearInterval(qrPollTimer)
    qrPollTimer = null
  }
  qrPolling.value = false
}

const startQrLogin = async () => {
  stopQrPolling()
  qrLoading.value = true
  qrStatusText.value = '正在生成二维码...'
  try {
    const res = await request.post('/online/netease/qr/create/')
    qrKey.value = res.data.unikey
    qrSvg.value = res.data.qr_svg
    qrStatusText.value = '等待扫码...'
    qrPolling.value = true

    qrPollTimer = setInterval(async () => {
      if (!qrKey.value) return
      try {
        const chk = await request.post('/online/netease/qr/check/', { key: qrKey.value })
        const code = chk.data?.code
        if (code === 800) {
          qrStatusText.value = '二维码已过期，请点击刷新'
          stopQrPolling()
        } else if (code === 801) {
          qrStatusText.value = '等待扫码...'
        } else if (code === 802) {
          qrStatusText.value = `已扫码（${chk.data?.nickname || '用户'}），请在手机上点击确认`
        } else if (code === 803) {
          qrStatusText.value = '登录成功！'
          stopQrPolling()
          showToast('网易云账号登录成功', 'success')
          await loadAccount()
        }
      } catch (err) {
        console.error('轮询扫码状态失败:', err)
      }
    }, 2200)
  } catch (e) {
    qrStatusText.value = e?.response?.data?.message || '生成二维码失败'
    showToast(qrStatusText.value, 'error')
  } finally {
    qrLoading.value = false
  }
}

const saveManualCookie = async () => {
  const val = cookieInput.value.trim()
  if (!val) {
    showToast('请先粘贴 Cookie', 'error')
    return
  }
  savingCookie.value = true
  try {
    const res = await request.post('/online/netease/cookie/', { cookie: val })
    const acc = res.data?.account || {}
    Object.assign(account, {
      logged_in: !!acc.logged_in,
      has_cookie: !!acc.has_cookie,
      expired: !!acc.expired,
      nickname: acc.nickname || '',
      avatar: acc.avatar || '',
      vip_type: acc.vip_type || 0,
    })
    if (acc.logged_in) {
      cookieInput.value = ''
      showToast(`已登录：${acc.nickname}`, 'success')
    } else {
      showToast('Cookie 已保存，但校验未通过（可能已过期）', 'error')
    }
  } catch (e) {
    showToast(e?.response?.data?.message || '保存 Cookie 失败', 'error')
  } finally {
    savingCookie.value = false
  }
}

const logoutNetease = async () => {
  loggingOut.value = true
  try {
    await request.delete('/online/netease/cookie/')
    stopQrPolling()
    qrSvg.value = ''
    Object.assign(account, {
      logged_in: false,
      has_cookie: false,
      expired: false,
      nickname: '',
      avatar: '',
      vip_type: 0,
    })
    showToast('已退出网易云账号', 'success')
  } catch (e) {
    showToast('退出失败', 'error')
  } finally {
    loggingOut.value = false
  }
}

// ===== 在线音源与 B 站过滤配置 =====
const savingConfig = ref(false)
const newExcludeInput = ref('')
const config = reactive({
  sources: [
    { id: 'netease', name: '网易云直链', enabled: true },
    { id: 'bodian', name: '波点音乐', enabled: true },
    { id: 'kuwo', name: '酷我音乐', enabled: true },
    { id: 'kugou', name: '酷狗音乐', enabled: true },
    { id: 'migu', name: '咪咕音乐', enabled: true },
    { id: 'pyncmd', name: 'GD聚合源', enabled: true },
    { id: 'bilibili', name: 'Bilibili', enabled: true },
  ],
  prefer_flac: true,
  local_first: true,
  bili_append_keyword: '',
  bili_append_fallback: true,
  bili_exclude_keywords: ['单曲循环', '一小时', '1小时', '合集', '串烧'],
  bili_max_duration_min: 15,
})

const loadOnlineConfig = async () => {
  try {
    const res = await request.get('/online/config/')
    const cfg = res.data?.config
    if (cfg) {
      config.sources = Array.isArray(cfg.sources) ? cfg.sources : config.sources
      config.prefer_flac = cfg.prefer_flac !== false
      config.local_first = cfg.local_first !== false
      config.bili_append_keyword = cfg.bili_append_keyword || ''
      config.bili_append_fallback = cfg.bili_append_fallback !== false
      config.bili_exclude_keywords = Array.isArray(cfg.bili_exclude_keywords) ? [...cfg.bili_exclude_keywords] : []
      config.bili_max_duration_min = typeof cfg.bili_max_duration_min === 'number' ? cfg.bili_max_duration_min : 15
    }
  } catch (e) {
    console.error('加载在线音源配置失败:', e)
  }
}

const moveSource = (index, delta) => {
  const target = index + delta
  if (target < 0 || target >= config.sources.length) return
  const arr = [...config.sources]
  const tmp = arr[index]
  arr[index] = arr[target]
  arr[target] = tmp
  config.sources = arr
}

const addExcludeKeywords = () => {
  const raw = newExcludeInput.value.trim()
  if (!raw) return
  const parts = raw
    .split(/[,，\n]+/)
    .map(s => s.trim())
    .filter(Boolean)
  for (const p of parts) {
    if (!config.bili_exclude_keywords.includes(p)) {
      config.bili_exclude_keywords.push(p)
    }
  }
  newExcludeInput.value = ''
}

const removeExcludeKeyword = (idx) => {
  config.bili_exclude_keywords.splice(idx, 1)
}

const saveOnlineConfig = async () => {
  if (newExcludeInput.value.trim()) {
    addExcludeKeywords()
  }
  savingConfig.value = true
  try {
    const res = await request.put('/online/config/', {
      sources: config.sources,
      prefer_flac: config.prefer_flac,
      local_first: config.local_first,
      bili_append_keyword: config.bili_append_keyword,
      bili_append_fallback: config.bili_append_fallback,
      bili_exclude_keywords: config.bili_exclude_keywords,
      bili_max_duration_min: config.bili_max_duration_min,
    })
    if (res.data?.config) {
      config.sources = res.data.config.sources
      config.bili_exclude_keywords = res.data.config.bili_exclude_keywords
    }
    showToast('在线音源与过滤配置已保存', 'success')
  } catch (e) {
    showToast(e?.response?.data?.message || '保存配置失败', 'error')
  } finally {
    savingConfig.value = false
  }
}

const resetDefaultConfig = () => {
  config.sources = [
    { id: 'netease', name: '网易云直链', enabled: true },
    { id: 'bodian', name: '波点音乐', enabled: true },
    { id: 'kuwo', name: '酷我音乐', enabled: true },
    { id: 'kugou', name: '酷狗音乐', enabled: true },
    { id: 'migu', name: '咪咕音乐', enabled: true },
    { id: 'pyncmd', name: 'GD聚合源', enabled: true },
    { id: 'bilibili', name: 'Bilibili', enabled: true },
  ]
  config.prefer_flac = true
  config.local_first = true
  config.bili_append_keyword = ''
  config.bili_append_fallback = true
  config.bili_exclude_keywords = ['单曲循环', '一小时', '1小时', '合集', '串烧']
  config.bili_max_duration_min = 15
  showToast('已恢复默认配置，请点击保存生效', 'success')
}

onMounted(() => {
  loadAccount()
  loadOnlineConfig()
})

onUnmounted(() => {
  stopQrPolling()
})
</script>
