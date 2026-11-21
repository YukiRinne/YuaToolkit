<template>
  <section class="gl-toolbar" aria-label="游戏库筛选与显示方式">
    <h2 class="gl-sr-only">{{ keyword.trim() ? '搜索结果' : '游戏库' }}</h2>
    <div class="gl-toolbar-row">
      <nav class="gl-view-tabs" aria-label="游戏仓库视图">
        <button v-for="tab in tabs" :key="tab.key" type="button" :class="{ active: view === tab.key }" :aria-current="view === tab.key ? 'page' : undefined" @click="emit('update:view', tab.key)">
          <AppIcon :name="tab.icon" :size="14" /><span>{{ tab.label }}</span>
        </button>
      </nav>
      <div class="gl-toolbar-meta">
        <span v-if="view === 'collection'" class="gl-library-hint">双击封面查看详情 · 点击启动开始游玩</span>
        <span class="gl-toolbar-count">{{ keyword.trim() ? '搜索结果 · ' : '' }}{{ count }} 部作品</span>
        <div v-if="view === 'collection'" class="gl-view-switch" role="group" aria-label="游戏显示方式">
          <button type="button" :class="{ active: layout === 'grid' }" :aria-pressed="layout === 'grid'" aria-label="游戏网格视图" title="网格视图" @click="emit('update:layout', 'grid')"><AppIcon name="grid" :size="15" /></button>
          <button type="button" :class="{ active: layout === 'list' }" :aria-pressed="layout === 'list'" aria-label="游戏列表视图" title="列表视图" @click="emit('update:layout', 'list')"><AppIcon name="list" :size="16" /></button>
        </div>
      </div>
    </div>
    <div class="gl-filter-row">
      <label class="gl-compact-select">
        <AppIcon name="game" :size="14" />
        <select :value="statusFilter" aria-label="按游玩状态筛选" @change="emit('update:status-filter', ($event.target as HTMLSelectElement).value as GameStatus | 'all')">
          <option value="all">全部游玩状态</option>
          <option value="unplayed">未开始</option>
          <option value="playing">游玩中</option>
          <option value="finished">已通关</option>
          <option value="onhold">搁置</option>
          <option value="dropped">弃置</option>
        </select>
        <AppIcon name="chevronDown" :size="12" class="gl-select-caret" aria-hidden="true" />
      </label>
      <label class="gl-compact-select gl-tag-select">
        <AppIcon name="tag" :size="14" />
        <select :value="activeTag" aria-label="按标签筛选" @change="emit('update:active-tag', ($event.target as HTMLSelectElement).value)">
          <option value="">全部标签</option>
          <option v-for="tag in tags" :key="tag.name" :value="tag.name" :title="tag.name">{{ tag.display }}</option>
        </select>
        <AppIcon name="chevronDown" :size="12" class="gl-select-caret" aria-hidden="true" />
      </label>
      <button type="button" class="gl-filter-toggle" :class="{ active: favoriteOnly }" :aria-pressed="favoriteOnly" @click="emit('update:favorite-only', !favoriteOnly)">
        <AppIcon name="heart" :size="14" />只看收藏
      </button>
      <button v-if="hasFilters" type="button" class="gl-text-button gl-clear-filters" @click="emit('clear-filters')">
        <AppIcon name="x" :size="13" />清除筛选
      </button>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { GameStatus } from '../../types/game'
import AppIcon from '../AppIcon.vue'

type GameView = 'stage' | 'collection' | 'calendar'
const props = defineProps<{
  view: GameView
  keyword: string
  statusFilter: GameStatus | 'all'
  favoriteOnly: boolean
  activeTag: string
  tags: Array<{ name: string; display: string }>
  count: number
  layout: 'grid' | 'list'
}>()
const emit = defineEmits<{
  (event: 'update:view', value: GameView): void
  (event: 'update:status-filter', value: GameStatus | 'all'): void
  (event: 'update:favorite-only', value: boolean): void
  (event: 'update:active-tag', value: string): void
  (event: 'update:layout', value: 'grid' | 'list'): void
  (event: 'clear-filters'): void
}>()
const tabs: Array<{ key: GameView; label: string; icon: string }> = [
  { key: 'collection', label: '全部游戏', icon: 'grid' },
  { key: 'stage', label: '游戏详情', icon: 'info' },
  { key: 'calendar', label: '游玩记录', icon: 'calendar' },
]
const hasFilters = computed(() => Boolean(props.keyword.trim() || props.statusFilter !== 'all' || props.favoriteOnly || props.activeTag))
</script>
