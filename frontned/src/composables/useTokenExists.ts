// 响应式的「本机是否具备写操作权限」状态：
// 1. 服务端关闭令牌鉴权（token_configured === false）时直接放行
// 2. 服务端开启鉴权时，本机已保存访问令牌即显示写操作按钮
import { ref, computed } from 'vue'
import { getToken } from '../api'

const rawHasToken = ref(!!getToken())
const authDisabled = ref(false)

const hasToken = computed(() => authDisabled.value || rawHasToken.value)

export function setAuthDisabled(disabled: boolean) {
  authDisabled.value = disabled
}

// 同一标签页内：Settings / 初始化弹窗保存或清除令牌时（setToken）实时刷新
window.addEventListener('nasmusic:token-changed', () => {
  rawHasToken.value = !!getToken()
})

// 跨标签页：其他标签页修改 localStorage 时刷新
window.addEventListener('storage', (e) => {
  if (e.key === 'nasmusic_token') {
    rawHasToken.value = !!getToken()
  }
})

export function useTokenExists() {
  return hasToken
}
