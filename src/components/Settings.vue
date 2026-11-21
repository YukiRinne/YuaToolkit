<template>
  <div class="settings-page">
    <header class="page-heading">
      <h1 class="page-title placeholder-title">设置</h1>
      <p class="page-subtitle">让工作台更合你的习惯。</p>
    </header>

    <section class="settings-panel">
      <div class="panel-title">
        <span class="panel-icon" aria-hidden="true">
          <AppIcon name="sun" :size="16" />
        </span>
        <h2>外观与交互</h2>
        <span class="autosave-badge">自动保存</span>
      </div>

      <div class="setting-row theme-row">
        <div class="setting-copy">
          <h3>界面主题</h3>
          <p>选择喜欢的外观，或跟随系统明暗变化。</p>
        </div>
        <div class="theme-options" role="group" aria-label="界面主题">
          <button
            v-for="option in themeOptions"
            :key="option.key"
            type="button"
            :class="{ selected: preferences.theme === option.key }"
            :aria-pressed="preferences.theme === option.key"
            @click="preferences.theme = option.key"
          >
            <span class="theme-preview" :class="option.key" aria-hidden="true">
              <span class="preview-sidebar">
                <i />
                <i />
                <i />
              </span>
              <span class="preview-lines">
                <i />
                <i />
                <i />
              </span>
            </span>
            <span class="theme-option-label">
              <AppIcon :name="option.icon" :size="14" />
              <span>{{ option.label }}</span>
              <AppIcon v-if="preferences.theme === option.key" name="check" :size="14" />
            </span>
          </button>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <h3>工具显示方式</h3>
          <p>在卡片网格与紧凑列表之间切换。</p>
        </div>
        <div class="option-switch" role="group" aria-label="默认工具显示方式">
          <button
            type="button"
            :class="{ selected: preferences.view === 'grid' }"
            :aria-pressed="preferences.view === 'grid'"
            @click="preferences.view = 'grid'"
          >
            <AppIcon name="grid" :size="15" />
            <span>网格</span>
          </button>
          <button
            type="button"
            :class="{ selected: preferences.view === 'list' }"
            :aria-pressed="preferences.view === 'list'"
            @click="preferences.view = 'list'"
          >
            <AppIcon name="list" :size="15" />
            <span>列表</span>
          </button>
        </div>
      </div>
    </section>

    <section class="settings-panel">
      <div class="panel-title">
        <span class="panel-icon panel-icon--accent" aria-hidden="true">
          <AppIcon name="tag" :size="16" />
        </span>
        <h2>游戏资料</h2>
        <span class="autosave-badge">自动保存</span>
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <h3>中文标签</h3>
          <p>使用本地词库显示中文标签；未收录的标签保留原文。关闭后显示原词，设置会自动保存。</p>
        </div>
        <label class="preference-switch">
          <input v-model="preferences.gameTagTranslation" type="checkbox" aria-label="中文标签" />
          <span class="preference-switch-track" aria-hidden="true"><span /></span>
          <span class="preference-switch-text">{{ preferences.gameTagTranslation ? '已开启' : '已关闭' }}</span>
        </label>
      </div>
    </section>

    <section class="settings-panel">
      <div class="panel-title">
        <span class="panel-icon" aria-hidden="true">
          <AppIcon name="folder" :size="16" />
        </span>
        <h2>工具管理</h2>
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <h3>工具目录</h3>
          <p>每个工具一个文件夹，包含 tool.json 与程序文件。</p>
        </div>
        <n-button @click="$emit('open-dir')">打开工具目录</n-button>
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <h3>重新扫描工具</h3>
          <p>添加或更新工具后，刷新清单与安装状态。</p>
        </div>
        <n-button :loading="store.loading" @click="$emit('refresh')">重新扫描</n-button>
      </div>
    </section>

    <section class="about-panel">
      <img
        class="about-logo"
        src="/brand/yuatoolkit.png"
        alt=""
        width="44"
        height="44"
        draggable="false"
      />
      <div class="about-info">
        <strong>YuaToolkit <span>v{{ appVersion }}</span></strong>
        <p>解包 · 立绘合成 · 工具管理</p>
      </div>
      <span class="about-note">为热爱留一处工作台</span>
    </section>
  </div>
</template>

<script setup lang="ts">
import AppIcon from './AppIcon.vue'
import { appVersion, usePreferencesStore, type ThemePreference } from '../stores/preferences'
import { useToolStore } from '../stores/tools'

const preferences = usePreferencesStore()
const store = useToolStore()

const themeOptions: { key: ThemePreference; label: string; icon: string }[] = [
  { key: 'light', label: '浅色', icon: 'sun' },
  { key: 'dark', label: '深色', icon: 'moon' },
  { key: 'system', label: '跟随系统', icon: 'monitor' }
]

defineEmits<{
  (e: 'open-dir'): void
  (e: 'refresh'): void
}>()
</script>

<style scoped>
.settings-page {
  display: flex;
  max-width: 960px;
  flex-direction: column;
  gap: 18px;
}

.page-heading {
  margin-bottom: 4px;
}

.page-title {
  margin: 0 0 6px;
  color: var(--text);
  font-size: 26px;
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1.25;
}

.page-subtitle {
  margin: 0;
  color: var(--text-secondary);
  font-size: 13.5px;
  line-height: 1.5;
}

.settings-panel {
  padding: 20px 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface-glass);
  -webkit-backdrop-filter: var(--blur);
  backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
}

.panel-title {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 6px;
}

.panel-icon {
  display: inline-flex;
  width: 32px;
  height: 32px;
  flex: 0 0 32px;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--primary-border);
  border-radius: 10px;
  background: var(--primary-soft);
  color: var(--primary);
}

.panel-icon--accent {
  border-color: color-mix(in srgb, var(--accent) 30%, transparent);
  background: var(--accent-soft);
  color: var(--accent);
}

.panel-title h2 {
  margin: 0;
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
  letter-spacing: -0.01em;
}

.autosave-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-left: auto;
  padding: 3px 10px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface-soft);
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 550;
}

.autosave-badge::before {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--success);
  content: '';
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 18px 0;
}

.setting-row + .setting-row {
  border-top: 1px solid var(--border);
}

.setting-row:last-child {
  padding-bottom: 4px;
}

.setting-copy {
  min-width: 0;
  max-width: 540px;
}

.setting-row h3 {
  margin: 0 0 5px;
  color: var(--text);
  font-size: 13.5px;
  font-weight: 600;
  line-height: 1.4;
}

.setting-row p {
  margin: 0;
  color: var(--text-secondary);
  font-size: 12.5px;
  line-height: 1.65;
}

.theme-row {
  align-items: flex-start;
}

.theme-options {
  display: flex;
  flex-shrink: 0;
  gap: 10px;
}

.theme-options > button {
  width: 118px;
  padding: 6px;
  border: 1px solid var(--border);
  border-radius: 13px;
  background: var(--surface-soft);
  color: var(--text-secondary);
  font: inherit;
  cursor: pointer;
  transition:
    transform 160ms ease,
    border-color 160ms ease,
    background-color 160ms ease,
    color 160ms ease,
    box-shadow 160ms ease;
}

.theme-options > button:hover {
  transform: translateY(-1px);
  border-color: var(--primary-border);
  background: var(--surface-elevated);
  color: var(--text);
}

.theme-options > button.selected {
  border-color: var(--primary);
  background: var(--primary-soft);
  box-shadow:
    0 0 0 2px var(--primary-soft),
    var(--shadow-sm);
  color: var(--primary);
}

.theme-options > button:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.theme-preview {
  display: flex;
  height: 70px;
  align-items: stretch;
  gap: 6px;
  padding: 6px;
  overflow: hidden;
  border: 1px solid #dbe4f0;
  border-radius: 9px;
  background: linear-gradient(145deg, #f3f6fb 0%, #e8eff8 100%);
}

.preview-sidebar {
  display: flex;
  width: 24px;
  flex: 0 0 24px;
  flex-direction: column;
  gap: 4px;
  padding: 5px 4px;
  border: 1px solid rgba(255, 255, 255, 0.95);
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.88);
  box-shadow: 0 2px 6px rgba(15, 23, 42, 0.08);
}

.preview-sidebar i {
  display: block;
  width: 72%;
  height: 4px;
  border-radius: 999px;
  background: #cbd5e1;
}

.preview-sidebar i:first-child {
  width: 100%;
  height: 5px;
  background: #2563eb;
}

.preview-sidebar i:nth-child(2) {
  width: 84%;
}

.preview-lines {
  display: grid;
  flex: 1;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  grid-template-rows: 11px 1fr;
  gap: 5px;
  padding: 1px 0;
}

.preview-lines i {
  display: block;
  border: 1px solid rgba(203, 213, 225, 0.72);
  border-radius: 5px;
  background: rgba(255, 255, 255, 0.84);
}

.preview-lines i:first-child {
  grid-column: 1 / -1;
  background: linear-gradient(90deg, rgba(37, 99, 235, 0.16), rgba(255, 255, 255, 0.88));
}

.dark.theme-preview {
  border-color: #24324a;
  background: linear-gradient(145deg, #0b1120 0%, #111b2e 100%);
}

.dark .preview-sidebar {
  border-color: rgba(148, 163, 184, 0.18);
  background: rgba(30, 41, 59, 0.86);
  box-shadow: 0 2px 8px rgba(0, 0, 0, 0.35);
}

.dark .preview-sidebar i {
  background: #475569;
}

.dark .preview-sidebar i:first-child {
  background: #60a5fa;
}

.dark .preview-lines i {
  border-color: rgba(148, 163, 184, 0.16);
  background: rgba(30, 41, 59, 0.78);
}

.dark .preview-lines i:first-child {
  background: linear-gradient(90deg, rgba(96, 165, 250, 0.24), rgba(30, 41, 59, 0.85));
}

.system.theme-preview {
  border-color: rgba(148, 163, 184, 0.38);
  background: linear-gradient(128deg, #f3f6fb 0%, #e8eff8 49.5%, #0f172a 50.5%, #111b2e 100%);
}

.system .preview-sidebar {
  border-color: rgba(255, 255, 255, 0.85);
  background: rgba(255, 255, 255, 0.86);
}

.system .preview-lines i:first-child {
  border-color: rgba(148, 163, 184, 0.28);
  background: linear-gradient(90deg, rgba(255, 255, 255, 0.88) 42%, rgba(30, 41, 59, 0.82) 58%);
}

.system .preview-lines i:nth-child(2) {
  border-color: rgba(203, 213, 225, 0.72);
  background: rgba(255, 255, 255, 0.84);
}

.system .preview-lines i:nth-child(3) {
  border-color: rgba(148, 163, 184, 0.2);
  background: rgba(30, 41, 59, 0.8);
}

.theme-option-label {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 8px 0 3px;
  font-size: 11.5px;
  font-weight: 600;
}

.option-switch {
  display: inline-flex;
  flex-shrink: 0;
  gap: 4px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface-soft);
}

.option-switch button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 14px;
  border: 0;
  border-radius: 999px;
  background: transparent;
  color: var(--text-secondary);
  font: inherit;
  font-size: 12.5px;
  font-weight: 550;
  cursor: pointer;
  transition:
    background-color 160ms ease,
    color 160ms ease,
    box-shadow 160ms ease;
}

.option-switch button:hover:not(.selected) {
  background: var(--surface-hover);
  color: var(--text);
}

.option-switch button.selected {
  background: var(--surface-elevated);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--primary);
}

.option-switch button:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.preference-switch {
  position: relative;
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  gap: 10px;
  color: var(--text-secondary);
  font-size: 12.5px;
  font-weight: 550;
  cursor: pointer;
  user-select: none;
}

.preference-switch input {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
}

.preference-switch-track {
  display: flex;
  width: 44px;
  height: 24px;
  align-items: center;
  padding: 3px;
  border: 1px solid var(--border-strong);
  border-radius: 999px;
  background: var(--surface-soft);
  box-shadow: inset 0 1px 2px rgba(15, 23, 42, 0.08);
  transition:
    background-color 200ms ease,
    border-color 200ms ease,
    box-shadow 200ms ease;
}

.preference-switch-track > span {
  width: 16px;
  height: 16px;
  border: 1px solid var(--border);
  border-radius: 50%;
  background: var(--surface-elevated);
  box-shadow: var(--shadow-sm);
  transition:
    transform 220ms cubic-bezier(0.22, 1, 0.36, 1),
    background-color 200ms ease,
    border-color 200ms ease;
}

.preference-switch input:checked + .preference-switch-track {
  border-color: var(--primary);
  background: var(--primary);
  box-shadow: 0 0 0 3px var(--primary-soft);
}

.preference-switch input:checked + .preference-switch-track > span {
  transform: translateX(20px);
  border-color: transparent;
  background: #ffffff;
}

.preference-switch input:focus-visible + .preference-switch-track {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.preference-switch-text {
  min-width: 38px;
}

.about-panel {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 20px 24px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface-glass);
  background-image: radial-gradient(circle at 0% 50%, var(--primary-soft), transparent 46%);
  -webkit-backdrop-filter: var(--blur);
  backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
}

.about-logo {
  display: block;
  width: 44px;
  height: 44px;
  flex-shrink: 0;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface-elevated);
  box-shadow: var(--shadow-sm);
  object-fit: contain;
}

.about-info {
  min-width: 0;
}

.about-panel strong {
  display: inline-flex;
  align-items: center;
  color: var(--text);
  font-size: 14.5px;
  font-weight: 700;
  letter-spacing: -0.01em;
}

.about-panel strong span {
  margin-left: 8px;
  padding: 2px 8px;
  border: 1px solid var(--primary-border);
  border-radius: 999px;
  background: var(--primary-soft);
  color: var(--primary);
  font-size: 11px;
  font-weight: 600;
}

.about-panel p {
  margin: 5px 0 0;
  color: var(--text-secondary);
  font-size: 12.5px;
}

.about-note {
  margin-left: auto;
  color: var(--text-muted);
  font-size: 12px;
  white-space: nowrap;
}

@media (max-width: 1100px) {
  .theme-row {
    flex-wrap: wrap;
    gap: 16px;
  }
}

@media (max-width: 680px) {
  .settings-panel {
    padding: 18px;
  }

  .setting-row {
    flex-wrap: wrap;
    gap: 14px;
  }

  .theme-options {
    width: 100%;
  }

  .theme-options > button {
    flex: 1;
    min-width: 0;
  }

  .about-panel {
    padding: 16px 18px;
  }

  .about-note {
    display: none;
  }
}

@media (prefers-reduced-motion: reduce) {
  .theme-options > button,
  .option-switch button,
  .preference-switch-track,
  .preference-switch-track > span {
    transition: none;
  }

  .theme-options > button:hover {
    transform: none;
  }
}
</style>
