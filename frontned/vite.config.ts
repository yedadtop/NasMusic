import { fileURLToPath, URL } from 'node:url'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import Components from 'unplugin-vue-components/vite'
import { ElementPlusResolver } from 'unplugin-vue-components/resolvers'

// https://vite.dev/config/
export default defineConfig({
  plugins: [
    vue(),
    // Element Plus 按需导入：模板中直接写 <el-xxx>，编译时自动引入组件及其样式
    Components({
      resolvers: [ElementPlusResolver()],
      dts: 'src/components.d.ts',
      // 只处理 Vue 组件文件，避免干扰 Tailwind PostCSS 处理
      include: [/\.vue$/, /\.vue\?vue/],
    }),
  ],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url))
    },
  },
  build: {
    // 目标：Chromium 99（Android 平板 X 浏览器等国产内核）。
    // 默认 target 会输出较新的语法，老内核可能直接语法报错白屏。
    // 注意：这里只管语法降级，内置 API（如 Array.toSorted）需源码层面避免。
    target: 'chrome99',
  },
  server: {
    // 监听 0.0.0.0，允许局域网内其他设备通过本机 IP 访问开发服务器
    host: true,
    proxy: {
      '/api': {
        target: 'http://127.0.0.1:8000',
        changeOrigin: true
      },
      // 音频流与封面图直连后端（开发环境经此代理转发）
      '/stream': {
        target: 'http://127.0.0.1:8000',
        changeOrigin: true
      },
      '/media': {
        target: 'http://127.0.0.1:8000',
        changeOrigin: true
      }
    }
  }
})
