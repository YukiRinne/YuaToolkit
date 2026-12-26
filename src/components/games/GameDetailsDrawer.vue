<template>
  <GameDialog :open="open" :title="game?.title ?? '游戏资料'" :eyebrow="game?.developer || 'GAME DETAILS'" size="drawer" @close="emit('close')">
    <template v-if="game">
      <div class="gl-detail-overview">
        <GameArtwork :path="game.coverPath" :title="game.title" kind="cover" decorative />
        <div class="gl-detail-overview-copy">
          <div class="gl-detail-badges">
            <span class="gl-status-chip" :class="`gl-status-chip--${game.status}`">{{ statusNames[game.status] }}</span>
            <span v-if="game.metadataSource" class="gl-source-chip">{{ game.metadataSource }}</span>
          </div>
          <p v-if="game.originalTitle" class="gl-detail-original">{{ game.originalTitle }}</p>
        </div>
      </div>
      <dl class="gl-detail-facts">
        <div><dt>游玩时长</dt><dd>{{ formatPlayTime(game.totalPlaySeconds) }}</dd></div>
        <div><dt>启动次数</dt><dd>{{ game.launchCount }} 次</dd></div>
        <div v-if="game.releaseDate"><dt>发行日期</dt><dd>{{ game.releaseDate }}</dd></div>
        <div v-if="game.metadataSource"><dt>资料来源</dt><dd>{{ game.metadataSource }}</dd></div>
      </dl>
      <section class="gl-detail-section">
        <h3>关于这部作品</h3>
        <p class="gl-detail-description">{{ game.description || '还没有作品介绍，可以匹配网络资料或手动补充。' }}</p>
        <p v-if="game.translationSource" class="gl-footer-note gl-translation-note">中文转换：{{ game.translationSource }}</p>
        <details v-if="game.descriptionOriginal && game.descriptionOriginal !== game.description" class="gl-detail-original-text">
          <summary>查看介绍原文</summary>
          <p class="gl-detail-description">{{ game.descriptionOriginal }}</p>
        </details>
      </section>
      <section v-if="game.metadataWarnings?.length" class="gl-detail-section gl-metadata-warnings" aria-label="资料更新提示">
        <h3><AppIcon name="alert" :size="15" />资料更新提示</h3>
        <p v-for="warning in game.metadataWarnings" :key="warning">{{ warning }}</p>
        <button type="button" class="gl-secondary-button gl-retry-metadata" :disabled="!!metadataBlocked" :title="metadataBlocked || undefined" @click="emit('metadata')">
          <AppIcon name="refresh" :size="14" />重新匹配资料
        </button>
      </section>
      <section v-if="game.tags.length" class="gl-detail-section">
        <h3>作品标签</h3>
        <div class="gl-detail-tags"><span v-for="tag in game.tags" :key="`${getTagOriginalName(tag)}:${tag.source ?? ''}`" :title="getTagOriginalName(tag)">{{ getTagDisplayName(tag, preferences.gameTagTranslation) }}</span></div>
      </section>
      <section class="gl-detail-section">
        <h3>图片与文件</h3>
        <GameArtwork v-if="game.backgroundPath" class="gl-detail-background" :path="game.backgroundPath" :title="game.title" kind="backdrop" decorative />
        <div class="gl-detail-actions">
          <button type="button" class="gl-secondary-button" :disabled="readOnly || !!imageBusy" @click="emit('image', 'cover')">
            <span v-if="imageBusy === 'cover'" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="image" :size="15" />更换封面
          </button>
          <button type="button" class="gl-secondary-button" :disabled="readOnly || !!imageBusy" @click="emit('image', 'background')">
            <span v-if="imageBusy === 'background'" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="image" :size="15" />更换背景
          </button>
          <button type="button" class="gl-secondary-button" :disabled="revealBusy" @click="emit('reveal')">
            <span v-if="revealBusy" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="external" :size="15" />打开目录
          </button>
        </div>
      </section>
      <p v-if="metadataBlocked" class="gl-footer-note" role="status">{{ metadataBlocked }}</p>
    </template>
    <template #footer>
      <button type="button" class="gl-secondary-button" :disabled="readOnly" @click="emit('edit')">编辑详情</button>
      <button type="button" class="gl-primary-button" :disabled="!!metadataBlocked" :title="metadataBlocked || undefined" @click="emit('metadata')"><AppIcon name="sparkles" :size="15" />匹配网络资料</button>
    </template>
  </GameDialog>
</template>

<script setup lang="ts">
import type { Game, GameStatus } from '../../types/game'
import { usePreferencesStore } from '../../stores/preferences'
import { formatPlayTime, getTagDisplayName, getTagOriginalName } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameArtwork from './GameArtwork.vue'
import GameDialog from './GameDialog.vue'

defineProps<{
  open: boolean
  game: Game | null
  imageBusy: '' | 'cover' | 'background'
  revealBusy: boolean
  readOnly: boolean
  metadataBlocked: string
}>()
const preferences = usePreferencesStore()
const emit = defineEmits<{
  (event: 'close' | 'edit' | 'metadata' | 'reveal'): void
  (event: 'image', kind: 'cover' | 'background'): void
}>()
const statusNames: Record<GameStatus, string> = { unplayed: '未开始', playing: '游玩中', finished: '已通关', onhold: '搁置', dropped: '弃置' }
</script>
