import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'

// https://vitejs.dev/config/
export default defineConfig({
  plugins: [vue()],
  publicDir: process.env.YUA_RELEASE_PUBLIC || 'public',
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      // 编辑器/工具写入时产生的临时目录会让文件监听报 EBUSY 并崩溃
      ignored: ['**/.*.tmpdir/**', '**/*.tmpdir/**', '**/.~*', '**/src-tauri/**', '**/.preview/**', '**/Release/**', '**/webview-data/**'],
    },
  },
  envPrefix: ['VITE_', 'TAURI_'],
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (/\/src\/data\/(?:vndb-tags|game-tags)\.zh-CN\.json$/.test(id)) return 'game-tag-glossary'
        },
      },
    },
    target: process.env.TAURI_PLATFORM === 'windows' ? 'chrome105' : 'safari13',
    minify: !process.env.TAURI_DEBUG ? 'esbuild' : false,
    sourcemap: !!process.env.TAURI_DEBUG,
  },
})
