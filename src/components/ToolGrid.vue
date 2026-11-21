<template>
  <n-spin :show="loading">
    <div v-if="error && tools.length" class="tool-refresh-warning" role="alert">
      <div class="warning-content">
        <span class="warning-badge" aria-hidden="true">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M10.29 3.86 1.82 18a2 2 0 0 0 1.71 3h16.94a2 2 0 0 0 1.71-3L13.71 3.86a2 2 0 0 0-3.42 0Z" />
            <line x1="12" y1="9" x2="12" y2="13" />
            <line x1="12" y1="17" x2="12.01" y2="17" />
          </svg>
        </span>
        <span class="warning-text">扫描失败，已保留上次结果：{{ error }}</span>
      </div>
      <n-button size="small" @click="emit('retry')">重新扫描</n-button>
    </div>

    <section
      v-if="error && !tools.length"
      class="state-box state-box--error"
      data-state="error"
      role="alert"
      aria-labelledby="tool-grid-error-title"
    >
      <div class="state-icon state-icon--error" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <circle cx="12" cy="12" r="9" />
          <line x1="12" y1="8" x2="12" y2="12.5" />
          <line x1="12" y1="16" x2="12.01" y2="16" />
        </svg>
      </div>
      <h3 id="tool-grid-error-title" class="state-title">工具加载失败</h3>
      <p class="state-description">{{ error }}</p>
      <div class="state-actions">
        <n-button type="primary" size="small" @click="emit('retry')">重新加载</n-button>
        <n-button size="small" @click="emit('open-dir')">打开工具目录</n-button>
      </div>
    </section>

    <div
      v-if="tools.length"
      class="tool-grid"
      :class="{ 'is-list': view === 'list' }"
      :data-view="view"
    >
      <ToolCard
        v-for="tool in tools"
        :key="tool.id"
        :tool="tool"
        :view="view"
        :selected="selectedId === tool.id"
        :launching="launchingIds.includes(tool.id)"
        @select="emit('select', $event)"
        @launch="emit('launch', $event)"
        @context="handleContext"
      />
    </div>

    <section
      v-if="!error && !tools.length"
      class="state-box state-box--empty"
      data-state="empty"
      aria-labelledby="tool-grid-empty-title"
    >
      <div class="state-icon state-icon--empty" aria-hidden="true">
        <svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
          <path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16Z" />
          <polyline points="3.27 6.96 12 12.01 20.73 6.96" />
          <line x1="12" y1="22.08" x2="12" y2="12" />
        </svg>
      </div>
      <h3 id="tool-grid-empty-title" class="state-title">{{ emptyTitle }}</h3>
      <p class="state-description">{{ emptyDescription }}</p>
      <div class="state-actions">
        <n-button type="primary" size="small" @click="emit('open-dir')">
          打开工具目录
        </n-button>
      </div>
    </section>
  </n-spin>
</template>

<script setup lang="ts">
import ToolCard from './ToolCard.vue'
import type { Tool } from '../types/tool'

withDefaults(
  defineProps<{
    tools: Tool[]
    loading: boolean
    error: string
    selectedId: string
    view?: 'grid' | 'list'
    launchingIds?: string[]
    emptyTitle?: string
    emptyDescription?: string
  }>(),
  {
    view: 'grid',
    launchingIds: () => [],
    emptyTitle: '还没有可用工具',
    emptyDescription: '打开工具目录添加工具，或调整搜索与筛选条件后再试。'
  }
)

const emit = defineEmits<{
  (e: 'select', tool: Tool): void
  (e: 'launch', tool: Tool): void
  (e: 'context', tool: Tool, event: MouseEvent): void
  (e: 'open-dir'): void
  (e: 'retry'): void
}>()

function handleContext(tool: Tool, event: MouseEvent) {
  emit('context', tool, event)
}
</script>

<style scoped>
.tool-refresh-warning {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  margin-bottom: 18px;
  padding: 12px 16px;
  border: 1px solid var(--warning);
  border-color: color-mix(in srgb, var(--warning) 36%, var(--border));
  border-radius: var(--radius);
  background: var(--warning-soft);
  -webkit-backdrop-filter: var(--blur);
  backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--text);
  font-size: 13px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.warning-content {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 10px;
}

.warning-badge {
  display: inline-flex;
  width: 28px;
  height: 28px;
  flex: 0 0 28px;
  align-items: center;
  justify-content: center;
  border-radius: 9px;
  background: var(--surface-elevated);
  border: 1px solid color-mix(in srgb, var(--warning) 32%, transparent);
  color: var(--warning);
}

.warning-text {
  color: var(--text-secondary);
}

.tool-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
  gap: 16px;
  min-width: 0;
}

.tool-grid.is-list {
  grid-template-columns: minmax(0, 1fr);
  gap: 10px;
}

.state-box {
  display: flex;
  min-height: 340px;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 48px 28px;
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface-glass);
  background-image: radial-gradient(circle at 50% 0%, var(--primary-soft), transparent 64%);
  -webkit-backdrop-filter: var(--blur);
  backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--text);
  text-align: center;
}

.state-box--error {
  border-color: var(--warning);
  border-color: color-mix(in srgb, var(--warning) 40%, var(--border));
  background-image: radial-gradient(circle at 50% 0%, var(--warning-soft), transparent 64%);
}

.state-icon {
  display: flex;
  width: 56px;
  height: 56px;
  align-items: center;
  justify-content: center;
  margin-bottom: 18px;
  border: 1px solid var(--primary-border);
  border-radius: 16px;
  background: linear-gradient(145deg, var(--primary-soft), var(--accent-soft));
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--primary);
}

.state-icon--error {
  border-color: var(--warning);
  border-color: color-mix(in srgb, var(--warning) 38%, transparent);
  background: var(--warning-soft);
  color: var(--warning);
}

.state-title {
  margin: 0;
  color: var(--text);
  font-size: 17px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1.4;
}

.state-description {
  max-width: 440px;
  margin: 8px 0 0;
  color: var(--text-secondary);
  font-size: 13.5px;
  line-height: 1.65;
  overflow-wrap: anywhere;
}

.state-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 10px;
  margin-top: 22px;
}

@media (max-width: 640px) {
  .tool-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .tool-refresh-warning {
    flex-direction: column;
    align-items: flex-start;
  }

  .state-box {
    min-height: 260px;
    padding: 32px 18px;
  }
}
</style>
