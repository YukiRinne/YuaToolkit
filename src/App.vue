<template>
  <n-config-provider :theme="preferences.isDark ? darkTheme : null" :theme-overrides="themeOverrides">
    <n-message-provider>
      <n-dialog-provider><AppShell /></n-dialog-provider>
    </n-message-provider>
  </n-config-provider>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted } from 'vue'
import { darkTheme, type GlobalThemeOverrides } from 'naive-ui'
import AppShell from './components/AppShell.vue'
import { usePreferencesStore } from './stores/preferences'

const preferences = usePreferencesStore()
const systemTheme = window.matchMedia('(prefers-color-scheme: dark)')
const updateSystemTheme = (event: MediaQueryListEvent) => { preferences.systemDark = event.matches }
onMounted(() => systemTheme.addEventListener('change', updateSystemTheme))
onUnmounted(() => systemTheme.removeEventListener('change', updateSystemTheme))

const themeOverrides = computed<GlobalThemeOverrides>(() => {
  const dark = preferences.isDark
  return {
    common: {
      primaryColor: dark ? '#60a5fa' : '#2563eb',
      primaryColorHover: dark ? '#93c5fd' : '#1d4ed8',
      primaryColorPressed: dark ? '#3b82f6' : '#1e40af',
      primaryColorSuppl: dark ? '#60a5fa' : '#2563eb',
      infoColor: dark ? '#22d3ee' : '#0891b2',
      infoColorHover: dark ? '#67e8f9' : '#0e7490',
      infoColorPressed: dark ? '#06b6d4' : '#155e75',
      successColor: dark ? '#34d399' : '#0d9488',
      warningColor: dark ? '#fbbf24' : '#d97706',
      errorColor: dark ? '#fb7185' : '#e11d48',
      bodyColor: dark ? '#0b0f17' : '#f2f6fb',
      cardColor: dark ? '#131b29' : '#ffffff',
      popoverColor: dark ? 'rgba(24, 34, 52, 0.90)' : 'rgba(255, 255, 255, 0.92)',
      modalColor: dark ? 'rgba(24, 34, 52, 0.90)' : 'rgba(255, 255, 255, 0.92)',
      textColorBase: dark ? '#f1f5f9' : '#0f172a',
      textColor1: dark ? '#f1f5f9' : '#0f172a',
      textColor2: dark ? '#94a3b8' : '#475569',
      textColor3: '#64748b',
      borderColor: dark ? 'rgba(148, 163, 184, 0.14)' : 'rgba(148, 163, 184, 0.24)',
      dividerColor: dark ? 'rgba(148, 163, 184, 0.14)' : 'rgba(148, 163, 184, 0.24)',
      borderRadius: '12px',
      borderRadiusSmall: '8px',
      fontFamily: "'Segoe UI', 'Microsoft YaHei UI', 'Microsoft YaHei', 'PingFang SC', sans-serif",
      fontSize: '13px',
    },
    Button: {
      borderRadiusMedium: '10px',
      borderRadiusSmall: '8px',
      heightMedium: '36px',
      heightSmall: '30px',
      fontWeight: '500',
      textColorPrimary: dark ? '#0b0f17' : '#ffffff',
      textColorHoverPrimary: dark ? '#0b0f17' : '#ffffff',
      textColorPressedPrimary: dark ? '#0b0f17' : '#ffffff',
      textColorFocusPrimary: dark ? '#0b0f17' : '#ffffff',
    },
    Input: {
      borderRadius: '11px',
      color: dark ? 'rgba(25, 35, 53, 0.68)' : 'rgba(255, 255, 255, 0.72)',
      colorFocus: dark ? 'rgba(24, 34, 52, 0.94)' : 'rgba(255, 255, 255, 0.96)',
      colorDisabled: dark ? 'rgba(19, 27, 41, 0.45)' : 'rgba(234, 240, 248, 0.55)',
      border: dark ? '1px solid rgba(148, 163, 184, 0.16)' : '1px solid rgba(148, 163, 184, 0.24)',
      borderHover: dark ? '1px solid rgba(96, 165, 250, 0.36)' : '1px solid rgba(37, 99, 235, 0.34)',
      borderFocus: dark ? '1px solid rgba(96, 165, 250, 0.56)' : '1px solid rgba(37, 99, 235, 0.52)',
      boxShadowFocus: dark ? '0 0 0 3px rgba(96, 165, 250, 0.16)' : '0 0 0 3px rgba(37, 99, 235, 0.12)',
    },
    Dropdown: {
      borderRadius: '12px',
      color: dark ? 'rgba(24, 34, 52, 0.94)' : 'rgba(255, 255, 255, 0.94)',
      optionColorHover: dark ? 'rgba(96, 165, 250, 0.14)' : 'rgba(37, 99, 235, 0.09)',
    },
  }
})
</script>
