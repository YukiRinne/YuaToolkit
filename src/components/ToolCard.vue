<template>
  <div
    class="tool-card"
    :class="{
      'is-unavailable': !tool.available,
      'is-selected': selected,
      'is-list': view === 'list',
      'is-launching': launching
    }"
    role="group"
    tabindex="0"
    :aria-label="`${tool.name}，${tool.available ? '已安装' : '未安装'}`"
    :aria-busy="launching"
    @click="handleCardClick"
    @dblclick="handleCardDoubleClick"
    @keydown="handleKeydown"
    @contextmenu.prevent="handleContextMenu"
  >
    <div class="card-status" aria-live="polite">
      <span v-if="tool.available" class="status-tag status-ok">
        <span class="status-dot" aria-hidden="true" />
        {{ tool.source === 'user' ? '用户目录' : '内置工具' }}
      </span>
      <span v-else class="status-tag status-missing">
        <span class="status-dot" aria-hidden="true" />
        未安装
      </span>
    </div>

    <div class="card-icon">
      <img
        v-if="iconSrc"
        :src="iconSrc"
        :alt="tool.name"
        draggable="false"
        @error="handleImageError"
      />
      <span v-else class="icon-text">{{ fallbackIcon }}</span>
    </div>

    <div class="card-body">
      <div class="card-name" :title="tool.name">{{ tool.name }}</div>
      <p class="card-desc" :title="tool.description">{{ tool.description || '暂无说明' }}</p>
    </div>

    <div class="card-foot">
      <div class="card-meta">
        <span class="card-cat" :title="categoryLabel">{{ categoryLabel }}</span>
        <span v-if="tool.version" class="card-ver" :title="tool.version">v{{ tool.version }}</span>
      </div>

      <div class="card-actions">
        <button
          class="launch-button"
          type="button"
          :disabled="launching"
          :title="launchHint"
          :aria-label="launchHint"
          @click.stop="requestLaunch"
          @dblclick.stop
          @contextmenu.prevent.stop="handleContextMenu"
        >
          <span v-if="launching" class="launch-spinner" aria-hidden="true" />
          <span v-else class="launch-symbol" aria-hidden="true" />
          <span>{{ launching ? '启动中' : launchLabel }}</span>
        </button>

        <button
          class="more-button"
          type="button"
          :aria-label="`查看 ${tool.name} 的更多操作`"
          title="更多操作"
          aria-haspopup="menu"
          @click.stop="handleMoreActions"
          @dblclick.stop
          @contextmenu.prevent.stop="handleMoreActions"
        >
          <span aria-hidden="true">•••</span>
        </button>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { convertFileSrc } from '@tauri-apps/api/tauri'
import { toolIconText, type Tool } from '../types/tool'
import { isTauri } from '../api/tools'

const props = withDefaults(
  defineProps<{
    tool: Tool
    selected?: boolean
    view?: 'grid' | 'list'
    launching?: boolean
  }>(),
  {
    selected: false,
    view: 'grid',
    launching: false
  }
)

const emit = defineEmits<{
  (e: 'launch', tool: Tool): void
  (e: 'select', tool: Tool): void
  (e: 'context', tool: Tool, event: MouseEvent): void
}>()

const imageFailed = ref(false)

watch(
  () => [props.tool.revision, props.tool.icon_path, props.tool.icon, props.tool.name],
  () => {
    imageFailed.value = false
  }
)

const iconSrc = computed(() => {
  if (!props.tool.icon_path || imageFailed.value) return ''
  if (!isTauri()) return ''
  return convertFileSrc(props.tool.icon_path)
})

const fallbackIcon = computed(() => toolIconText(props.tool))
const categoryLabel = computed(() => props.tool.category || '未分类')
const launchLabel = computed(() => (props.tool.available ? '启动' : '查看提示'))
const launchHint = computed(() => {
  if (props.launching) return `${props.tool.name} 正在启动`
  if (props.tool.available) return `启动 ${props.tool.name}`
  return props.tool.missing[0] ?? `${props.tool.name} 未安装`
})

function handleImageError() {
  imageFailed.value = true
}

function handleCardClick() {
  emit('select', props.tool)
}

function handleCardDoubleClick() {
  requestLaunch()
}

function requestLaunch() {
  if (props.launching) return
  emit('select', props.tool)
  emit('launch', props.tool)
}

function handleKeydown(event: KeyboardEvent) {
  if (event.target !== event.currentTarget) return
  if (event.repeat || (event.key !== 'Enter' && event.key !== ' ')) return

  event.preventDefault()
  requestLaunch()
}

function handleContextMenu(event: MouseEvent) {
  emit('context', props.tool, event)
}

function handleMoreActions(event: MouseEvent) {
  if (event.clientX === 0 && event.clientY === 0 && event.currentTarget instanceof HTMLElement) {
    const bounds = event.currentTarget.getBoundingClientRect()
    emit('context', props.tool, new MouseEvent('contextmenu', { clientX: bounds.left, clientY: bounds.bottom }))
    return
  }
  emit('context', props.tool, event)
}
</script>

<style scoped>
.tool-card {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: stretch;
  min-width: 0;
  min-height: 216px;
  padding: 16px;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface-glass);
  -webkit-backdrop-filter: var(--blur);
  backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--text);
  cursor: pointer;
  user-select: none;
  transition:
    transform 180ms cubic-bezier(0.22, 1, 0.36, 1),
    border-color 180ms ease,
    background-color 180ms ease,
    box-shadow 180ms ease;
}

.tool-card:hover {
  transform: translateY(-3px);
  border-color: var(--primary-border);
  background: var(--surface-elevated);
  box-shadow: var(--shadow), var(--glass-highlight);
}

.tool-card.is-selected {
  border-color: var(--primary);
  background: var(--surface-elevated);
  box-shadow:
    0 0 0 2px var(--primary-soft),
    var(--shadow),
    var(--glass-highlight);
}

.tool-card:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.tool-card:focus-within:not(:focus-visible) {
  border-color: var(--primary-border);
}

.card-status {
  position: absolute;
  z-index: 1;
  top: 16px;
  right: 16px;
}

.status-tag {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-height: 24px;
  padding: 3px 9px;
  border: 1px solid transparent;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  line-height: 1.2;
  white-space: nowrap;
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: currentColor;
}

.status-ok {
  border-color: var(--success);
  border-color: color-mix(in srgb, var(--success) 32%, transparent);
  background: var(--success-soft);
  color: var(--success);
}

.status-ok .status-dot {
  animation: status-breathe 2.6s ease-in-out infinite;
}

.status-missing {
  border-color: var(--border);
  background: var(--surface-soft);
  color: var(--text-muted);
}

.card-icon {
  display: flex;
  width: 52px;
  height: 52px;
  flex: 0 0 52px;
  align-items: center;
  justify-content: center;
  margin-bottom: 14px;
  overflow: hidden;
  border: 1px solid var(--primary-border);
  border-radius: 14px;
  background: linear-gradient(145deg, var(--primary-soft), var(--accent-soft));
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  color: var(--primary);
  transition:
    filter 180ms ease,
    opacity 180ms ease,
    border-color 180ms ease;
}

.tool-card.is-unavailable .card-icon {
  border-color: var(--border);
  background: var(--surface-soft);
  color: var(--text-muted);
  filter: saturate(0.65);
  opacity: 0.88;
}

.card-icon img {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.icon-text {
  max-width: 38px;
  overflow: hidden;
  font-size: 21px;
  font-weight: 700;
  letter-spacing: -0.02em;
  line-height: 1;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.card-body {
  min-width: 0;
  flex: 1 1 auto;
}

.card-name {
  margin-bottom: 6px;
  overflow: hidden;
  color: var(--text);
  font-size: 15px;
  font-weight: 650;
  letter-spacing: -0.01em;
  line-height: 1.35;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.card-desc {
  display: -webkit-box;
  min-height: 37.5px;
  margin: 0;
  overflow: hidden;
  color: var(--text-secondary);
  font-size: 12.5px;
  line-height: 1.5;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  line-clamp: 2;
}

.card-foot {
  display: flex;
  min-width: 0;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-top: 14px;
  padding-top: 12px;
  border-top: 1px solid var(--border);
}

.card-meta {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
}

.card-cat {
  min-width: 0;
  max-width: 88px;
  overflow: hidden;
  padding: 3px 9px;
  border: 1px solid var(--primary-border);
  border-radius: 999px;
  background: var(--primary-soft);
  color: var(--primary);
  font-size: 11px;
  font-weight: 600;
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.card-ver {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 110px;
  overflow: hidden;
  text-overflow: ellipsis;
  padding: 2px 6px;
  border-radius: 6px;
  background: var(--surface-soft);
  color: var(--text-muted);
  font-family: ui-monospace, 'Cascadia Mono', 'Consolas', monospace;
  font-size: 11px;
  line-height: 1.2;
  white-space: nowrap;
}

.card-actions {
  display: flex;
  flex: 0 0 auto;
  align-items: center;
  gap: 4px;
}

.launch-button,
.more-button {
  display: inline-flex;
  height: 30px;
  align-items: center;
  justify-content: center;
  border: 1px solid var(--primary-border);
  border-radius: 999px;
  background: var(--primary-soft);
  color: var(--primary);
  font: inherit;
  cursor: pointer;
  transition:
    border-color 160ms ease,
    background-color 160ms ease,
    color 160ms ease,
    box-shadow 160ms ease,
    transform 160ms ease;
}

.launch-button {
  gap: 6px;
  padding: 0 12px;
  font-size: 11.5px;
  font-weight: 600;
  white-space: nowrap;
}

.launch-button:hover:not(:disabled) {
  border-color: var(--primary);
  background: linear-gradient(135deg, var(--primary), var(--primary-hover));
  color: var(--on-primary);
  box-shadow: 0 4px 12px var(--primary-soft);
}

.launch-button:active:not(:disabled),
.more-button:active {
  transform: scale(0.97);
}

.tool-card.is-unavailable .launch-button {
  border-color: var(--border-strong);
  background: var(--surface-soft);
  color: var(--text-secondary);
}

.tool-card.is-unavailable .launch-button:hover:not(:disabled) {
  border-color: var(--primary-border);
  background: var(--primary-soft);
  color: var(--primary);
  box-shadow: none;
}

.launch-button:focus-visible,
.more-button:focus-visible {
  outline: 2px solid var(--primary);
  outline-offset: 2px;
}

.launch-button:disabled {
  cursor: wait;
  opacity: 0.72;
}

.launch-symbol {
  width: 0;
  height: 0;
  border-top: 3.5px solid transparent;
  border-bottom: 3.5px solid transparent;
  border-left: 5.5px solid currentColor;
}

.launch-spinner {
  width: 11px;
  height: 11px;
  border: 1.5px solid var(--primary-border);
  border-top-color: currentColor;
  border-radius: 50%;
  animation: card-spin 700ms linear infinite;
}

.more-button {
  width: 30px;
  padding: 0;
  border-color: transparent;
  background: transparent;
  color: var(--text-muted);
}

.more-button:hover {
  border-color: var(--border);
  background: var(--surface-soft);
  color: var(--text);
}

.more-button span {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 12px;
  letter-spacing: 1px;
  line-height: 1;
}

.tool-card.is-list {
  display: flex;
  min-height: 76px;
  flex-direction: row;
  align-items: center;
  gap: 14px;
  padding: 12px 16px;
  border-radius: 14px;
}

.tool-card.is-list:hover {
  transform: translateY(-2px);
}

.tool-card.is-list .card-status {
  position: static;
  order: 4;
  flex: 0 0 auto;
}

.tool-card.is-list .card-icon {
  order: 1;
  width: 44px;
  height: 44px;
  flex: 0 0 44px;
  margin-bottom: 0;
  border-radius: 12px;
}

.tool-card.is-list .icon-text {
  font-size: 18px;
}

.tool-card.is-list .card-body {
  order: 2;
}

.tool-card.is-list .card-name {
  margin-bottom: 2px;
  font-size: 14px;
}

.tool-card.is-list .card-desc {
  min-height: 0;
  font-size: 12px;
  -webkit-line-clamp: 1;
  line-clamp: 1;
}

.tool-card.is-list .card-foot {
  order: 3;
  flex: 0 0 auto;
  gap: 12px;
  margin-top: 0;
  padding-top: 0;
  border-top: 0;
}

@keyframes card-spin {
  to {
    transform: rotate(360deg);
  }
}

@keyframes status-breathe {
  0%,
  100% {
    opacity: 1;
    transform: scale(1);
  }
  50% {
    opacity: 0.6;
    transform: scale(0.85);
  }
}

@media (max-width: 900px) {
  .tool-card.is-list {
    gap: 10px;
    padding: 11px 14px;
  }

  .tool-card.is-list .card-foot {
    gap: 8px;
  }

  .tool-card.is-list .card-cat {
    max-width: 72px;
  }

  .tool-card.is-list .status-tag {
    padding-inline: 7px;
  }
}

@media (max-width: 640px) {
  .tool-card.is-list {
    display: grid;
    grid-template-columns: 44px minmax(0, 1fr) auto;
    grid-template-areas:
      'icon body status'
      'icon foot foot';
    align-items: center;
    gap: 10px 12px;
  }

  .tool-card.is-list .card-icon {
    grid-area: icon;
    align-self: start;
  }

  .tool-card.is-list .card-body {
    grid-area: body;
  }

  .tool-card.is-list .card-foot {
    grid-area: foot;
    width: 100%;
    justify-content: space-between;
  }

  .tool-card.is-list .card-status {
    grid-area: status;
    align-self: start;
  }
}

@media (prefers-reduced-motion: reduce) {
  .tool-card,
  .card-icon,
  .launch-button,
  .more-button {
    transition: none;
  }

  .tool-card:hover,
  .tool-card.is-list:hover,
  .launch-button:active:not(:disabled),
  .more-button:active {
    transform: none;
  }

  .status-ok .status-dot {
    animation: none;
  }

  .launch-spinner {
    animation-duration: 1.4s;
  }
}
</style>
