<template>
  <section class="gl-stage" :aria-label="`${game.title} 游戏详情`">
    <div class="gl-stage-hero-bg" aria-hidden="true">
      <GameArtwork class="gl-stage-backdrop" :path="game.backgroundPath || game.coverPath" :title="game.title" kind="backdrop" decorative />
      <div class="gl-stage-scrim"></div>
    </div>

    <div class="gl-stage-content">
      <div class="gl-stage-main">
        <GameArtwork class="gl-stage-cover" :path="game.coverPath" :title="game.title" kind="cover" decorative />
        <div class="gl-stage-copy">
          <div class="gl-stage-meta">
            <span class="gl-status-chip" :class="`gl-status-chip--${game.status}`">{{ statusNames[game.status] }}</span>
            <span v-if="active" class="gl-live-chip"><span></span>正在运行</span>
            <span class="gl-stage-kicker">{{ developerLine }}</span>
          </div>
          <h2 :title="game.title">{{ game.title }}</h2>
          <p v-if="game.originalTitle" class="gl-stage-original">{{ game.originalTitle }}</p>
          <dl class="gl-stage-facts">
            <div class="gl-stage-fact"><dt>累计游玩</dt><dd>{{ formatPlayTime(game.totalPlaySeconds) }}</dd></div>
            <div class="gl-stage-fact"><dt>启动次数</dt><dd>{{ game.launchCount }} 次</dd></div>
            <div class="gl-stage-fact"><dt>上次游玩</dt><dd>{{ lastPlayed }}</dd></div>
          </dl>
          <div class="gl-stage-actions">
            <button
              type="button"
              class="gl-launch-button"
              :class="{ 'is-running': active }"
              :disabled="readOnly || active || launching"
              :aria-busy="launching"
              :aria-label="active ? `${game.title} 正在运行` : launching ? `正在启动 ${game.title}` : `启动 ${game.title}`"
              @click="emit('launch')"
            >
              <span v-if="launching" class="gl-spinner gl-spinner--small"></span>
              <AppIcon v-else name="play" :size="15" />{{ active ? '运行中' : launching ? '正在启动' : '启动游戏' }}
            </button>
            <button type="button" class="gl-secondary-button" :disabled="readOnly" @click="emit('edit')"><AppIcon name="edit" :size="14" />编辑详情</button>
            <button type="button" class="gl-secondary-button" aria-label="查看游戏资料" @click="emit('details')"><AppIcon name="info" :size="14" />资料与文件</button>
            <button
              type="button"
              class="gl-icon-button gl-favorite-button"
              :class="{ 'is-favorite': game.favorite }"
              :aria-label="game.favorite ? '取消收藏' : '收藏游戏'"
              :title="game.favorite ? '取消收藏' : '收藏游戏'"
              :aria-pressed="game.favorite"
              :aria-busy="favoriteBusy"
              :disabled="readOnly || favoriteBusy"
              @click="emit('favorite', !game.favorite)"
            >
              <span v-if="favoriteBusy" class="gl-spinner gl-spinner--small"></span>
              <AppIcon v-else name="heart" :size="17" />
            </button>
          </div>
        </div>
      </div>

      <div class="gl-stage-about">
        <h3>关于这部作品</h3>
        <p>{{ game.description || '还没有作品介绍。可以在资料与文件中匹配网络资料，或手动编辑详情。' }}</p>
        <div v-if="game.tags.length" class="gl-stage-tags">
          <span v-for="tag in game.tags" :key="`${getTagOriginalName(tag)}:${tag.source ?? ''}`" class="gl-tag" :title="getTagOriginalName(tag)">{{ getTagDisplayName(tag, preferences.gameTagTranslation) }}</span>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import type { Game, GameStatus } from '../../types/game'
import { usePreferencesStore } from '../../stores/preferences'
import { formatPlayTime, getTagDisplayName, getTagOriginalName } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameArtwork from './GameArtwork.vue'

const props = defineProps<{ game: Game; active: boolean; launching: boolean; favoriteBusy: boolean; readOnly: boolean }>()
const preferences = usePreferencesStore()
const emit = defineEmits<{
  (event: 'launch' | 'details' | 'edit'): void
  (event: 'favorite', favorite: boolean): void
}>()
const statusNames: Record<GameStatus, string> = { unplayed: '未开始', playing: '游玩中', finished: '已通关', onhold: '搁置', dropped: '弃置' }
const developerLine = computed(() => [props.game.developer, props.game.releaseDate].filter(Boolean).join(' · ') || '本地游戏')
const lastPlayed = computed(() => props.game.lastPlayedAt === null ? '尚未游玩' : new Date(props.game.lastPlayedAt).toLocaleDateString('zh-CN'))
</script>
