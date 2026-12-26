<template>
  <section class="gl-collection" aria-label="游戏列表" :data-view="layout">
    <div class="gl-cover-grid" :class="{ 'gl-cover-grid--list': layout === 'list' }">
      <article v-for="game in games" :key="game.id" class="gl-collection-card" :class="{ 'is-selected': game.id === selectedId, 'is-running': activeIds.includes(game.id) }">
        <div class="gl-collection-poster">
          <button type="button" class="gl-collection-cover" :aria-label="`选择 ${game.title}`" :aria-pressed="game.id === selectedId" @click="emit('select', game.id)" @dblclick="emit('open-stage', game.id)">
            <GameArtwork :path="game.coverPath" :title="game.title" kind="cover" decorative />
          </button>
          <template v-if="layout === 'grid'">
            <span v-if="activeIds.includes(game.id)" class="gl-live-chip gl-poster-status"><span></span>运行中</span>
            <span v-else class="gl-status-chip gl-poster-status" :class="`gl-status-chip--${game.status}`">{{ statusNames[game.status] }}</span>
            <button
              type="button"
              class="gl-icon-button gl-cover-favorite gl-poster-favorite"
              :class="{ 'is-favorite': game.favorite }"
              :aria-label="game.favorite ? `取消收藏 ${game.title}` : `收藏 ${game.title}`"
              :aria-pressed="game.favorite"
              :aria-busy="favoriteBusyIds.includes(game.id)"
              :disabled="readOnly || favoriteBusyIds.includes(game.id)"
              @click="emit('favorite', game.id, !game.favorite)"
            >
              <span v-if="favoriteBusyIds.includes(game.id)" class="gl-spinner gl-spinner--small"></span>
              <AppIcon v-else name="heart" :size="15" />
            </button>
          </template>
        </div>

        <div class="gl-collection-body">
          <div v-if="layout === 'list'" class="gl-collection-topline">
            <span v-if="activeIds.includes(game.id)" class="gl-live-chip"><span></span>运行中</span>
            <span v-else class="gl-status-chip" :class="`gl-status-chip--${game.status}`">{{ statusNames[game.status] }}</span>
          </div>
          <button type="button" class="gl-collection-title" :title="game.title" @click="emit('open-stage', game.id)">{{ game.title }}</button>
          <p class="gl-collection-developer" :title="game.developer || game.originalTitle">{{ game.developer || game.originalTitle || '本地游戏' }}</p>
          <div class="gl-collection-tags">
            <span v-for="tag in game.tags.slice(0, 2)" :key="`${getTagOriginalName(tag)}:${tag.source ?? ''}`" class="gl-tag" :title="getTagOriginalName(tag)">{{ getTagDisplayName(tag, preferences.gameTagTranslation) }}</span>
            <span v-if="!game.tags.length" class="gl-tag gl-tag--muted">未添加标签</span>
          </div>
        </div>

        <div class="gl-collection-info">
          <span class="gl-card-playtime"><AppIcon name="clock" :size="13" />{{ formatPlayTime(game.totalPlaySeconds) }}</span>
          <div class="gl-card-actions">
            <button
              v-if="layout === 'list'"
              type="button"
              class="gl-icon-button gl-cover-favorite"
              :class="{ 'is-favorite': game.favorite }"
              :aria-label="game.favorite ? `取消收藏 ${game.title}` : `收藏 ${game.title}`"
              :aria-pressed="game.favorite"
              :aria-busy="favoriteBusyIds.includes(game.id)"
              :disabled="readOnly || favoriteBusyIds.includes(game.id)"
              @click="emit('favorite', game.id, !game.favorite)"
            >
              <span v-if="favoriteBusyIds.includes(game.id)" class="gl-spinner gl-spinner--small"></span>
              <AppIcon v-else name="heart" :size="15" />
            </button>
            <button type="button" class="gl-card-launch" :disabled="readOnly || !!launchingId || activeIds.includes(game.id)" :aria-label="activeIds.includes(game.id) ? `${game.title} 正在运行` : `启动 ${game.title}`" :aria-busy="launchingId === game.id" @click="emit('launch', game.id)">
              <span v-if="launchingId === game.id" class="gl-spinner gl-spinner--small"></span>
              <AppIcon v-else name="play" :size="12" />{{ activeIds.includes(game.id) ? '运行中' : launchingId === game.id ? '启动中' : '启动' }}
            </button>
            <button type="button" class="gl-icon-button gl-card-details" :aria-label="`查看 ${game.title} 的资料`" title="查看资料与管理" @click="emit('details', game.id)">
              <AppIcon name="more" :size="17" />
            </button>
          </div>
        </div>
      </article>
    </div>
  </section>
</template>

<script setup lang="ts">
import type { Game, GameStatus } from '../../types/game'
import { usePreferencesStore } from '../../stores/preferences'
import { formatPlayTime, getTagDisplayName, getTagOriginalName } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameArtwork from './GameArtwork.vue'

defineProps<{ games: Game[]; selectedId: string; activeIds: string[]; favoriteBusyIds: string[]; launchingId: string; layout: 'grid' | 'list'; readOnly: boolean }>()
const preferences = usePreferencesStore()
const emit = defineEmits<{
  (event: 'select' | 'open-stage' | 'launch' | 'details', id: string): void
  (event: 'favorite', id: string, favorite: boolean): void
}>()
const statusNames: Record<GameStatus, string> = { unplayed: '未开始', playing: '游玩中', finished: '已通关', onhold: '搁置', dropped: '弃置' }
</script>
