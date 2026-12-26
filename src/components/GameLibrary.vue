<template>
  <div class="gl-library">
    <GameBackdrop
      v-if="selectedGame"
      class="gl-ambient-backdrop"
      :path="selectedGame.backgroundPath ?? ''"
      :fallback-path="selectedGame.coverPath ?? ''"
      :title="selectedGame.title"
    />

    <div class="page-heading gl-page-heading">
      <div class="gl-page-title-block">
        <h1>Galgame 游戏仓库</h1>
        <p>收藏喜欢的故事，记录每一段游玩时光。</p>
      </div>
      <div class="gl-page-actions">
        <n-button :loading="busy === 'refresh'" :disabled="!!busy" @click="refreshLibrary()"><template #icon><AppIcon name="refresh" :size="16" /></template>刷新游戏库</n-button>
        <n-dropdown trigger="click" :options="importOptions" @select="handleLibraryAction">
          <n-button type="primary" :loading="busy === 'files' || busy === 'folder'" :disabled="importBlocked"><template #icon><AppIcon name="plus" :size="16" /></template>添加游戏<AppIcon name="chevronDown" :size="12" /></n-button>
        </n-dropdown>
        <n-dropdown trigger="click" :options="backupOptions" @select="handleLibraryAction">
          <button type="button" class="gl-icon-button gl-library-more" aria-label="更多游戏库操作" title="备份与恢复" :disabled="libraryActionsBlocked"><AppIcon name="more" :size="18" /></button>
        </n-dropdown>
      </div>
    </div>

    <div class="gl-stats-row" aria-label="游戏概览">
      <div class="gl-stat-card">
        <span class="gl-stat-icon"><AppIcon name="game" :size="20" /></span>
        <div class="gl-stat-copy">
          <div class="gl-stat-label">游戏总数</div>
          <div class="gl-stat-value">{{ store.games.length }}<small>部作品</small></div>
        </div>
        <span class="gl-stat-meta">{{ favoriteCount }} 部收藏</span>
      </div>
      <div class="gl-stat-card">
        <span class="gl-stat-icon gl-stat-icon-green"><AppIcon name="check" :size="20" /></span>
        <div class="gl-stat-copy">
          <div class="gl-stat-label">已通关</div>
          <div class="gl-stat-value">{{ finishedCount }}<small>部作品</small></div>
        </div>
        <span class="gl-stat-meta">{{ playingCount }} 部游玩中</span>
      </div>
      <div class="gl-stat-card">
        <span class="gl-stat-icon gl-stat-icon-amber"><AppIcon name="clock" :size="20" /></span>
        <div class="gl-stat-copy">
          <div class="gl-stat-label">累计游玩</div>
          <div class="gl-stat-value">{{ Math.floor(store.totalPlaySeconds / 3600) }}<small>小时</small></div>
        </div>
        <span class="gl-stat-meta">{{ Math.floor(store.totalPlaySeconds / 60) % 60 }} 分钟 · {{ store.sessions.length }} 次记录</span>
      </div>
    </div>

    <GameToolbar
      :view="store.view"
      :keyword="store.keyword"
      :status-filter="store.statusFilter"
      :favorite-only="store.favoriteOnly"
      :active-tag="activeTag"
      :tags="tagOptions"
      :count="visibleGames.length"
      :layout="preferences.gameView"
      @update:view="store.view = $event"
      @update:status-filter="store.statusFilter = $event"
      @update:favorite-only="store.favoriteOnly = $event"
      @update:active-tag="activeTag = $event"
      @update:layout="preferences.gameView = $event"
      @clear-filters="clearFilters"
    />

    <div class="gl-library-body">
      <div v-if="metadataTarget && metadata.minimized" class="gl-import-notice gl-metadata-task" role="status" aria-live="polite">
        <span v-if="metadata.searching || metadataApplying" class="gl-spinner gl-spinner--small"></span>
        <AppIcon v-else name="sparkles" :size="17" />
        <div><strong>{{ metadataTarget.title }} · {{ metadataApplying ? '正在更新资料' : metadata.searching ? '正在搜索资料' : '资料匹配等待确认' }}</strong>
          <p v-if="metadataApplyError || metadata.error">{{ metadataApplyError || metadata.error }}</p>
        </div>
        <button type="button" class="gl-text-button" @click="metadata.minimized = false">查看匹配进度</button>
      </div>
      <div v-if="store.importMetadataSummary" class="gl-import-notice" :class="{ 'has-warnings': store.importMetadataSummary.incomplete > 0 }" role="status" aria-live="polite">
        <span v-if="store.importMetadataJob && !readOnly && store.importMetadataJob.status !== 'choosing'" class="gl-spinner gl-spinner--small"></span>
        <AppIcon v-else :name="store.importMetadataJob ? 'sparkles' : 'check'" :size="17" />
        <div><strong>{{ importStatus }}</strong><p>{{ importSummary }}</p></div>
        <button v-if="!store.importMetadataJob" type="button" class="gl-icon-button" aria-label="关闭导入结果" @click="store.dismissImportMetadataSummary()"><AppIcon name="x" :size="15" /></button>
      </div>
      <div v-if="store.error || readOnly" class="gl-library-notice" role="alert">
        <AppIcon name="alert" :size="16" />
        <span><strong>{{ store.readError ? '游戏库读取失败，已暂停写入' : readOnly ? '游戏库为只读' : '游戏库暂时无法更新' }}</strong>{{ store.readOnlyReason || store.error }}</span>
        <button type="button" class="gl-text-button" :disabled="!!busy" @click="refreshLibrary()">重新读取</button>
      </div>

      <div v-if="initializing" class="gl-library-loading" aria-live="polite">
        <span class="gl-spinner"></span>
        <strong>正在读取本地游戏库</strong>
        <p>封面与游玩记录仍保存在本机。</p>
      </div>

      <div v-else-if="!store.games.length && readOnly" class="gl-library-loading">
        <AppIcon name="alert" :size="25" />
        <strong>{{ store.readError ? '暂时无法显示游戏库' : '只读游戏库中没有可显示的作品' }}</strong>
        <p>原有数据会保留在本机。</p>
      </div>

      <GameEmptyState
        v-else-if="!store.games.length"
        :can-load-demo="canLoadDemo"
        :busy="busy"
        @import-files="importFiles"
        @import-folder="importFolder"
        @load-demo="loadDemo"
      />

      <div v-else-if="!visibleGames.length" class="gl-filter-empty gl-filter-empty--stage">
        <span class="gl-empty-icon"><AppIcon name="search" :size="25" /></span>
        <h2>筛选后没有留下作品</h2>
        <p>当前搜索与筛选条件没有匹配的游戏。</p>
        <button type="button" class="gl-secondary-button" @click="clearFilters()">清除筛选</button>
      </div>

      <template v-else-if="store.view === 'stage' && selectedGame">
        <div class="gl-stage-layout">
          <GameStage
            :game="selectedGame"
            :read-only="readOnly"
            :active="store.activeGameIds.includes(selectedGame.id)"
            :launching="launchingId === selectedGame.id"
            :favorite-busy="favoriteBusyIds.includes(selectedGame.id)"
            @launch="launchGame(selectedGame.id)"
            @details="openDetailsDrawer()"
            @edit="openEditSelected"
            @favorite="setFavorite(selectedGame.id, $event)"
          />
          <GameCoverRail :games="visibleGames" :selected-id="store.selectedId ?? ''" :active-ids="store.activeGameIds" @select="store.select" />
        </div>
      </template>

      <GameCollection
        v-else-if="store.view === 'collection'"
        :read-only="readOnly"
        :games="visibleGames"
        :selected-id="store.selectedId ?? ''"
        :active-ids="store.activeGameIds"
        :favorite-busy-ids="favoriteBusyIds"
        :layout="preferences.gameView"
        :launching-id="launchingId"
        @select="store.select"
        @favorite="setFavorite"
        @open-stage="openStage"
        @details="openDetailsDrawer"
        @launch="launchGame"
      />

      <GameCalendar
        v-else-if="store.view === 'calendar'"
        :read-only="readOnly"
        :sessions="calendarSessions"
        :games="visibleGames"
        :deleting-session-id="deletingRecordId"
        @add-record="openRecordDialog"
        @delete-record="removeRecord"
        @select-game="openStage"
      />
    </div>

    <GameDetailsDrawer
      :open="detailsOpen"
      :read-only="readOnly"
      :metadata-blocked="metadataBlocked"
      :game="dialogGame"
      :image-busy="imageBusy"
      :reveal-busy="revealBusyId === dialogGame?.id"
      @close="detailsOpen = false"
      @edit="openEditDialog"
      @metadata="openMetadataDialog"
      @image="dialogGame && setImage(dialogGame.id, $event)"
      @reveal="dialogGame && revealSelected(dialogGame.id)"
    />

    <GameEditDialog
      :open="editOpen"
      :read-only="readOnly"
      :metadata-blocked="metadataBlocked"
      :game="dialogGame"
      :saving="busy === 'edit'"
      :removing="busy === 'remove'"
      :error="store.readOnlyReason || editError"
      @close="closeEditDialog"
      @save="saveDetails"
      @remove="removeSelected"
      @metadata="openMetadataDialog"
    />

    <GameMetadataDialog
      :open="!!metadataTarget"
      :background="metadata.minimized || editOpen || detailsOpen || recordOpen"
      :session="metadata"
      :read-only="readOnly"
      :game="metadataTarget"
      :game-revision="metadataTarget ? store.snapshot.gameRevisions[metadataTarget.id] : 0"
      :applying="metadataApplying"
      :apply-error="metadataApplyError"
      :import-mode="!!importChoice"
      :import-progress="importChoice ? importQueueProgress : ''"
      :initial-query="importChoice?.query"
      :initial-candidates="importChoice?.candidates"
      :initial-warnings="importChoice?.warnings"
      @close="closeMetadataDialog"
      @minimize="metadata.minimized = true"
      @apply="applyMetadata"
      @search="beginMetadataSearch"
    />

    <GameRecordDialog
      :open="recordOpen"
      :read-only="readOnly"
      :games="store.games"
      :initial-game-id="recordGameId"
      :initial-date="recordDate"
      :saving="busy === 'record'"
      :error="store.readOnlyReason || recordError"
      @close="closeRecordDialog"
      @save="saveRecord"
    />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { useMessage, type DropdownOption } from 'naive-ui'
import type { GamePatch, MetadataCandidate, PlaySession } from '../types/game'
import { useGameStore } from '../stores/games'
import { usePreferencesStore } from '../stores/preferences'
import { revealGame } from '../api/games'
import { isTauri } from '../api/tools'
import { getTagDisplayName, getTagOriginalName } from '../utils/game-library'
import AppIcon from './AppIcon.vue'
import GameBackdrop from './games/GameBackdrop.vue'
import GameCalendar from './games/GameCalendar.vue'
import GameCollection from './games/GameCollection.vue'
import GameCoverRail from './games/GameCoverRail.vue'
import GameDetailsDrawer from './games/GameDetailsDrawer.vue'
import GameEditDialog from './games/GameEditDialog.vue'
import GameEmptyState from './games/GameEmptyState.vue'
import GameMetadataDialog from './games/GameMetadataDialog.vue'
import GameRecordDialog from './games/GameRecordDialog.vue'
import GameStage from './games/GameStage.vue'
import GameToolbar from './games/GameToolbar.vue'
import '../styles/games.css'

type BusyAction = '' | 'refresh' | 'files' | 'folder' | 'export' | 'restore' | 'demo' | 'edit' | 'remove' | 'record' | 'delete-record'
type DemoCapableStore = { loadDemo?: () => void | Promise<void> }

const store = useGameStore()
const preferences = usePreferencesStore()
const message = useMessage()
const busy = ref<BusyAction>('')
const initializing = ref(true)
const activeTag = computed({ get: () => store.tagFilter, set: (value: string) => { store.tagFilter = value } })
const selectedGameId = ref('')
const launchingId = ref('')
const imageBusy = ref<'' | 'cover' | 'background'>('')
const deletingRecordId = ref('')
const favoriteBusyIds = ref<string[]>([])
const revealBusyId = ref('')
const editOpen = ref(false)
const detailsOpen = ref(false)
const editError = ref('')
const metadata = store.metadataDialog
const recordOpen = ref(false)
const recordError = ref('')
const recordGameId = ref('')
const recordDate = ref('')
let pollTimer: number | null = null
let mounted = true

const canLoadDemo = !isTauri() && typeof (store as typeof store & DemoCapableStore).loadDemo === 'function'
const readOnly = computed(() => !!store.readOnlyReason)
const libraryActionsBlocked = computed(() => initializing.value || readOnly.value || !!busy.value || !!store.importMetadataJob)
const importBlocked = computed(() => libraryActionsBlocked.value || !!metadata.manualGameId)
const metadataBlocked = computed(() => store.readOnlyReason || (store.importMetadataJob
  ? '请等待批量资料匹配完成，再重新匹配。'
  : metadata.manualGameId ? '已有匹配任务，请在游戏库中查看匹配进度。' : busy.value ? '请等待当前操作完成。' : ''))
const selectedGame = computed(() => store.selectedGame ?? null)
const dialogGame = computed(() => selectedGameId.value ? store.games.find(game => game.id === selectedGameId.value) ?? null : selectedGame.value)
const importChoice = computed(() => store.importMetadataJob?.needsChoice ? store.importMetadataJob : null)
const metadataTarget = computed(() => {
  const id = importChoice.value?.gameId || metadata.manualGameId
  return id ? store.games.find(game => game.id === id) ?? null : null
})
const metadataApplying = computed(() => metadata.applying || importChoice.value?.status === 'applying')
const metadataApplyError = computed(() => store.readOnlyReason || importChoice.value?.error || metadata.applyError)
const importQueueProgress = computed(() => {
  const summary = store.importMetadataSummary
  return summary ? `资料匹配 ${summary.matched + summary.skipped + 1} / ${summary.total} · 多条结果由你选择` : ''
})
const importStatus = computed(() => {
  const job = store.importMetadataJob
  if (!job) return store.importMetadataSummary?.incomplete ? '导入处理完成，部分资料需重试' : '导入处理完成'
  if (readOnly.value) return '游戏库暂时只读，资料匹配已暂停'
  const title = store.games.find(game => game.id === job.gameId)?.title ?? '游戏'
  if (job.status === 'applying') return `正在更新“${title}”的封面与中文资料`
  if (job.status === 'choosing') return `“${title}”等待确认资料`
  return `正在获取“${title}”的游戏资料`
})
const importSummary = computed(() => {
  const summary = store.importMetadataSummary
  if (!summary) return ''
  const remaining = store.importMetadataJobs.length
  return `已导入 ${summary.total} 部游戏 · 已更新 ${summary.matched} 部资料 · 已跳过 ${summary.skipped} 部${remaining ? ` · 待处理 ${remaining} 部` : ''}${summary.incomplete ? ` · ${summary.incomplete} 部资料需重试，可查看详情中的提示` : ''}`
})
const visibleGames = computed(() => {
  if (!activeTag.value) return store.filteredGames
  return store.filteredGames.filter(game => game.tags.some(tag => getTagOriginalName(tag) === activeTag.value))
})
const favoriteCount = computed(() => store.games.filter(game => game.favorite).length)
const finishedCount = computed(() => store.games.filter(game => game.status === 'finished').length)
const playingCount = computed(() => store.games.filter(game => game.status === 'playing').length)
const importOptions = computed<DropdownOption[]>(() => [
  { key: 'files', label: '导入可执行文件', disabled: importBlocked.value },
  { key: 'folder', label: '导入游戏文件夹', disabled: importBlocked.value },
])
const backupOptions = computed<DropdownOption[]>(() => [
  { key: 'export', label: '导出游戏库备份', disabled: libraryActionsBlocked.value },
  { key: 'restore', label: '从备份恢复', disabled: libraryActionsBlocked.value },
])
const visibleGameIds = computed(() => new Set(visibleGames.value.map(game => game.id)))
const calendarSessions = computed(() => store.sessions.filter(session => visibleGameIds.value.has(session.gameId)))
const tagOptions = computed(() => {
  const tags = new Map<string, { name: string; display: string }>()
  for (const game of store.games) {
    for (const tag of game.tags) {
      const key = getTagOriginalName(tag)
      if (!tags.has(key)) {
        tags.set(key, {
          name: key,
          display: getTagDisplayName(tag, preferences.gameTagTranslation)
        })
      }
    }
  }
  return Array.from(tags.values()).sort((a, b) => a.display.localeCompare(b.display, 'zh-CN'))
})

watch(visibleGames, games => {
  if (!games.length) return
  if (!store.selectedId || !games.some(game => game.id === store.selectedId)) store.select(games[0].id)
}, { immediate: true })

watch(() => store.games, games => {
  if (activeTag.value && !tagOptions.value.some(tag => tag.name === activeTag.value)) activeTag.value = ''
  if (!games.length) store.select('')
  else if (!games.some(game => game.id === store.selectedId)) store.select(games[0].id)
}, { immediate: true })

onMounted(async () => {
  await refreshLibrary(false)
  if (!mounted) return
  initializing.value = false
  pollTimer = window.setInterval(() => {
    if (mounted && !store.loading) {
      void store.refresh().then(ok => {
        if (!ok && !store.games.length) initializing.value = false
      })
    }
  }, 10_000)
})

onUnmounted(() => {
  mounted = false
  if (pollTimer !== null) window.clearInterval(pollTimer)
  store.cancelRefresh()
})

async function refreshLibrary(notify = true) {
  if (busy.value) return
  busy.value = 'refresh'
  try {
    const ok = await store.refresh()
    reconcileSelection()
    if (!ok) {
      if (notify) message.error(store.error || '游戏库刷新失败')
      return
    }
    if (notify && readOnly.value) message.warning(store.readOnlyReason)
    else if (notify) message.success(`游戏库已刷新，共 ${store.games.length} 部作品`)
  } catch (cause) {
    if (notify) message.error(errorText(cause))
  } finally {
    busy.value = ''
  }
}

async function importFiles() {
  await importGames('files')
}

async function importFolder() {
  await importGames('folder')
}

async function importGames(kind: 'files' | 'folder') {
  if (importBlocked.value) return
  const before = store.games.length
  busy.value = kind
  try {
    const imported = kind === 'files' ? await store.importFiles() : await store.importFolder()
    if (!imported) {
      message.info('已取消导入')
      return
    }
    reconcileSelection()
    const added = Math.max(0, store.games.length - before)
    if (added) message.success(`已导入 ${added} 部游戏，正在自动获取资料`)
    else message.info('没有新增游戏')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    busy.value = ''
  }
}

async function loadDemo() {
  const demoStore = store as typeof store & DemoCapableStore
  if (!demoStore.loadDemo || busy.value) return
  busy.value = 'demo'
  try {
    await demoStore.loadDemo()
    reconcileSelection()
    message.info('已载入演示资料，仅用于预览界面')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    busy.value = ''
  }
}

async function launchGame(id: string) {
  if (launchingId.value || store.activeGameIds.includes(id)) return
  launchingId.value = id
  try {
    await store.launch(id)
    message.success('游戏已启动，本次时长将在后台记录')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    launchingId.value = ''
  }
}

async function setFavorite(id: string, favorite: boolean) {
  if (favoriteBusyIds.value.includes(id)) return
  favoriteBusyIds.value = [...favoriteBusyIds.value, id]
  try {
    await store.patch(id, { favorite })
    message.success(favorite ? '已加入收藏' : '已取消收藏')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    favoriteBusyIds.value = favoriteBusyIds.value.filter(gameId => gameId !== id)
  }
}

async function setImage(id: string, kind: 'cover' | 'background') {
  if (imageBusy.value) return
  const before = store.games.find(game => game.id === id)
  const previousPath = kind === 'cover' ? before?.coverPath : before?.backgroundPath
  imageBusy.value = kind
  try {
    await store.setImage(id, kind)
    const after = store.games.find(game => game.id === id)
    const nextPath = kind === 'cover' ? after?.coverPath : after?.backgroundPath
    if (nextPath && nextPath !== previousPath) message.success(kind === 'cover' ? '封面已更新' : '背景已更新')
    else message.info('未更换图片')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    imageBusy.value = ''
  }
}

async function revealSelected(id: string) {
  if (revealBusyId.value) return
  revealBusyId.value = id
  try {
    await revealGame(id)
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    revealBusyId.value = ''
  }
}

function openDetailsDrawer(id?: string) {
  if (id) store.select(id)
  if (!selectedGame.value) return
  selectedGameId.value = selectedGame.value.id
  detailsOpen.value = true
}

function openEditSelected() {
  if (!selectedGame.value) return
  selectedGameId.value = selectedGame.value.id
  openEditDialog()
}

function handleLibraryAction(key: string | number) {
  if (key === 'files') void importFiles()
  else if (key === 'folder') void importFolder()
  else if (key === 'export') void exportBackup()
  else if (key === 'restore') void restoreBackup()
}

function openEditDialog() {
  if (!dialogGame.value) return
  selectedGameId.value = dialogGame.value.id
  detailsOpen.value = false
  editError.value = ''
  editOpen.value = true
}

function closeEditDialog() {
  if (busy.value === 'edit' || busy.value === 'remove') return
  editOpen.value = false
  editError.value = ''
}

async function saveDetails(patch: GamePatch) {
  const id = selectedGameId.value
  if (!id || busy.value) return
  busy.value = 'edit'
  editError.value = ''
  try {
    await store.patch(id, patch)
    editOpen.value = false
    message.success('游戏资料已保存')
  } catch (cause) {
    editError.value = errorText(cause)
  } finally {
    busy.value = ''
  }
}

async function removeSelected() {
  const game = dialogGame.value
  if (!game) return
  if (!window.confirm(`从游戏库移除“${game.title}”？\n\n只会移除收藏资料，不会删除游戏文件。正在运行的游戏不能移除。`)) return
  if (busy.value) return
  busy.value = 'remove'
  editError.value = ''
  try {
    await store.remove(game.id)
    editOpen.value = false
    message.success('已从游戏库移除，游戏文件未改动')
  } catch (cause) {
    editError.value = errorText(cause)
  } finally {
    busy.value = ''
  }
}

function openMetadataDialog() {
  if (!dialogGame.value || metadataBlocked.value) return
  metadata.manualGameId = dialogGame.value.id
  detailsOpen.value = false
  editOpen.value = false
  metadata.applyError = ''
  metadata.minimized = false
}

function closeMetadataDialog() {
  if (metadataApplying.value) return
  if (importChoice.value) store.skipImportMetadata()
  store.resetMetadataDialog()
}

function beginMetadataSearch(id: string) {
  metadata.applyError = ''
  store.beginMetadataSearch(id)
}

async function applyMetadata(candidate: MetadataCandidate, expectedRevision: number) {
  const id = metadataTarget.value?.id
  if (!id || metadataApplying.value || readOnly.value) return
  if (importChoice.value) {
    if (!await store.applyImportMetadata(candidate, expectedRevision)) return
  } else {
    const generation = metadata.generation
    metadata.applying = true
    metadata.applyError = ''
    try {
      await store.match(id, candidate, expectedRevision)
      if (metadata.manualGameId !== id || metadata.generation !== generation) return
    } catch (cause) {
      if (metadata.generation === generation) metadata.applyError = errorText(cause)
      return
    } finally {
      if (metadata.generation === generation) metadata.applying = false
    }
    store.resetMetadataDialog()
  }
  const warnings = store.games.find(game => game.id === id)?.metadataWarnings
  if (mounted) {
    if (warnings?.length) message.warning('资料已更新，部分图片或中文转换未完成，可在详情中查看')
    else message.success('已更新名称、封面与中文资料')
  }
}

function openRecordDialog(date: string) {
  recordGameId.value = store.selectedId || store.games[0]?.id || ''
  recordDate.value = date
  recordError.value = ''
  recordOpen.value = true
}

function closeRecordDialog() {
  if (busy.value === 'record') return
  recordOpen.value = false
  recordError.value = ''
}

async function saveRecord(payload: { gameId: string; startedAt: number; durationSeconds: number }) {
  if (busy.value) return
  busy.value = 'record'
  recordError.value = ''
  try {
    await store.addRecord(payload.gameId, payload.startedAt, payload.durationSeconds)
    recordOpen.value = false
    message.success('游玩记录已添加')
  } catch (cause) {
    recordError.value = errorText(cause)
  } finally {
    busy.value = ''
  }
}

async function removeRecord(session: PlaySession) {
  if (busy.value) return
  const title = store.games.find(game => game.id === session.gameId)?.title ?? '这部游戏'
  if (!window.confirm(`删除“${title}”的这条游玩记录？\n\n作品总时长会重新计算。`)) return
  busy.value = 'delete-record'
  deletingRecordId.value = session.id
  try {
    await store.deleteRecord(session.id)
    message.success('游玩记录已删除')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    deletingRecordId.value = ''
    busy.value = ''
  }
}

async function exportBackup() {
  if (libraryActionsBlocked.value) return
  busy.value = 'export'
  try {
    const exported = await store.exportBackup()
    if (exported) message.success('游戏库备份已导出')
    else message.info('已取消备份')
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    busy.value = ''
  }
}

async function restoreBackup() {
  if (libraryActionsBlocked.value) return
  if (!window.confirm('从备份恢复会替换当前游戏库资料。\n\n备份损坏时当前资料会保持不变。继续选择备份吗？')) return
  busy.value = 'restore'
  try {
    const restored = await store.restoreBackup()
    if (restored) {
      reconcileSelection()
      message.success('游戏库已从备份恢复')
    } else {
      message.info('已取消恢复')
    }
  } catch (cause) {
    message.error(errorText(cause))
  } finally {
    busy.value = ''
  }
}

function openStage(id: string) {
  clearFilters(true)
  store.select(id)
  store.view = 'stage'
}

function clearFilters(resetKeyword = true) {
  if (resetKeyword) store.keyword = ''
  store.statusFilter = 'all'
  store.favoriteOnly = false
  activeTag.value = ''
}

function reconcileSelection() {
  if (!store.games.length) {
    if (store.selectedId) store.select('')
    return
  }
  const candidates = visibleGames.value.length ? visibleGames.value : store.games
  if (!store.selectedId || !store.games.some(game => game.id === store.selectedId)) store.select(candidates[0].id)
}

function errorText(cause: unknown) {
  return cause instanceof Error ? cause.message : String(cause)
}
</script>
