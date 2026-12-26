import { computed, reactive, ref } from 'vue'
import { defineStore } from 'pinia'
import {
  addPlayRecord,
  applyGameMetadata,
  assertGamePatch,
  cloneLibrarySnapshot,
  createDemoLibrary,
  deletePlayRecord,
  exportGameLibrary,
  getGameLibrary,
  importGameLibrary,
  importGames,
  launchGame,
  pickGameFiles,
  pickGameFolder,
  pickGameImage,
  removeGame,
  saveBrowserLibrary,
  searchImportGameMetadata,
  updateGame
} from '../api/games'
import { isTauri } from '../api/tools'
import { translateTag } from '../utils/game-library'
import type {
  GamePatch,
  GameStatus,
  ImportMetadataJob,
  LibrarySnapshot,
  MetadataCandidate
} from '../types/game'

const EMPTY_LIBRARY: LibrarySnapshot = {
  version: 1,
  revision: 0,
  gameRevisions: {},
  games: [],
  sessions: [],
  activeGameIds: [],
  dataDir: ''
}

const STALE_METADATA = '游戏资料已发生变化，请重新搜索。'

// Keep the draft alive while the user launches a different game or leaves the library.
export interface MetadataDialogState {
  manualGameId: string
  gameId: string
  expectedRevision: number
  generation: number
  minimized: boolean
  applying: boolean
  applyError: string
  query: string
  source: 'all' | 'bangumi' | 'vndb'
  candidates: MetadataCandidate[]
  selected: MetadataCandidate | null
  searching: boolean
  searched: boolean
  error: string
  warnings: string[]
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

export const useGameStore = defineStore('games', () => {
  const snapshot = ref<LibrarySnapshot>(cloneLibrarySnapshot(EMPTY_LIBRARY))
  const loading = ref(false)
  const readError = ref('')
  const actionError = ref('')
  const error = computed(() => readError.value || actionError.value)
  const readOnlyReason = computed(() => readError.value || snapshot.value.readOnlyReason || '')
  const keyword = ref('')
  const selectedId = ref('')
  const view = ref<'stage' | 'collection' | 'calendar'>('collection')
  const favoriteOnly = ref(false)
  const statusFilter = ref<'all' | GameStatus>('all')
  const tagFilter = ref('')
  // Kept in the store so imports and pending choices survive page navigation.
  const importMetadataJobs = ref<ImportMetadataJob[]>([])
  const importMetadataJob = computed(() => importMetadataJobs.value[0] ?? null)
  const importMetadataSummary = ref<{ total: number; matched: number; skipped: number; incomplete: number } | null>(null)
  const metadataDialog = reactive<MetadataDialogState>({
    manualGameId: '', gameId: '', expectedRevision: 0, generation: 0, minimized: false,
    applying: false, applyError: '', query: '', source: 'all', candidates: [], selected: null,
    searching: false, searched: false, error: '', warnings: []
  })

  let refreshPromise: Promise<boolean> | null = null
  let refreshRequestId = 0
  let refreshGeneration = 0
  let writeQueue: Promise<void> = Promise.resolve()
  const metadataRequests = new Map<string, symbol>()

  const games = computed(() => snapshot.value.games)
  const sessions = computed(() => snapshot.value.sessions)
  const activeGameIds = computed(() => snapshot.value.activeGameIds)
  const dataDir = computed(() => snapshot.value.dataDir)

  const selectedGame = computed(
    () => games.value.find(game => game.id === selectedId.value) ?? null
  )

  // Rebuild searchable text when game data changes, not on every keystroke.
  const searchIndex = computed(() => games.value.map(game => ({
    game,
    text: [
        game.title,
        game.originalTitle,
        game.developer,
        game.description,
        ...game.tags.flatMap(tag => [
          tag.name,
          tag.original ?? '',
          translateTag(tag.name),
          translateTag(tag.original ?? '')
        ])
      ].join('\n').toLocaleLowerCase()
  })))

  const filteredGames = computed(() => {
    const query = keyword.value.trim().toLocaleLowerCase()
    const accepts = (game: typeof games.value[number]) =>
      (!favoriteOnly.value || game.favorite) && (statusFilter.value === 'all' || game.status === statusFilter.value)
    if (!query) return games.value.filter(accepts)
    return searchIndex.value.filter(({ game, text }) => accepts(game) && text.includes(query)).map(({ game }) => game)
  })

  const totalPlaySeconds = computed(
    () => games.value.reduce((total, game) => total + game.totalPlaySeconds, 0)
  )

  function setError(value: unknown): void {
    actionError.value = errorMessage(value)
  }

  function clearError(): void {
    actionError.value = ''
  }

  function requireWritableLibrary(): void {
    if (readOnlyReason.value) throw new Error(readOnlyReason.value)
  }

  function resumeAfterRead(): void {
    readError.value = ''
    if (importMetadataJob.value?.status === 'queued') void processImportMetadata()
  }

  function installSnapshot(value: LibrarySnapshot): boolean {
    // Every successful write returns the complete state at its commit. Only
    // the highest revision can include all writes that have already arrived.
    if (value.revision < snapshot.value.revision) return false
    if (value.revision > 0 && value.revision === snapshot.value.revision) return true
    const clean = cloneLibrarySnapshot(value)
    snapshot.value = clean
    refreshGeneration += 1
    const exists = (id: string) => Number.isSafeInteger(clean.gameRevisions[id])
    if (selectedId.value && !exists(selectedId.value)) selectedId.value = ''
    if (metadataDialog.gameId && !exists(metadataDialog.gameId)) resetMetadataDialog()
    // An editor or a refresh can remove the target while the search is still in flight.
    if (importMetadataJobs.value.length) {
      const remaining = importMetadataJobs.value.filter(job => exists(job.gameId))
      const skipped = importMetadataJobs.value.length - remaining.length
      if (skipped) {
        importMetadataJobs.value = remaining
        if (importMetadataSummary.value) importMetadataSummary.value.skipped += skipped
      }
      const job = importMetadataJob.value
      if (job && job.status !== 'applying' && job.expectedRevision !== clean.gameRevisions[job.gameId]) {
        requireNewSearch(job)
      }
    }
    resumeAfterRead()
    return true
  }

  /** Accept a trusted snapshot from another successful library operation. */
  function ingest(value: LibrarySnapshot): void {
    if (installSnapshot(value)) {
      resumeAfterRead()
      clearError()
    }
  }

  /** An unchanged poll carries no data. It can still recover from a read failure. */
  function refresh(): Promise<boolean> {
    if (refreshPromise) return refreshPromise

    const requestGeneration = refreshGeneration
    const sinceRevision = snapshot.value.revision || undefined
    const requestId = ++refreshRequestId
    loading.value = true

    const request = (async (): Promise<boolean> => {
      try {
        const next = await getGameLibrary(sinceRevision)
        if (requestId !== refreshRequestId) return true
        const superseded = requestGeneration !== refreshGeneration
        if (superseded && (!next || next.revision <= snapshot.value.revision || !sinceRevision)) return true
        if (next === null && !sinceRevision) throw new Error('首次读取游戏库没有返回完整资料。')
        if (next && !installSnapshot(next)) throw new Error('游戏库修订号已回退，请重新打开游戏库。')
        resumeAfterRead()
        clearError()
        return true
      } catch (cause) {
        const isCurrent = requestId === refreshRequestId && requestGeneration === refreshGeneration
        if (isCurrent) readError.value = errorMessage(cause) || '无法读取游戏库，请重试。'
        return false
      } finally {
        if (refreshRequestId === requestId) {
          loading.value = false
          refreshPromise = null
        }
      }
    })()

    refreshPromise = request
    return request
  }

  /** Invalidate an in-flight poll, for example when the calendar view unmounts. */
  function cancelRefresh(): void {
    refreshRequestId += 1
    refreshPromise = null
    loading.value = false
  }

  function select(id: string): void {
    selectedId.value =
      id !== '' && games.value.some(game => game.id === id) ? id : ''
  }

  function runMutation<T>(
    action: () => Promise<T>,
    apply: (result: T) => void
  ): Promise<T> {
    requireWritableLibrary()
    refreshGeneration += 1

    const operation = writeQueue.then(() => {
      requireWritableLibrary()
      return action()
    })
    writeQueue = operation.then(
      () => undefined,
      () => undefined
    )

    return operation.then(
      result => {
        try {
          apply(result)
          clearError()
          return result
        } catch (cause) {
          setError(cause)
          throw cause
        }
      },
      cause => {
        setError(cause)
        throw cause
      }
    )
  }

  function applyMutationSnapshot(next: LibrarySnapshot): void {
    installSnapshot(next)
  }

  async function importFiles(): Promise<boolean> {
    try {
      requireWritableLibrary()
      const paths = await pickGameFiles()
      if (paths.length === 0) {
        clearError()
        return false
      }
      const result = await runMutation(
        () => importGames(paths, false),
        result => {
          applyMutationSnapshot(result.library)
          if (result.addedIds[0]) select(result.addedIds[0])
        }
      )
      enqueueImportMetadata(result.addedIds)
      return true
    } catch (cause) {
      setError(cause)
      throw cause
    }
  }

  async function importFolder(): Promise<boolean> {
    try {
      requireWritableLibrary()
      const folder = await pickGameFolder()
      if (folder === null) {
        clearError()
        return false
      }
      const result = await runMutation(
        () => importGames([folder], true),
        result => {
          applyMutationSnapshot(result.library)
          if (result.addedIds[0]) select(result.addedIds[0])
        }
      )
      enqueueImportMetadata(result.addedIds)
      return true
    } catch (cause) {
      setError(cause)
      throw cause
    }
  }

  async function patch(id: string, value: GamePatch): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    assertGamePatch(value)
    if (!Object.keys(value).length) return
    await runMutation(
      () => updateGame(id, value),
      applyMutationSnapshot
    )
  }

  async function remove(id: string): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    await runMutation(
      () => removeGame(id),
      applyMutationSnapshot
    )
  }

  function resetMetadataDialog(): void {
    metadataDialog.manualGameId = ''
    metadataDialog.gameId = ''
    metadataDialog.generation += 1
    metadataDialog.minimized = false
    metadataDialog.applying = false
    metadataDialog.applyError = ''
    metadataDialog.searching = false
    metadataDialog.selected = null
    metadataDialog.candidates = []
    metadataDialog.warnings = []
  }

  function beginMetadataSearch(id: string): void {
    metadataRequests.delete(id)
    const job = importMetadataJob.value
    if (job?.gameId === id && job.status === 'choosing') {
      job.expectedRevision = snapshot.value.gameRevisions[id]
      job.error = ''
    }
  }

  async function match(id: string, candidate: MetadataCandidate, expectedRevision: number): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    requireWritableLibrary()
    if (snapshot.value.gameRevisions[id] !== expectedRevision || !Number.isSafeInteger(expectedRevision)) {
      throw new Error(STALE_METADATA)
    }
    // The backend performs network and translation work before the short
    // commit. Neither that wait nor the response order should block launches.
    const request = Symbol()
    metadataRequests.set(id, request)
    try {
      const next = await applyGameMetadata(id, candidate, expectedRevision)
      installSnapshot(next)
      if (metadataRequests.get(id) !== request || !Number.isSafeInteger(next.gameRevisions[id]) ||
          snapshot.value.gameRevisions[id] !== next.gameRevisions[id]) {
        throw new Error(STALE_METADATA)
      }
    } finally {
      if (metadataRequests.get(id) === request) metadataRequests.delete(id)
    }
  }

  function enqueueImportMetadata(ids: string[]): void {
    if (!ids.length) return
    if (!importMetadataJobs.value.length || !importMetadataSummary.value) {
      importMetadataSummary.value = { total: 0, matched: 0, skipped: 0, incomplete: 0 }
    }
    const known = new Set(importMetadataJobs.value.map(job => job.gameId))
    for (const id of ids) {
      const game = games.value.find(game => game.id === id)
      if (!game || known.has(id)) continue
      known.add(id)
      importMetadataJobs.value.push({
        gameId: id, expectedRevision: snapshot.value.gameRevisions[id], query: game.title,
        candidates: [], warnings: [], status: 'queued', needsChoice: false, error: ''
      })
      importMetadataSummary.value!.total += 1
    }
    void processImportMetadata()
  }

  function requireNewSearch(job: ImportMetadataJob): void {
    job.status = 'choosing'
    job.needsChoice = true
    job.candidates = []
    job.warnings = []
    job.error = STALE_METADATA
  }

  function finishImportMetadata(job: ImportMetadataJob, matched: boolean): void {
    if (importMetadataJobs.value[0] !== job) return
    importMetadataJobs.value.shift()
    if (importMetadataSummary.value) {
      if (matched) {
        importMetadataSummary.value.matched += 1
        if (games.value.find(game => game.id === job.gameId)?.metadataWarnings?.length) {
          importMetadataSummary.value.incomplete += 1
        }
      }
      else importMetadataSummary.value.skipped += 1
    }
  }

  async function processImportMetadata(): Promise<void> {
    while (!readOnlyReason.value && importMetadataJob.value?.status === 'queued') {
      // Claim the current job synchronously. Removing it lets the next one start
      // immediately, even when the previous network request has not settled.
      const job = importMetadataJob.value
      if (job.expectedRevision !== snapshot.value.gameRevisions[job.gameId]) {
        requireNewSearch(job)
        return
      }
      beginMetadataSearch(job.gameId)
      job.status = 'searching'
      try {
        const result = await searchImportGameMetadata(job.gameId)
        if (importMetadataJob.value !== job || job.status !== 'searching') return
        job.query = result.query || job.query
        job.candidates = result.candidates
        job.warnings = result.warnings
        // A single hit is conclusive only if every source answered.
        if (readOnlyReason.value || result.candidates.length !== 1 || result.warnings.length) {
          job.status = 'choosing'
          job.needsChoice = true
          if (!result.candidates.length && !result.warnings.length) job.error = '未找到游戏资料，可以修改关键词继续搜索，或跳过本次匹配。'
          return
        }
        job.status = 'applying'
        await match(job.gameId, result.candidates[0], job.expectedRevision)
        finishImportMetadata(job, true)
      } catch (cause) {
        if (importMetadataJob.value !== job || job.needsChoice) return
        if (job.expectedRevision !== snapshot.value.gameRevisions[job.gameId]) {
          requireNewSearch(job)
          return
        }
        job.status = 'choosing'
        job.needsChoice = true
        job.error = errorMessage(cause) === readOnlyReason.value ? '' : errorMessage(cause)
        return
      }
    }
  }

  async function applyImportMetadata(candidate: MetadataCandidate, expectedRevision?: number): Promise<boolean> {
    const job = importMetadataJobs.value[0]
    if (!job || job.status !== 'choosing' || readOnlyReason.value) return false
    job.status = 'applying'
    job.error = ''
    try {
      await match(job.gameId, candidate, expectedRevision ?? job.expectedRevision)
      if (importMetadataJob.value !== job) return false
      finishImportMetadata(job, true)
      void processImportMetadata()
      return true
    } catch (cause) {
      if (importMetadataJob.value !== job) return false
      if ((expectedRevision ?? job.expectedRevision) !== snapshot.value.gameRevisions[job.gameId]) {
        requireNewSearch(job)
        return false
      }
      job.status = 'choosing'
      job.error = errorMessage(cause) === readOnlyReason.value ? '' : errorMessage(cause)
      return false
    }
  }

  function skipImportMetadata(): void {
    const job = importMetadataJobs.value[0]
    if (!job || job.status !== 'choosing') return
    finishImportMetadata(job, false)
    void processImportMetadata()
  }

  function dismissImportMetadataSummary(): void {
    if (!importMetadataJobs.value.length) importMetadataSummary.value = null
  }

  async function setImage(
    id: string,
    kind: 'cover' | 'background'
  ): Promise<boolean> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    if (kind !== 'cover' && kind !== 'background') {
      throw new Error('图片类型必须是 cover 或 background')
    }

    const result = await runMutation(
      () => pickGameImage(id, kind),
      picked => {
        if (picked !== null) applyMutationSnapshot(picked)
      }
    )
    return result !== null
  }

  async function launch(id: string): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    await runMutation(
      () => launchGame(id),
      applyMutationSnapshot
    )
  }

  async function addRecord(
    gameId: string,
    startedAt: number,
    durationSeconds: number
  ): Promise<void> {
    if (typeof gameId !== 'string' || gameId.trim() === '') {
      throw new Error('游戏 ID 不能为空')
    }
    if (!Number.isSafeInteger(startedAt) || startedAt < 0) {
      throw new Error('开始时间必须是 Unix 毫秒时间戳')
    }
    if (!Number.isSafeInteger(durationSeconds) || durationSeconds <= 0) {
      throw new Error('游玩时长必须是正整数秒数')
    }
    await runMutation(
      () => addPlayRecord(gameId, startedAt, durationSeconds),
      applyMutationSnapshot
    )
  }

  async function deleteRecord(id: string): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') {
      throw new Error('游玩记录 ID 不能为空')
    }
    await runMutation(
      () => deletePlayRecord(id),
      applyMutationSnapshot
    )
  }

  async function exportBackup(): Promise<boolean> {
    try {
      requireWritableLibrary()
      const exported = await exportGameLibrary()
      if (exported) clearError()
      return exported
    } catch (cause) {
      setError(cause)
      throw cause
    }
  }

  async function restoreBackup(): Promise<boolean> {
    const restored = await runMutation(
      importGameLibrary,
      next => {
        if (next === null) return
        metadataRequests.clear()
        resetMetadataDialog()
        importMetadataJobs.value = []
        importMetadataSummary.value = null
        applyMutationSnapshot(next)
      }
    )
    return restored !== null
  }

  /** Explicit preview data for the browser build. Nothing is loaded automatically. */
  async function loadDemo(): Promise<void> {
    try {
      if (isTauri()) throw new Error('演示游戏库仅用于浏览器预览')
      requireWritableLibrary()
      const demo = createDemoLibrary()
      if (!saveBrowserLibrary(demo, snapshot.value.revision)) throw new Error('浏览器游戏库保存失败。')
      const saved = await getGameLibrary()
      ingest(saved)
      select(saved.games[0]?.id ?? '')
    } catch (cause) {
      setError(cause)
      throw cause
    }
  }

  return {
    snapshot,
    games,
    sessions,
    activeGameIds,
    dataDir,
    loading,
    error,
    readError,
    readOnlyReason,
    keyword,
    selectedId,
    selectedGame,
    filteredGames,
    totalPlaySeconds,
    view,
    favoriteOnly,
    statusFilter,
    tagFilter,
    importMetadataJobs,
    importMetadataJob,
    importMetadataSummary,
    metadataDialog,
    resetMetadataDialog,
    refresh,
    cancelRefresh,
    ingest,
    select,
    importFiles,
    importFolder,
    patch,
    remove,
    beginMetadataSearch,
    match,
    applyImportMetadata,
    skipImportMetadata,
    dismissImportMetadataSummary,
    setImage,
    launch,
    addRecord,
    deleteRecord,
    exportBackup,
    restoreBackup,
    loadDemo
  }
})
