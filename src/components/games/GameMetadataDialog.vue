<template>
  <GameDialog
    :open="open && !background"
    title="匹配游戏资料"
    :description="importMode ? `“${game?.title ?? ''}”已导入。请选择对应的作品，随后更新名称、封面和中文资料。` : '核对标题、开发商与发行日期，选择对应的作品。'"
    eyebrow="METADATA MATCH"
    size="large"
    :close-disabled="applying"
    @close="emit('close')"
  >
    <p v-if="importProgress" class="gl-footer-note gl-import-progress">{{ importProgress }}</p>
    <form class="gl-metadata-search" @submit.prevent="search">
      <label class="gl-field gl-metadata-query">
        <span>搜索关键词</span>
        <div class="gl-input-with-action">
          <input v-model.trim="query" data-autofocus autocomplete="off" required :disabled="applying" placeholder="输入游戏标题或原名" />
          <button type="submit" class="gl-primary-button" :disabled="applying || searching || !query.trim()" :aria-busy="searching">
            <span v-if="searching" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="search" :size="15" />{{ searching ? '搜索中' : '搜索' }}
          </button>
        </div>
      </label>
      <label class="gl-field gl-metadata-source">
        <span>资料来源</span>
        <select v-model="source" :disabled="applying">
          <option value="all">全部来源</option>
          <option value="bangumi">Bangumi</option>
          <option value="vndb">VNDB</option>
        </select>
      </label>
    </form>

    <div v-if="warnings.length" class="gl-library-notice" role="alert">
      <AppIcon name="alert" :size="16" />
      <span><strong>部分资料来源未返回结果，请重新搜索或手动确认。</strong>{{ warnings.join(' ') }}</span>
    </div>
    <div class="gl-metadata-results" aria-live="polite">
      <div v-if="searching" class="gl-dialog-loading">
        <span class="gl-spinner"></span>
        <strong>正在查询资料库</strong>
        <p>候选结果返回后需要由你手动确认。</p>
      </div>
      <div v-else-if="error" class="gl-dialog-error" role="alert">
        <AppIcon name="alert" :size="20" />
        <div><strong>搜索失败</strong><p>{{ error }}</p></div>
      </div>
      <div v-else-if="searched && !candidates.length" class="gl-dialog-loading">
        <span class="gl-empty-icon"><AppIcon name="search" :size="23" /></span>
        <strong>没有找到候选资料</strong>
        <p>尝试作品原名、补充系列名，或切换资料来源。</p>
      </div>
      <div v-else-if="candidates.length" class="gl-candidate-list" role="radiogroup" aria-label="候选游戏资料">
        <button
          v-for="candidate in candidates"
          :key="`${candidate.source}-${candidate.sourceId}`"
          type="button"
          class="gl-candidate"
          :class="{ 'is-selected': selected?.source === candidate.source && selected.sourceId === candidate.sourceId }"
          role="radio"
          :aria-checked="selected?.source === candidate.source && selected.sourceId === candidate.sourceId"
          :disabled="applying"
          @click="selected = candidate"
        >
          <span class="gl-candidate-radio" aria-hidden="true"><span></span></span>
          <span class="gl-candidate-image">
            <img v-if="candidate.coverUrl && !brokenImages.has(candidate.coverUrl)" :src="candidate.coverUrl" alt="" @error="markBroken(candidate.coverUrl)" />
            <AppIcon v-else name="image" :size="22" />
          </span>
          <span class="gl-candidate-copy">
            <span class="gl-candidate-topline">
              <span class="gl-source-chip" :class="`gl-source-chip--${candidate.source}`">{{ candidate.source === 'bangumi' ? 'Bangumi' : 'VNDB' }}</span>
              <span v-if="candidate.score !== null" class="gl-candidate-score">★ {{ candidate.score.toFixed(1) }}</span>
            </span>
            <strong>{{ candidate.title }}</strong>
            <small v-if="candidate.originalTitle">{{ candidate.originalTitle }}</small>
            <span class="gl-candidate-meta">{{ [candidate.developer, candidate.releaseDate].filter(Boolean).join(' · ') || '资料未注明开发商与日期' }}</span>
            <span v-if="candidate.description" class="gl-candidate-description">{{ candidate.description }}</span>
            <span v-if="candidate.tags.length" class="gl-candidate-tags">
              <span v-for="tag in candidate.tags.slice(0, 4)" :key="`${getTagOriginalName(tag)}:${tag.source ?? candidate.source}`" :title="getTagOriginalName(tag)">{{ getTagDisplayName(tag, preferences.gameTagTranslation) }}</span>
            </span>
          </span>
        </button>
      </div>
      <div v-else class="gl-dialog-loading">
        <span class="gl-empty-icon"><AppIcon name="sparkles" :size="23" /></span>
        <strong>从标题开始匹配</strong>
        <p>搜索 Bangumi 与 VNDB，核对标题、开发商和发行日期后再选择。</p>
      </div>
    </div>

    <p v-if="applyError" class="gl-form-error" role="alert"><AppIcon name="alert" :size="15" />{{ applyError }}</p>

    <template #footer>
      <div class="gl-dialog-footer-split">
        <p class="gl-footer-note">{{ selected ? `已选择：${selected.title}` : '尚未选择候选资料' }}</p>
        <div>
          <button type="button" class="gl-text-button gl-background-metadata" @click="emit('minimize')">转到后台</button>
          <button type="button" class="gl-secondary-button" :disabled="applying" @click="emit('close')">{{ importMode ? '跳过此游戏' : '取消' }}</button>
          <button type="button" class="gl-primary-button" :disabled="!selected || applying || searching || readOnly" :aria-busy="applying" @click="apply">
            <span v-if="applying" class="gl-spinner gl-spinner--small"></span>{{ applying ? '更新封面与中文资料中' : '应用所选资料' }}
          </button>
        </div>
      </div>
    </template>
  </GameDialog>
</template>

<script setup lang="ts">
import { reactive, toRefs, watch } from 'vue'
import { searchGameMetadata } from '../../api/games'
import type { MetadataDialogState } from '../../stores/games'
import { usePreferencesStore } from '../../stores/preferences'
import type { Game, MetadataCandidate } from '../../types/game'
import { getTagDisplayName, getTagOriginalName } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameDialog from './GameDialog.vue'

const props = defineProps<{
  open: boolean
  background: boolean
  session: MetadataDialogState
  game: Game | null
  gameRevision: number
  applying: boolean
  readOnly: boolean
  applyError: string
  importMode?: boolean
  importProgress?: string
  initialQuery?: string
  initialCandidates?: MetadataCandidate[]
  initialWarnings?: string[]
}>()
const preferences = usePreferencesStore()

const emit = defineEmits<{
  (event: 'close' | 'minimize'): void
  (event: 'apply', candidate: MetadataCandidate, expectedRevision: number): void
  (event: 'search', id: string): void
}>()

const session = props.session
const { query, source, candidates, selected, searching, searched, error, warnings } = toRefs(session)
const brokenImages = reactive(new Set<string>())

function clearResults() {
  session.generation += 1
  searching.value = false
  selected.value = null
  candidates.value = []
  warnings.value = []
  searched.value = false
  error.value = ''
  brokenImages.clear()
}

watch([query, source], clearResults, { flush: 'sync' })

watch([() => props.open, () => props.game?.id, () => props.gameRevision, () => props.applying], () => {
  const id = props.open ? props.game?.id : ''
  if (!id) {
    clearResults()
    session.gameId = ''
    session.minimized = false
    return
  }
  if (session.gameId === id) {
    if (!props.applying && session.expectedRevision !== props.gameRevision) {
      clearResults()
      error.value = '游戏资料已发生变化，请重新搜索。'
    }
    return
  }
  clearResults()
  session.gameId = id
  session.expectedRevision = props.gameRevision
  query.value = props.initialQuery || props.game?.originalTitle || props.game?.title || ''
  source.value = 'all'
  candidates.value = props.initialCandidates ? [...props.initialCandidates] : []
  warnings.value = props.initialWarnings ? [...props.initialWarnings] : []
  searched.value = !!props.initialCandidates
}, { immediate: true })

async function search() {
  if (props.applying || searching.value || !query.value.trim() || !props.game) return
  const id = props.game.id
  session.expectedRevision = props.gameRevision
  emit('search', id)
  searching.value = true
  searched.value = true
  error.value = ''
  selected.value = null
  candidates.value = []
  warnings.value = []
  const generation = ++session.generation
  try {
    const result = await searchGameMetadata(query.value.trim(), source.value, id)
    if (generation === session.generation && session.gameId === id) {
      candidates.value = result.candidates
      warnings.value = result.warnings
    }
  } catch (cause) {
    if (generation === session.generation) error.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    if (generation === session.generation) searching.value = false
  }
}

function apply() {
  if (selected.value && !props.applying && !props.readOnly && session.expectedRevision === props.gameRevision) {
    emit('apply', selected.value, session.expectedRevision)
  }
}

function markBroken(url: string) { brokenImages.add(url) }
</script>
