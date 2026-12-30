// src/composables/useTheme.ts
// 全局浅色 / iOS OLED 黑夜模式状态管理（持久化到 localStorage，首屏无白闪）
import { ref } from 'vue'

const THEME_KEY = 'nasmusic_theme'

const isDark = ref(false)
let initialized = false

function applyThemeToDom(dark: boolean) {
  if (typeof document === 'undefined') return
  const root = document.documentElement
  root.classList.toggle('dark', dark)
  root.style.colorScheme = dark ? 'dark' : 'light'
  const bg = dark ? '#000000' : '#ffffff'
  root.style.backgroundColor = bg
  if (document.body) {
    document.body.style.backgroundColor = bg
  }
  const meta = document.querySelector('meta[name="theme-color"]')
  if (meta) meta.setAttribute('content', bg)
}

function setDark(val: boolean) {
  isDark.value = !!val
  try {
    localStorage.setItem(THEME_KEY, isDark.value ? 'dark' : 'light')
  } catch {}
  applyThemeToDom(isDark.value)
}

function toggleDark() {
  setDark(!isDark.value)
}

function syncSystemChrome() {
  applyThemeToDom(isDark.value)
}

export function useTheme() {
  if (!initialized) {
    initialized = true
    try {
      const saved = localStorage.getItem(THEME_KEY)
      isDark.value = saved === 'dark'
    } catch {
      isDark.value = false
    }
    applyThemeToDom(isDark.value)
  }
  return {
    isDark,
    setDark,
    toggleDark,
    syncSystemChrome,
  }
}
