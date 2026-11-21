import { computed, ref } from 'vue'
import { defineStore } from 'pinia'
import {
  addPlayRecord,
  applyGameMetadata,
  assertGamePatch,
  assertLibrarySnapshot,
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
  games: [],
  sessions: [],
  activeGameIds: [],
  dataDir: ''
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

export const useGameStore = defineStore('games', () => {
  const snapshot = ref<LibrarySnapshot>(cloneLibrarySnapshot(EMPTY_LIBRARY))
  const loading = ref(false)
  const error = ref('')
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
  let metadataWorkerRunning = false

  let refreshPromise: Promise<boolean> | null = null
  let refreshRequestId = 0
  let refreshGeneration = 0
  let libraryRevision = 0
  let mutationQueue: Promise<void> = Promise.resolve()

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
    error.value = errorMessage(value)
  }

  function clearError(): void {
    error.value = ''
  }

  function installSnapshot(value: LibrarySnapshot, invalidateRefresh = false): void {
    assertLibrarySnapshot(value)
    const clean = cloneLibrarySnapshot(value)
    snapshot.value = clean
    if (invalidateRefresh) {
      libraryRevision += 1
      refreshGeneration += 1
    }
    if (
      selectedId.value !== '' &&
      !clean.games.some(game => game.id === selectedId.value)
    ) {
      selectedId.value = ''
    }
  }

  /** Accept a trusted snapshot from another successful library operation. */
  function ingest(value: LibrarySnapshot): void {
    installSnapshot(value, true)
    clearError()
  }

  /**
   * Refresh is deduplicated, and a result is ignored if any mutation or direct
   * ingest happened after this request started.
   */
  function refresh(): Promise<boolean> {
    if (refreshPromise) return refreshPromise

    const requestGeneration = refreshGeneration
    const requestRevision = libraryRevision
    const requestId = ++refreshRequestId
    loading.value = true

    const request = (async (): Promise<boolean> => {
      try {
        const next = await getGameLibrary()
        const isCurrent =
          requestGeneration === refreshGeneration &&
          requestRevision === libraryRevision
        if (isCurrent) {
          installSnapshot(next)
          clearError()
        }
        return true
      } catch (cause) {
        const isCurrent =
          requestGeneration === refreshGeneration &&
          requestRevision === libraryRevision
        if (isCurrent) setError(cause)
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
    refreshGeneration += 1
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
    libraryRevision += 1
    refreshGeneration += 1

    const operation = mutationQueue.then(action)
    mutationQueue = operation.then(
      () => undefined,
      () => undefined
    )

    return operation.then(
      result => {
        try {
          apply(result)
          libraryRevision += 1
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
      const paths = await pickGameFiles()
      if (paths.length === 0) {
        clearError()
        return false
      }
      const result = await runMutation(
        () => importGames(paths, false),
        result => {
          applyMutationSnapshot(result.library)
          if (result.addedIds[0]) selectedId.value = result.addedIds[0]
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
      const folder = await pickGameFolder()
      if (folder === null) {
        clearError()
        return false
      }
      const result = await runMutation(
        () => importGames([folder], true),
        result => {
          applyMutationSnapshot(result.library)
          if (result.addedIds[0]) selectedId.value = result.addedIds[0]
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

  async function match(id: string, candidate: MetadataCandidate): Promise<void> {
    if (typeof id !== 'string' || id.trim() === '') throw new Error('游戏 ID 不能为空')
    await runMutation(
      () => applyGameMetadata(id, candidate),
      applyMutationSnapshot
    )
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
        gameId: id, query: game.title, candidates: [], status: 'queued', needsChoice: false, error: ''
      })
      importMetadataSummary.value!.total += 1
    }
    void processImportMetadata()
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
    if (metadataWorkerRunning) return
    metadataWorkerRunning = true
    try {
      while (importMetadataJobs.value.length) {
        const job = importMetadataJobs.value[0]
        if (job.status !== 'queued') break
        if (!games.value.some(game => game.id === job.gameId)) {
          finishImportMetadata(job, false)
          continue
        }
        job.status = 'searching'
        try {
          const result = await searchImportGameMetadata(job.gameId)
          job.query = result.query || job.query
          job.candidates = result.candidates
          if (!games.value.some(game => game.id === job.gameId)) {
            finishImportMetadata(job, false)
            continue
          }
          // Even similarly named results from different sources need an explicit choice.
          if (result.candidates.length !== 1) {
            job.status = 'choosing'
            job.needsChoice = true
            if (!result.candidates.length) job.error = '未找到游戏资料，可以修改关键词继续搜索，或跳过本次匹配。'
            break
          }
          job.status = 'applying'
          await match(job.gameId, result.candidates[0])
          finishImportMetadata(job, true)
        } catch (cause) {
          job.status = 'choosing'
          job.needsChoice = true
          job.error = errorMessage(cause)
          clearError()
          break
        }
      }
    } finally {
      metadataWorkerRunning = false
    }
  }

  async function applyImportMetadata(candidate: MetadataCandidate): Promise<boolean> {
    const job = importMetadataJobs.value[0]
    if (!job || job.status !== 'choosing') return false
    job.status = 'applying'
    job.error = ''
    try {
      await match(job.gameId, candidate)
      finishImportMetadata(job, true)
      void processImportMetadata()
      return true
    } catch (cause) {
      job.status = 'choosing'
      job.error = errorMessage(cause)
      clearError()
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
    if (!Number.isFinite(startedAt) || !Number.isInteger(startedAt) || startedAt < 0) {
      throw new Error('开始时间必须是 Unix 毫秒时间戳')
    }
    if (!Number.isFinite(durationSeconds) || durationSeconds < 0) {
      throw new Error('游玩时长必须是非负数')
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
        if (next !== null) applyMutationSnapshot(next)
      }
    )
    return restored !== null
  }

  /** Explicit preview data for the browser build. Nothing is loaded automatically. */
  async function loadDemo(): Promise<void> {
    try {
      if (isTauri()) throw new Error('演示游戏库仅用于浏览器预览')
      const demo = createDemoLibrary()
      saveBrowserLibrary(demo)
      ingest(demo)
      selectedId.value = demo.games[0]?.id ?? ''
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
    refresh,
    cancelRefresh,
    ingest,
    select,
    importFiles,
    importFolder,
    patch,
    remove,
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
