import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { version } from '../../package.json'

export const appVersion = version
export type ThemePreference = 'light' | 'dark' | 'system'
export type ToolView = 'grid' | 'list'
const STORAGE_KEY = 'yua-toolkit.appearance.v1'

export const usePreferencesStore = defineStore('preferences', () => {
  let saved: Record<string, unknown> = {}
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? '{}')
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) saved = parsed as Record<string, unknown>
  } catch { /* Unavailable storage or old preferences must not block startup. */ }

  const theme = ref<ThemePreference>(saved.theme === 'dark' || saved.theme === 'system' ? saved.theme : 'light')
  const view = ref<ToolView>(saved.view === 'list' ? 'list' : 'grid')
  const gameView = ref<ToolView>(saved.gameView === 'list' ? 'list' : 'grid')
  const gameTagTranslation = ref(saved.gameTagTranslation !== false)
  const systemDark = ref(window.matchMedia('(prefers-color-scheme: dark)').matches)
  const isDark = computed(() => theme.value === 'dark' || (theme.value === 'system' && systemDark.value))

  watch(isDark, dark => {
    document.documentElement.dataset.theme = dark ? 'dark' : 'light'
    document.documentElement.style.colorScheme = dark ? 'dark' : 'light'
  }, { immediate: true })

  watch([theme, view, gameView, gameTagTranslation], () => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify({
        theme: theme.value,
        view: view.value,
        gameView: gameView.value,
        gameTagTranslation: gameTagTranslation.value
      }))
    } catch { /* Session preferences still work without storage. */ }
  })

  function toggleTheme() { theme.value = isDark.value ? 'light' : 'dark' }
  return { theme, view, gameView, gameTagTranslation, systemDark, isDark, toggleTheme }
})
