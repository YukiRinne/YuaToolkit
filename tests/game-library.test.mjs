import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { compileScript, parse } from 'vue/compiler-sfc'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const tempDir = mkdtempSync(path.join(tmpdir(), 'yua-game-library-test-'))
const require = createRequire(import.meta.url)
const viteEntry = require.resolve('vite')
const esbuildEntry = require.resolve('esbuild', { paths: [path.dirname(viteEntry)] })
const esbuild = await import(pathToFileURL(esbuildEntry).href)

async function importBundle(name, options) {
  const outfile = path.join(tempDir, `${name}.mjs`)
  await esbuild.build({
    ...options,
    bundle: true,
    format: 'esm',
    logLevel: 'silent',
    outfile,
    platform: 'node',
    target: 'node18'
  })
  return import(`${pathToFileURL(outfile).href}?test=${name}`)
}

function tauriStubPlugin() {
  return {
    name: 'game-tauri-stub',
    setup(build) {
      build.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({
        path: 'tauri-api',
        namespace: 'game-tauri-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'game-tauri-stub' }, () => ({
        loader: 'js',
        contents: `
          let response
          export function isTauri() { return !!globalThis.window?.__TAURI_INTERNALS__ }
          export function setResponse(value) { response = value }
          export async function invoke(command) {
            if (response !== undefined) return response
            throw new Error('unexpected Tauri invoke: ' + command)
          }
          export function convertFileSrc(value) {
            return 'asset://' + encodeURIComponent(value)
          }
        `
      }))
    }
  }
}

function toolsStubPlugin() {
  return {
    name: 'game-tools-stub',
    setup(build) {
      build.onResolve({ filter: /^(?:\.\.\/api\/tools|\.\/src\/api\/tools)$/ }, () => ({
        path: 'tools-api',
        namespace: 'game-tools-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'game-tools-stub' }, () => ({
        loader: 'js',
        contents: `
          export function isTauri() {
            return false
          }
        `
      }))
    }
  }
}

function storeApiStubPlugin() {
  return {
    name: 'game-store-api-stub',
    setup(build) {
      build.onResolve({ filter: /^(?:(?:\.\.\/)+api\/games|\.\/src\/api\/games)$/ }, () => ({
        path: 'games-api',
        namespace: 'game-store-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'game-store-stub' }, () => ({
        loader: 'js',
        contents: `
          const refreshArgs = []
          let updateCalls = 0
          let refreshPending = []
          let updatePending = []
          let importSnapshot = null
          let metadataResults = {}
          let metadataCalls = []
          let matchCalls = []
          let matchFailures = 0
          const launchCalls = []
          const matches = []
          let launchResult, restoreResult, demoSnapshot
          let manualSearch
          const manualSearchCalls = []

          function clone(value) {
            return JSON.parse(JSON.stringify(value))
          }

          function unavailable(name) {
            return Promise.reject(new Error(name + ' unavailable in test'))
          }

          export function getGameLibrary(sinceRevision) {
            refreshArgs.push(sinceRevision)
            if (demoSnapshot) return Promise.resolve(clone(demoSnapshot))
            return new Promise((resolve, reject) => {
              refreshPending.push({ resolve, reject })
            })
          }

          export function updateGame() {
            updateCalls += 1
            return new Promise((resolve, reject) => {
              updatePending.push({ resolve, reject })
            })
          }

          export function pickGameFiles() { return importSnapshot ? Promise.resolve(['test.exe']) : unavailable('pickGameFiles') }
          export function pickGameFolder() { return importSnapshot ? Promise.resolve('test-folder') : unavailable('pickGameFolder') }
          export function importGames() {
            return importSnapshot ? Promise.resolve({ library: clone(importSnapshot), addedIds: importSnapshot.games.map(game => game.id), skipped: 0 }) : unavailable('importGames')
          }
          export function removeGame(id) {
            if (!importSnapshot) return unavailable('removeGame')
            importSnapshot.games = importSnapshot.games.filter(game => game.id !== id)
            delete importSnapshot.gameRevisions[id]
            importSnapshot.revision += 1
            return Promise.resolve(clone(importSnapshot))
          }
          export function searchGameMetadata(query, source, gameId) {
            manualSearchCalls.push({ query, source, gameId })
            return manualSearch ? Promise.resolve(manualSearch) : unavailable('searchGameMetadata')
          }
          export function revealGame() { return unavailable('revealGame') }
          export function searchImportGameMetadata(id) {
            metadataCalls.push(id)
            const result = metadataResults[id]
            if (result instanceof Error) return Promise.reject(result)
            if (result instanceof Promise) return result
            return result ? Promise.resolve({ warnings: [], ...clone(result) }) : unavailable('searchImportGameMetadata')
          }
          export function applyGameMetadata(id, candidate, expectedRevision) {
            matchCalls.push({ id, candidate: clone(candidate), expectedRevision })
            if (matches.length) return matches.shift()
            if (matchFailures > 0) { matchFailures -= 1; return Promise.reject(new Error('资料保存失败')) }
            if (!importSnapshot) return unavailable('applyGameMetadata')
            if (importSnapshot.gameRevisions[id] !== expectedRevision) return Promise.reject(new Error('游戏资料已发生变化'))
            const game = importSnapshot.games.find(game => game.id === id)
            importSnapshot.gameRevisions[id] += 1
            importSnapshot.revision += 1
            game.title = candidate.title
            game.coverPath = candidate.coverUrl
            game.description = '中文作品介绍'
            game.descriptionOriginal = candidate.description
            game.translationSource = 'MyMemory'
            game.tags = [{ name: '百合', original: 'Yuri' }]
            return Promise.resolve(clone(importSnapshot))
          }
          export function pickGameImage() { return unavailable('pickGameImage') }
          export function launchGame(id) {
            launchCalls.push(id)
            return launchResult ? Promise.resolve(launchResult) : unavailable('launchGame')
          }
          export function addPlayRecord() { return unavailable('addPlayRecord') }
          export function deletePlayRecord() { return unavailable('deletePlayRecord') }
          export function exportGameLibrary() { return unavailable('exportGameLibrary') }
          export function importGameLibrary() { return restoreResult ? Promise.resolve(restoreResult) : unavailable('importGameLibrary') }

          export function assertLibrarySnapshot(value) {
            if (!value || value.version !== 1 || !Array.isArray(value.games)) {
              throw new Error('invalid snapshot')
            }
          }

          export function cloneLibrarySnapshot(value) {
            assertLibrarySnapshot(value)
            return clone(value)
          }

          export function assertGamePatch(value) {
            if (!value || typeof value !== 'object') throw new Error('invalid patch')
            if ('title' in value && !value.title) throw new Error('title must not be empty')
          }

          export function createDemoLibrary() {
            return {
              version: 1,
              revision: 1,
              gameRevisions: {},
              games: [],
              sessions: [],
              activeGameIds: [],
              dataDir: 'browser-demo'
            }
          }

          export function saveBrowserLibrary(snapshot, expectedRevision) {
            demoSnapshot = { ...snapshot, revision: expectedRevision + 1 }
            return true
          }

          export const apiTest = {
            configureImport(snapshot, results) { importSnapshot = clone(snapshot); metadataResults = results; },
            metadataCalls: () => clone(metadataCalls),
            matchCalls: () => clone(matchCalls),
            failNextMatch() { matchFailures += 1 },
            delayMatch(promise) { matches.push(promise) },
            setManualSearch(result) { manualSearch = result },
            manualSearchCalls: () => [...manualSearchCalls],
            setLaunchResult(snapshot) { launchResult = snapshot },
            setRestoreResult(snapshot) { restoreResult = snapshot },
            launchCalls: () => [...launchCalls],
            refreshCalls: () => refreshArgs.length,
            refreshArgs: () => [...refreshArgs],
            updateCalls: () => updateCalls,
            resolveRefresh(snapshot) {
              const entries = refreshPending
              refreshPending = []
              for (const entry of entries) entry.resolve(clone(snapshot))
            },
            rejectRefresh(error) {
              const entries = refreshPending
              refreshPending = []
              for (const entry of entries) entry.reject(error)
            },
            resolveUpdate(snapshot) {
              const entries = updatePending
              updatePending = []
              for (const entry of entries) entry.resolve(clone(snapshot))
            },
            rejectUpdate(error) {
              const entries = updatePending
              updatePending = []
              for (const entry of entries) entry.reject(error)
            }
          }
        `
      }))
    }
  }
}

function snapshotWithGame(title = 'First', revision = 1) {
  const timestamp = Date.UTC(2026, 0, 1)
  return {
    version: 1,
    revision,
    gameRevisions: { 'game-1': revision },
    games: [
      {
        id: 'game-1',
        title,
        originalTitle: '',
        executable: 'C:\\Games\\One\\game.exe',
        workingDir: 'C:\\Games\\One',
        description: '',
        developer: '',
        releaseDate: '',
        coverPath: '',
        backgroundPath: '',
        tags: [],
        favorite: false,
        status: 'unplayed',
        addedAt: timestamp,
        updatedAt: timestamp,
        metadataSource: '',
        metadataId: '',
        totalPlaySeconds: 0,
        launchCount: 0,
        lastPlayedAt: null
      }
    ],
    sessions: [],
    activeGameIds: [],
    dataDir: 'C:\\Library'
  }
}

function session(id, startedAt, endedAt, options = {}) {
  return {
    id,
    gameId: 'game-1',
    startedAt,
    endedAt,
    durationSeconds: options.durationSeconds ??
      (endedAt === null ? 0 : (endedAt - startedAt) / 1000),
    kind: options.kind ?? 'tracked',
    interrupted: options.interrupted ?? false
  }
}

after(() => {
  rmSync(tempDir, { recursive: true, force: true })
})

test('play time and offline tags are deterministic and retain unknown originals', async () => {
  const library = await importBundle('game-utils-tags', {
    entryPoints: [path.join(root, 'src', 'utils', 'game-library.ts')]
  })

  assert.equal(library.formatPlayTime(0), '0 分钟')
  assert.equal(library.formatPlayTime(30), '不足 1 分钟')
  assert.equal(library.formatPlayTime(60), '1 分钟')
  assert.equal(library.formatPlayTime(3660), '1 小时 1 分钟')
  assert.equal(library.formatPlayTime(Number.NaN), '0 分钟')

  assert.equal(library.translateTag('Yuri'), '百合')
  assert.equal(library.translateTag('multiple_endings'), '多结局')
  assert.equal(library.translateTag('NTR'), '牛头人')
  assert.equal(library.translateTag('  Sci-Fi  '), '科幻')
  assert.equal(library.translateTag('Competition'), '竞赛')
  assert.equal(library.translateTag('Lots of Event CGs'), '丰富事件 CG')
  assert.equal(library.translateTag('Coach Protagonist'), '教练主角')
  assert.equal(library.translateTag('Sprite Viewer'), '立绘鉴赏')
  assert.equal(library.translateTag('Provider Custom Tag'), 'Provider Custom Tag')
  assert.equal(library.translateTag(''), '')
})

test('sessions split at local midnight and ongoing sessions use the current clock', async () => {
  const library = await importBundle('game-utils-calendar', {
    entryPoints: [path.join(root, 'src', 'utils', 'game-library.ts')]
  })

  const start = new Date(2026, 0, 31, 23, 30, 0, 0).getTime()
  const end = new Date(2026, 1, 1, 0, 30, 0, 0).getTime()
  const totals = library.sessionDayTotals([session('cross-midnight', start, end)])

  assert.deepEqual(totals, {
    '2026-01-31': 1800,
    '2026-02-01': 1800
  })

  const originalNow = Date.now
  try {
    Date.now = () => new Date(2026, 1, 1, 0, 15, 0, 0).getTime()
    const ongoingStart = new Date(2026, 0, 31, 23, 45, 0, 0).getTime()
    const liveTotals = library.sessionDayTotals([
      session('ongoing', ongoingStart, null)
    ])
    assert.deepEqual(liveTotals, {
      '2026-01-31': 900,
      '2026-02-01': 900
    })

    const recoveredTotals = library.sessionDayTotals([
      session('recovered', ongoingStart, null, {
        durationSeconds: 600,
        interrupted: true
      })
    ])
    assert.deepEqual(recoveredTotals, {
      '2026-01-31': 600
    })
  } finally {
    Date.now = originalNow
  }
})

test('calendar grid stays Monday-first and month summaries clip cross-month sessions', async () => {
  const library = await importBundle('game-utils-grid', {
    entryPoints: [path.join(root, 'src', 'utils', 'game-library.ts')]
  })

  const start = new Date(2026, 0, 31, 23, 30, 0, 0).getTime()
  const end = new Date(2026, 1, 1, 0, 30, 0, 0).getTime()
  const sessions = [session('cross-month', start, end)]
  const days = library.calendarDays(2026, 1, sessions)

  assert.equal(days.length, 42)
  assert.equal(days[0].date, '2026-01-26')
  assert.equal(days.filter(day => day.inCurrentMonth).length, 28)
  assert.equal(days.find(day => day.date === '2026-02-01').totalSeconds, 1800)
  assert.equal(days.find(day => day.date === '2026-02-01').sessions.length, 1)

  assert.deepEqual(library.calendarMonthSummary(2026, 1, sessions), {
    month: '2026-02',
    totalSeconds: 1800,
    activeDays: 1,
    sessionCount: 1,
    longestSessionSeconds: 1800
  })
})

test('browser API persists an empty or explicit demo library and blocks unsafe image URLs', async () => {
  const api = await importBundle('game-api-browser', {
    stdin: {
      contents: `
        const values = new Map()
        globalThis.window = {
          localStorage: {
            getItem(key) { return values.has(key) ? values.get(key) : null },
            setItem(key, value) { values.set(key, String(value)) }
          }
        }
        export {
          BROWSER_LIBRARY_STORAGE_KEY,
          createDemoLibrary,
          gameImageUrl,
          getGameLibrary,
          saveBrowserLibrary,
          updateGame,
          removeGame,
          addPlayRecord,
          deletePlayRecord
        } from './src/api/games'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'game-api-browser-test-entry.ts'
    },
    plugins: [tauriStubPlugin()]
  })

  const empty = await api.getGameLibrary()
  assert.deepEqual(empty, {
    version: 1,
    revision: 1,
    gameRevisions: {},
    games: [],
    sessions: [],
    activeGameIds: [],
    dataDir: 'browser'
  })

  const demo = api.createDemoLibrary()
  assert.equal(demo.activeGameIds.length, 0)
  assert.match(demo.games[0].coverPath, /^data:image\/svg\+xml;charset=utf-8,/)
  assert.equal(api.gameImageUrl(demo.games[0].coverPath), demo.games[0].coverPath)
  assert.equal(api.gameImageUrl('./assets/cover.webp'), './assets/cover.webp')
  assert.equal(api.gameImageUrl('/assets/cover.webp'), '')
  assert.equal(api.gameImageUrl('https://example.com/cover.jpg'), '')
  assert.equal(api.gameImageUrl('data:text/html,hello'), '')
  assert.equal(
    api.gameImageUrl(
      'data:image/svg+xml;charset=utf-8,' +
      encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>')
    ),
    ''
  )

  assert.equal(api.saveBrowserLibrary(demo), true)
  assert.deepEqual(await api.getGameLibrary(), {
    ...demo, revision: 2, gameRevisions: Object.fromEntries(demo.games.map(game => [game.id, 2]))
  })

  const patched = await api.updateGame('demo-starlit-corridor', {
    title: '星落回廊：重制版',
    favorite: false
  })
  assert.equal(patched.games[0].title, '星落回廊：重制版')
  await assert.rejects(api.updateGame('demo-starlit-corridor', { title: '  ' }), /non-empty/)
  assert.equal((await api.getGameLibrary()).games[0].title, '星落回廊：重制版')

  const recordStart = new Date(2026, 0, 2, 20, 0).getTime()
  const withRecord = await api.addPlayRecord(
    'demo-starlit-corridor',
    recordStart,
    1800
  )
  const record = withRecord.sessions.find(item => item.startedAt === recordStart)
  assert.equal(record.durationSeconds, 1800)
  assert.equal(record.endedAt - record.startedAt, 1_800_000)

  const withoutRecord = await api.deletePlayRecord(record.id)
  assert.equal(withoutRecord.sessions.some(item => item.id === record.id), false)
  await assert.rejects(api.addPlayRecord('demo-starlit-corridor', Date.now() + 600_000, 60), /未来/)
  const withoutGame = await api.removeGame('demo-starlit-corridor')
  assert.equal(withoutGame.sessions.some(item => item.gameId === 'demo-starlit-corridor'), false)

  globalThis.window.__TAURI_INTERNALS__ = {}
  const nativePath = 'C:\\Games\\One\\cover.webp'
  assert.equal(api.gameImageUrl(nativePath), `asset://${encodeURIComponent(nativePath)}`)
  delete globalThis.window.__TAURI_INTERNALS__
})

test('store deduplicates refresh and ignores a poll invalidated by a mutation', async () => {
  const storeBundle = await importBundle('game-store-race', {
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/games'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'game-store-race-test-entry.ts'
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useGameStore()
  const first = store.refresh()
  const second = store.refresh()

  assert.equal(store.loading, true)
  assert.equal(storeBundle.apiTest.refreshCalls(), 1)

  const update = store.patch('game-1', { title: 'Updated' })
  await Promise.resolve()
  assert.equal(storeBundle.apiTest.updateCalls(), 1)

  storeBundle.apiTest.resolveRefresh(snapshotWithGame('Stale poll'))
  assert.deepEqual(await Promise.all([first, second]), [true, true])
  assert.equal(store.games.length, 0)

  storeBundle.apiTest.resolveUpdate(snapshotWithGame('Updated'))
  await update

  assert.equal(store.loading, false)
  assert.equal(store.error, '')
  assert.equal(store.games[0].title, 'Updated')
})

test('refresh failure preserves the last valid snapshot and later success clears the error', async () => {
  const storeBundle = await importBundle('game-store-recovery', {
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/games'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'game-store-recovery-test-entry.ts'
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useGameStore()
  store.ingest(snapshotWithGame('Known good'))
  const tagged = snapshotWithGame('Known good', 2)
  tagged.games[0].tags = [{ name: 'Mystery', source: 'vndb' }]
  store.ingest(tagged)
  store.keyword = '悬疑'
  assert.equal(store.filteredGames.length, 1)
  store.keyword = ''

  const failedRefresh = store.refresh()
  storeBundle.apiTest.rejectRefresh(new Error('library is temporarily unavailable'))
  assert.equal(await failedRefresh, false)
  assert.equal(store.error, 'library is temporarily unavailable')
  assert.equal(store.games[0].title, 'Known good')

  const successfulRefresh = store.refresh()
  storeBundle.apiTest.resolveRefresh(snapshotWithGame('Recovered', 3))
  assert.equal(await successfulRefresh, true)
  assert.equal(store.error, '')
  assert.equal(store.games[0].title, 'Recovered')
})

test('cancelRefresh invalidates the old result and allows a fresh request', async () => {
  const storeBundle = await importBundle('game-store-cancel', {
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/games'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'game-store-cancel-test-entry.ts'
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useGameStore()
  const stale = store.refresh()
  store.cancelRefresh()
  assert.equal(store.loading, false)

  const fresh = store.refresh()
  assert.equal(storeBundle.apiTest.refreshCalls(), 2)
  storeBundle.apiTest.resolveRefresh(snapshotWithGame('Fresh'))

  assert.deepEqual(await Promise.all([stale, fresh]), [true, true])
  assert.equal(store.loading, false)
  assert.equal(store.games[0].title, 'Fresh')
})

test('store rejects invalid record input before invoking the API', async () => {
  const storeBundle = await importBundle('game-store-validation', {
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/games'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'game-store-validation-test-entry.ts'
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useGameStore()

  await assert.rejects(
    store.addRecord('game-1', -1, 60),
    /开始时间/
  )
  await assert.rejects(
    store.addRecord('game-1', Date.now(), Number.NaN),
    /游玩时长/
  )
  await assert.rejects(store.addRecord('game-1', 1000, 0), /正整数/)
  await assert.rejects(store.addRecord('game-1', 1000, 0.5), /正整数/)
  await assert.rejects(
    store.patch('game-1', { title: '' }),
    /title/
  )
})

test('search index is reused across queries and rebuilt after game data changes', async () => {
  const bundle = await importBundle('game-search-index', {
    stdin: {
      contents: `export { useGameStore } from './src/stores/games'; export { createPinia, setActivePinia } from 'pinia'; export { apiTest } from './src/api/games'`,
      loader: 'ts', resolveDir: root, sourcefile: 'game-search-index.ts'
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })
  bundle.setActivePinia(bundle.createPinia())
  const store = bundle.useGameStore()
  const snapshot = snapshotWithGame('Known game')
  snapshot.games[0].tags = [{ name: 'School', original: 'School', source: 'vndb' }]
  store.ingest(snapshot)
  let reads = 0
  Object.defineProperty(store.games[0].tags[0], 'name', { configurable: true, enumerable: true, get() { reads += 1; return 'School' } })
  store.keyword = '校园'
  assert.equal(store.filteredGames.length, 1)
  const initialReads = reads
  assert.ok(initialReads > 0)
  for (const keyword of ['School', '校园', 'Known game', 'missing']) {
    store.keyword = keyword
    assert.equal(store.filteredGames.length, keyword === 'missing' ? 0 : 1)
  }
  assert.equal(reads, initialReads)
  store.ingest(snapshotWithGame('Replacement', 2))
  store.keyword = '校园'
  assert.equal(store.filteredGames.length, 0)
  store.keyword = 'Replacement'
  assert.equal(store.filteredGames.length, 1)
  await store.patch('game-1', {})
  assert.equal(bundle.apiTest.updateCalls(), 0)
})

async function importStore(name) {
  const bundle = await importBundle(name, {
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/games'
      `,
      loader: 'ts', resolveDir: root, sourcefile: `${name}.ts`
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), tauriStubPlugin()]
  })
  bundle.setActivePinia(bundle.createPinia())
  return { bundle, store: bundle.useGameStore() }
}

function metadataCandidate(n, source = 'vndb') {
  return {
    source, sourceId: source === 'vndb' ? `v${n}` : String(n), title: `来源标题 ${n}`,
    originalTitle: `Original ${n}`, description: 'A story about friendship.', developer: 'Studio',
    releaseDate: '2026-01-01', coverUrl: `cover-${n}.jpg`, backgroundUrl: '',
    tags: [{ name: 'Yuri', source }], imageUrls: [], score: n
  }
}

async function settledImports() {
  // Flush the async search/mutation chain without depending on timers or live services.
  for (let i = 0; i < 20; i += 1) await Promise.resolve()
}

test('a single import candidate automatically replaces the name and cover and installs Chinese metadata', async () => {
  const { bundle, store } = await importStore('game-import-single')
  bundle.apiTest.configureImport(snapshotWithGame('Local name'), {
    'game-1': { query: 'Clean name', candidates: [metadataCandidate(1)] }
  })
  assert.equal(await store.importFiles(), true)
  await settledImports()
  assert.equal(store.games[0].title, '来源标题 1')
  assert.equal(store.games[0].coverPath, 'cover-1.jpg')
  assert.equal(store.games[0].description, '中文作品介绍')
  assert.equal(store.games[0].tags[0].original, 'Yuri')
  assert.equal(store.importMetadataJob, null)
  assert.deepEqual(store.importMetadataSummary, { total: 1, matched: 1, skipped: 0, incomplete: 0 })
})

test('multiple results including identical names from different sources wait for the user choice', async () => {
  const { bundle, store } = await importStore('game-import-choice')
  const first = metadataCandidate(1)
  const second = { ...metadataCandidate(2, 'bangumi'), title: first.title }
  bundle.apiTest.configureImport(snapshotWithGame('Local name'), {
    'game-1': { query: 'Clean name', candidates: [first, second] }
  })
  await store.importFiles()
  await settledImports()
  assert.equal(bundle.apiTest.matchCalls().length, 0)
  assert.equal(store.games[0].title, 'Local name')
  assert.equal(store.importMetadataJob.status, 'choosing')
  assert.equal(store.importMetadataJob.needsChoice, true)
  assert.equal(bundle.useGameStore().importMetadataJob.gameId, 'game-1')
  assert.equal(await store.applyImportMetadata(second), true)
  assert.equal(bundle.apiTest.matchCalls()[0].candidate.source, 'bangumi')
  assert.equal(store.games[0].coverPath, 'cover-2.jpg')
})

test('batch choices preserve the target IDs and skipping proceeds to the next imported game', async () => {
  const { bundle, store } = await importStore('game-import-batch')
  const snapshot = snapshotWithGame('First local')
  snapshot.games.push({ ...snapshot.games[0], id: 'game-2', title: 'Second local' })
  snapshot.gameRevisions['game-2'] = 1
  bundle.apiTest.configureImport(snapshot, {
    'game-1': { query: 'First', candidates: [metadataCandidate(1), metadataCandidate(2)] },
    'game-2': { query: 'Second', candidates: [metadataCandidate(3)] }
  })
  await store.importFolder()
  await settledImports()
  store.select('game-2')
  assert.equal(store.importMetadataJob.gameId, 'game-1')
  store.skipImportMetadata()
  await settledImports()
  assert.equal(store.games[0].title, 'First local')
  assert.equal(store.games[1].title, '来源标题 3')
  assert.deepEqual(bundle.apiTest.metadataCalls(), ['game-1', 'game-2'])
  assert.deepEqual(bundle.apiTest.matchCalls().map(call => call.id), ['game-2'])
  assert.deepEqual(store.importMetadataSummary, { total: 2, matched: 1, skipped: 1, incomplete: 0 })
})

test('empty searches and search failures keep the imported entry and allow skipping or manual matching', async () => {
  for (const result of [{ query: 'Clean name', candidates: [] }, new Error('network unavailable')]) {
    const { bundle, store } = await importStore(`game-import-empty-${result instanceof Error}`)
    bundle.apiTest.configureImport(snapshotWithGame('Keep me'), { 'game-1': result })
    await store.importFiles()
    await settledImports()
    assert.equal(store.games[0].title, 'Keep me')
    assert.equal(store.importMetadataJob.status, 'choosing')
    assert.equal(store.error, '')
    assert.ok(store.importMetadataJob.error)
    assert.equal(bundle.apiTest.matchCalls().length, 0)
    store.skipImportMetadata()
    assert.equal(store.importMetadataJob, null)
    assert.equal(store.games[0].title, 'Keep me')
  }
})

test('failed automatic application keeps the candidate for a user retry', async () => {
  const { bundle, store } = await importStore('game-import-apply-retry')
  bundle.apiTest.configureImport(snapshotWithGame('Keep me'), {
    'game-1': { query: 'Clean name', candidates: [metadataCandidate(1)] }
  })
  bundle.apiTest.failNextMatch()
  await store.importFiles()
  await settledImports()
  assert.equal(store.games[0].title, 'Keep me')
  assert.equal(store.importMetadataJob.status, 'choosing')
  assert.equal(store.importMetadataJob.candidates.length, 1)
  assert.equal(store.importMetadataJob.error, '资料保存失败')
  assert.equal(await store.applyImportMetadata(store.importMetadataJob.candidates[0]), true)
  assert.equal(store.games[0].title, '来源标题 1')
  assert.equal(store.importMetadataJob, null)
})

test('translation or image warnings remain visible in the import summary after successful metadata saving', async () => {
  const { bundle, store } = await importStore('game-import-warnings')
  const snapshot = snapshotWithGame('Local title')
  snapshot.games[0].metadataWarnings = ['介绍未完成汉化，已保留原文：翻译服务当日额度已用完']
  bundle.apiTest.configureImport(snapshot, {
    'game-1': { query: 'Clean title', candidates: [metadataCandidate(1)] }
  })
  await store.importFiles()
  await settledImports()
  assert.equal(store.games[0].title, '来源标题 1')
  assert.equal(store.importMetadataSummary.incomplete, 1)
  assert.equal(store.importMetadataSummary.matched, 1)
  assert.equal(store.importMetadataJob, null)
  assert.ok(store.games[0].metadataWarnings[0].includes('额度'))
})

test('a partial search always asks for confirmation even when exactly one source returned a hit', async () => {
  const { bundle, store } = await importStore('game-import-partial')
  const candidate = metadataCandidate(8)
  const warnings = ['Bangumi 请求失败']
  bundle.apiTest.configureImport(snapshotWithGame('Local game'), {
    'game-1': { query: 'Local game', candidates: [candidate], warnings }
  })
  await store.importFiles()
  await settledImports()
  assert.equal(store.games[0].title, 'Local game')
  assert.equal(store.importMetadataJob.status, 'choosing')
  assert.deepEqual(store.importMetadataJob.warnings, warnings)
  assert.equal(bundle.apiTest.matchCalls().length, 0)
  assert.equal(await store.applyImportMetadata(candidate), true)
  assert.equal(store.games[0].title, candidate.title)
})

test('read failures and read-only snapshots block writes until a writable snapshot is loaded', async () => {
  const { bundle, store } = await importStore('game-read-only')
  const api = bundle.apiTest
  const first = store.refresh()
  api.rejectRefresh('无法读取游戏库')
  assert.equal(await first, false)
  assert.equal(store.readError, '无法读取游戏库')
  await assert.rejects(store.loadDemo(), /无法读取游戏库/)
  await assert.rejects(store.importFiles(), /无法读取游戏库/)
  const second = store.refresh()
  api.resolveRefresh({ ...snapshotWithGame('Future library'), readOnlyReason: '版本过高，只读' })
  assert.equal(await second, true)
  assert.equal(store.readError, '')
  assert.equal(store.readOnlyReason, '版本过高，只读')
  assert.equal(store.games[0].title, 'Future library')
  for (const action of [
    () => store.patch('game-1', { favorite: true }), () => store.remove('game-1'),
    () => store.match('game-1', metadataCandidate(1), 1), () => store.launch('game-1'),
    () => store.importFolder(), () => store.setImage('game-1', 'cover'),
    () => store.addRecord('game-1', 1000, 10), () => store.deleteRecord('s'),
    () => store.restoreBackup(), () => store.exportBackup()
  ]) await assert.rejects(action(), /版本过高/)
  assert.equal(api.updateCalls(), 0)
  assert.equal(api.matchCalls().length, 0)
  assert.equal(store.games[0].favorite, false)
  const third = store.refresh()
  api.resolveRefresh({ ...snapshotWithGame('Empty', 2), games: [], gameRevisions: {} })
  assert.equal(await third, true)
  assert.equal(store.readOnlyReason, '')
  assert.equal(store.error, '')
  assert.equal(store.games.length, 0)
  await store.loadDemo()
  assert.equal(store.dataDir, 'browser-demo')
})

test('browser read, schema and quota failures leave the previous library untouched', async t => {
  const api = await importBundle('game-storage-errors', {
    entryPoints: [path.join(root, 'src', 'api', 'games.ts')], plugins: [tauriStubPlugin()]
  })
  const previous = globalThis.window
  t.after(() => { globalThis.window = previous })
  const old = snapshotWithGame('Local game')
  const malformed = [
    '{', JSON.stringify({ ...old, version: 2 }),
    JSON.stringify({ ...old, sessions: [{ ...session('a', 0, 1), gameId: 'missing' }] }),
    JSON.stringify({ ...old, sessions: [session('a', 2, 1)] }),
    JSON.stringify({ ...old, sessions: [session('a', 0, null, { kind: 'manual' })] }),
    JSON.stringify({ ...old, activeGameIds: ['game-1'] })
  ]
  let stored = null
  let writes = 0
  globalThis.window = { localStorage: {
    getItem() { return stored },
    setItem() { writes += 1; throw new Error('Quota exceeded') }
  } }
  assert.equal((await api.getGameLibrary()).games.length, 0)
  for (const raw of malformed) {
    stored = raw
    await assert.rejects(api.getGameLibrary(), /损坏或版本不兼容/)
    await assert.rejects(api.updateGame('game-1', { favorite: true }), /损坏或版本不兼容/)
    assert.throws(() => api.saveBrowserLibrary(api.createDemoLibrary()), /损坏或版本不兼容/)
    assert.equal(stored, raw)
  }
  assert.equal(writes, 0)
  stored = JSON.stringify(old)
  await assert.rejects(api.updateGame('game-1', { favorite: true }), /保存失败/)
  assert.equal(writes, 1)
  assert.deepEqual(await api.getGameLibrary(), old)
  globalThis.window = { get localStorage() { throw new Error('Access denied') } }
  await assert.rejects(api.getGameLibrary(), /本地存储权限/)
  assert.throws(() => api.saveBrowserLibrary(old), /本地存储权限/)
})

test('IPC snapshot and search validation retain read-only reasons and require explicit source warnings', async t => {
  const previous = globalThis.window
  t.after(() => { globalThis.window = previous })
  globalThis.window = { __TAURI_INTERNALS__: {} }
  const api = await importBundle('game-ipc-errors', {
    stdin: {
      contents: "export * from './src/api/games'; export { setResponse } from '@tauri-apps/api/core'",
      loader: 'ts', resolveDir: root
    },
    plugins: [tauriStubPlugin()]
  })
  const value = { ...snapshotWithGame('Newer data'), readOnlyReason: '只读' }
  api.setResponse(value)
  assert.deepEqual(api.cloneLibrarySnapshot(await api.getGameLibrary()), value)
  api.setResponse({ ...value, readOnlyReason: '' })
  await assert.rejects(api.getGameLibrary(), /readOnlyReason/)
  const result = { query: 'Original', candidates: [metadataCandidate(1)] }
  for (const search of [() => api.searchGameMetadata('Original', 'all'), () => api.searchImportGameMetadata('game-1')]) {
    for (const warnings of [undefined, 'unavailable', [null], ['   ']]) {
      api.setResponse({ ...result, warnings })
      await assert.rejects(search(), /warnings/)
    }
    const partial = { ...result, warnings: ['VNDB 请求失败'] }
    api.setResponse(partial)
    assert.deepEqual(await search(), partial)
  }
})

test('metadata dialog keeps a manual choice and an active search across same-game polls and ignores stale replies', async t => {
  const previous = globalThis.window
  t.after(() => { globalThis.window = previous })
  globalThis.window = { __TAURI_INTERNALS__: {} }
  const filename = path.join(root, 'src', 'components', 'games', 'GameMetadataDialog.vue')
  const { descriptor } = parse(readFileSync(filename, 'utf8'), { filename })
  const { content } = compileScript(descriptor, { id: 'metadata-dialog' })
  const bundle = await importBundle('game-metadata-dialog', {
    stdin: {
      contents: content + "\nexport { reactive, nextTick, effectScope } from 'vue'; export { setResponse } from '@tauri-apps/api/core'; export { useGameStore } from '../../stores/games'; export { createPinia, setActivePinia } from 'pinia'",
      loader: 'ts', resolveDir: path.dirname(filename)
    },
    plugins: [tauriStubPlugin(), {
      name: 'dialog-children',
      setup(build) {
        build.onResolve({ filter: /\.vue$|\/stores\/preferences$/ }, () => ({ path: 'stub', namespace: 'dialog' }))
        build.onLoad({ filter: /.*/, namespace: 'dialog' }, () => ({
          contents: 'export default {}; export const usePreferencesStore = () => ({})'
        }))
      }
    }]
  })
  const scope = bundle.effectScope()
  t.after(() => scope.stop())
  bundle.setActivePinia(bundle.createPinia())
  const props = bundle.reactive({
    session: bundle.useGameStore().metadataDialog, gameRevision: 7, background: false,
    open: true, game: { id: 'A', title: 'Local' }, readOnly: false, applying: false,
    initialCandidates: [metadataCandidate(1), metadataCandidate(2)], initialWarnings: ['来源不完整']
  })
  const actions = []
  const state = scope.run(() => bundle.default.setup(props, { expose() {}, emit: (...args) => actions.push(args) }))
  assert.equal(state.selected.value, null)
  assert.deepEqual(state.warnings.value, ['来源不完整'])
  state.selected.value = state.candidates.value[1]
  props.game = { ...props.game, title: 'Refreshed' }
  await bundle.nextTick()
  state.apply()
  assert.deepEqual(actions, [['apply', metadataCandidate(2), 7]])
  props.readOnly = true
  state.apply()
  assert.equal(actions.length, 1)
  props.readOnly = false
  let respond
  bundle.setResponse(new Promise(resolve => { respond = resolve }))
  state.query.value = 'Edited keyword'
  const pending = state.search()
  props.game = { ...props.game }
  await bundle.nextTick()
  assert.equal(state.searching.value, true)
  assert.equal(state.query.value, 'Edited keyword')
  respond({ query: 'Edited keyword', candidates: [metadataCandidate(3)], warnings: ['Bangumi 请求失败'] })
  await pending
  assert.deepEqual(state.candidates.value, [metadataCandidate(3)])
  assert.deepEqual(state.warnings.value, ['Bangumi 请求失败'])
  assert.equal(state.selected.value, null)
  bundle.setResponse(new Promise(resolve => { respond = resolve }))
  const stale = state.search()
  props.initialCandidates = []
  props.initialWarnings = []
  props.game = { id: 'B', title: 'Next game' }
  await bundle.nextTick()
  respond({ query: 'Edited keyword', candidates: [metadataCandidate(4)], warnings: [] })
  await stale
  assert.equal(state.query.value, 'Next game')
  assert.deepEqual(state.candidates.value, [])
  assert.deepEqual(state.warnings.value, [])
  assert.equal(state.searching.value, false)

  bundle.setResponse(new Promise(resolve => { respond = resolve }))
  const obsolete = state.search()
  props.gameRevision += 1
  await bundle.nextTick()
  respond({ query: 'Next game', candidates: [metadataCandidate(5)], warnings: [] })
  await obsolete
  assert.deepEqual(state.candidates.value, [])
  assert.match(state.error.value, /重新搜索/)

  bundle.setResponse({ query: 'Next game', candidates: [metadataCandidate(6)], warnings: [] })
  await state.search()
  state.selected.value = state.candidates.value[0]
  state.apply()
  assert.deepEqual(actions.at(-1), ['apply', metadataCandidate(6), 8])
})

function twoImportedGames() {
  const snapshot = snapshotWithGame('A')
  snapshot.games.push({ ...snapshot.games[0], id: 'game-2', title: 'B' })
  snapshot.gameRevisions['game-2'] = 1
  return snapshot
}

test('removing a game waiting for a choice skips it and resumes the batch after an ambiguous search or error', async () => {
  for (const failed of [false, true]) {
    const { bundle, store } = await importStore('game-remove-choice-' + failed)
    bundle.apiTest.configureImport(twoImportedGames(), {
      'game-1': failed ? new Error('network unavailable') : { query: 'A', candidates: [metadataCandidate(1), metadataCandidate(2)] },
      'game-2': { query: 'B', candidates: [metadataCandidate(3)] }
    })
    await store.importFiles()
    await settledImports()
    assert.equal(store.importMetadataJob.status, 'choosing')
    await store.remove('game-1')
    await settledImports()
    assert.equal(store.importMetadataJob, null)
    assert.deepEqual(store.games.map(game => game.id), ['game-2'])
    assert.deepEqual(bundle.apiTest.matchCalls().map(call => call.id), ['game-2'])
    assert.deepEqual(store.importMetadataSummary, { total: 2, matched: 1, skipped: 1, incomplete: 0 })
  }
})

test('a removed game never blocks the next search or reopens a dialog when its late request settles', async () => {
  for (const failed of [false, true]) {
    const { bundle, store } = await importStore('game-remove-inflight-' + failed)
    let finish
    const pending = new Promise((resolve, reject) => {
      finish = () => failed ? reject(new Error('late failure')) : resolve({ query: 'A', candidates: [metadataCandidate(1)], warnings: [] })
    })
    bundle.apiTest.configureImport(twoImportedGames(), {
      'game-1': pending,
      'game-2': { query: 'B', candidates: [metadataCandidate(2), metadataCandidate(3)] }
    })
    await store.importFolder()
    assert.equal(store.importMetadataJob.status, 'searching')
    await store.remove('game-1')
    await settledImports()
    assert.equal(store.importMetadataJob.gameId, 'game-2')
    assert.equal(store.importMetadataJob.status, 'choosing')
    finish()
    await settledImports()
    assert.equal(store.importMetadataJob.gameId, 'game-2')
    assert.equal(store.importMetadataJob.error, '')
    assert.deepEqual(bundle.apiTest.metadataCalls(), ['game-1', 'game-2'])
    assert.deepEqual(bundle.apiTest.matchCalls(), [])
    assert.equal(await store.applyImportMetadata(metadataCandidate(3)), true)
    assert.deepEqual(store.importMetadataSummary, { total: 2, matched: 1, skipped: 1, incomplete: 0 })
  }
})

test('a temporary read failure preserves a pending choice and a writable refresh resumes queued jobs once', async () => {
  const { bundle, store } = await importStore('game-readonly-during-choice')
  const api = bundle.apiTest
  const games = twoImportedGames()
  api.configureImport(games, {
    'game-1': { query: 'A', candidates: [metadataCandidate(1), metadataCandidate(2)] },
    'game-2': { query: 'B', candidates: [metadataCandidate(3)] }
  })
  await store.importFiles()
  await settledImports()
  const current = store.importMetadataJob
  const poll = store.refresh()
  api.rejectRefresh('读取失败')
  assert.equal(await poll, false)
  assert.equal(await store.applyImportMetadata(metadataCandidate(2)), false)
  assert.equal(store.importMetadataJob, current)
  assert.equal(current.status, 'choosing')
  assert.equal(current.error, '')
  assert.deepEqual(api.matchCalls(), [])
  store.skipImportMetadata()
  assert.equal(store.importMetadataJob.status, 'queued')
  assert.deepEqual(api.metadataCalls(), ['game-1'])
  const recovery = store.refresh()
  api.resolveRefresh(games)
  assert.equal(await recovery, true)
  await settledImports()
  assert.equal(store.importMetadataJob, null)
  assert.deepEqual(api.metadataCalls(), ['game-1', 'game-2'])
  assert.deepEqual(api.matchCalls().map(call => call.id), ['game-2'])
  assert.deepEqual(store.importMetadataSummary, { total: 2, matched: 1, skipped: 1, incomplete: 0 })
})

function deferred() {
  let resolve, reject
  const promise = new Promise((yes, no) => { resolve = yes; reject = no })
  return { promise, resolve, reject }
}

test('unchanged refreshes preserve snapshot identity and recover reads without discarding pending choices', async () => {
  const { bundle, store } = await importStore('game-incremental-poll')
  const api = bundle.apiTest
  const firstRead = store.refresh()
  api.resolveRefresh(snapshotWithGame('Game', 5))
  await firstRead
  const known = store.snapshot
  const failed = store.refresh()
  api.rejectRefresh('Read unavailable')
  assert.equal(await failed, false)
  assert.ok(store.readOnlyReason)
  const unchanged = store.refresh()
  api.resolveRefresh(null)
  assert.equal(await unchanged, true)
  assert.equal(store.readOnlyReason, '')
  assert.equal(store.snapshot, known)
  const repeat = store.refresh()
  api.resolveRefresh(snapshotWithGame('Game', 5))
  await repeat
  assert.equal(store.snapshot, known)
  assert.deepEqual(api.refreshArgs(), [undefined, 5, 5, 5])
  const regressed = store.refresh()
  api.resolveRefresh(snapshotWithGame('Earlier', 4))
  assert.equal(await regressed, false)
  assert.match(store.readOnlyReason, /修订号已回退/)
  assert.equal(store.snapshot, known)
})

test('an earlier committed metadata reply cannot roll back a newer launch or block refreshes', async () => {
  const { bundle, store } = await importStore('game-out-of-order')
  const api = bundle.apiTest
  store.ingest(twoImportedGames())
  const reply = deferred()
  api.delayMatch(reply.promise)
  const pending = store.match('game-1', metadataCandidate(1), 1)
  const earlier = twoImportedGames()
  earlier.games[0].title = 'Applied A'
  earlier.revision = earlier.gameRevisions['game-1'] = 2
  const later = structuredClone(earlier)
  later.revision = 3
  later.activeGameIds = ['game-2']
  later.sessions = [{ ...session('active', 1000, null), gameId: 'game-2' }]
  api.setLaunchResult(later)
  const launch = store.launch('game-2')
  await settledImports()
  assert.deepEqual(api.launchCalls(), ['game-2'])
  await launch
  const poll = store.refresh()
  assert.deepEqual(api.refreshArgs(), [3])
  api.resolveRefresh(null)
  await poll
  const latest = store.snapshot
  reply.resolve(earlier)
  await pending
  assert.equal(store.snapshot, latest)
  assert.equal(store.games[0].title, 'Applied A')
  assert.deepEqual(store.activeGameIds, ['game-2'])
  assert.equal(api.matchCalls()[0].expectedRevision, 1)
})

test('a failed queued edit does not suppress the previous successful save to the same game', async () => {
  const { bundle, store } = await importStore('game-queued-save-failure')
  const api = bundle.apiTest
  store.ingest(snapshotWithGame('Original'))
  const first = store.patch('game-1', { title: 'Saved' })
  const second = store.patch('game-1', { title: 'Rejected' })
  await settledImports()
  assert.equal(api.updateCalls(), 1)
  api.resolveUpdate(snapshotWithGame('Saved', 2))
  await first
  assert.equal(store.games[0].title, 'Saved')
  assert.equal(api.updateCalls(), 2)
  api.rejectUpdate(new Error('Write failed'))
  await assert.rejects(second, /Write failed/)
  assert.equal(store.games[0].title, 'Saved')
  assert.equal(store.error, 'Write failed')
})

test('editing during a slow import search invalidates the candidate and allows a new search', async () => {
  const { bundle, store } = await importStore('game-edit-during-search')
  const api = bundle.apiTest
  const search = deferred()
  api.configureImport(snapshotWithGame('Original'), { 'game-1': search.promise })
  await store.importFiles()
  assert.equal(store.importMetadataJob.status, 'searching')
  const edit = store.patch('game-1', { title: 'Edited' })
  await settledImports()
  api.resolveUpdate(snapshotWithGame('Edited', 2))
  await edit
  search.resolve({ query: 'Original', candidates: [metadataCandidate(1)], warnings: [] })
  await settledImports()
  assert.equal(store.importMetadataJob.status, 'choosing')
  assert.match(store.importMetadataJob.error, /重新搜索/)
  assert.deepEqual(store.importMetadataJob.candidates, [])
  assert.deepEqual(api.matchCalls(), [])
  assert.equal(await store.applyImportMetadata(metadataCandidate(1), 1), false)
  assert.deepEqual(api.matchCalls(), [])
  store.beginMetadataSearch('game-1')
  api.delayMatch(Promise.resolve(snapshotWithGame('New match', 3)))
  assert.equal(await store.applyImportMetadata(metadataCandidate(2), 2), true)
  assert.equal(store.games[0].title, 'New match')
  assert.equal(api.matchCalls()[0].expectedRevision, 2)
})

test('late applications cannot replace edited, removed or restored games, or claim a superseded result', async () => {
  const { bundle, store } = await importStore('game-stale-application')
  const api = bundle.apiTest
  store.ingest(snapshotWithGame('Original'))
  for (const [index, change] of ['edit', 'restore', 'remove', 'new search'].entries()) {
    const base = 1 + 3 * index
    store.ingest(snapshotWithGame('Original', base))
    const late = deferred()
    api.delayMatch(late.promise)
    const attempt = store.match('game-1', metadataCandidate(1), base)
    const current = snapshotWithGame('Current', base + 2)
    if (change === 'edit') {
      const edit = store.patch('game-1', { title: 'Current' })
      await settledImports()
      api.resolveUpdate(current)
      await edit
    } else if (change === 'restore') {
      api.setRestoreResult(current)
      assert.equal(await store.restoreBackup(), true)
    } else if (change === 'remove') {
      api.configureImport(snapshotWithGame('Original', base + 1), {})
      await store.remove('game-1')
    } else {
      store.beginMetadataSearch('game-1')
      store.ingest(current)
    }
    late.resolve(snapshotWithGame('Old', base + 1))
    await assert.rejects(attempt, /重新搜索/)
    assert.equal(store.snapshot.revision, base + 2)
    assert.equal(store.games[0]?.title, change === 'remove' ? undefined : 'Current')
  }
})

// Compile the actual library, detail, matching and collection controls. A tiny
// in-memory Vue host replaces WebView2 while network and process calls stay mocked.
async function mountGameLibrary(t, name) {
  const ui = await importBundle(name, {
    stdin: {
      contents: `
        export { default as Library } from './src/components/GameLibrary.vue'
        export { useGameStore } from './src/stores/games'
        export { apiTest } from './src/api/games'
        export { createPinia } from 'pinia'
        export { createRenderer, nextTick } from 'vue'
      `,
      loader: 'ts', resolveDir: root
    },
    plugins: [storeApiStubPlugin(), toolsStubPlugin(), {
      name: 'library-controls',
      setup(build) {
        build.onLoad({ filter: /\.vue$/ }, ({ path: filename }) => {
          const name = path.basename(filename)
          if (name === 'GameDialog.vue') return {
            contents: "import { h } from 'vue'; export default { props: ['open'], setup(p,{slots}) {return () => p.open ? h('dialog', [slots.default?.(), slots.footer?.()]) : null} }"
          }
          if (!['GameLibrary.vue', 'GameDetailsDrawer.vue', 'GameMetadataDialog.vue', 'GameCollection.vue'].includes(name)) {
            return { contents: 'export default () => null' }
          }
          const { descriptor } = parse(readFileSync(filename, 'utf8'), { filename })
          const compiled = compileScript(descriptor, { id: name, inlineTemplate: true })
          return { contents: compiled.content, loader: 'ts' }
        })
        build.onLoad({ filter: /\.css$/ }, () => ({ contents: '' }))
        build.onResolve({ filter: /^naive-ui$|\/stores\/preferences$/ }, () => ({ path: 'stub', namespace: 'library' }))
        build.onLoad({ filter: /.*/, namespace: 'library' }, () => ({ contents: `
          export const usePreferencesStore = () => ({gameView: 'grid', gameTagTranslation: true})
          export const useMessage = () => ({success() {}, warning() {}, error() {}, info() {}})
        ` }))
      }
    }]
  })
  const node = (tag, text = '') => ({
    tag, tagName: tag.toUpperCase(), text, props: {}, children: [], addEventListener() {},
    get options() { return this.children.filter(child => child.tag === 'option') }
  })
  const remove = el => {
    if (!el.parent) return
    const siblings = el.parent.children
    siblings.splice(siblings.indexOf(el), 1)
    el.parent = null
  }
  const renderer = ui.createRenderer({
    createElement: tag => node(tag), createText: value => node('#text', value), createComment: () => node('#comment'),
    setText: (el, value) => { el.text = value }, setElementText: (el, value) => { el.text = value; el.children = [] },
    patchProp(el, key, _, value) { el.props[key] = value; if (key === 'value') el.value = value },
    insert(el, parent, anchor) {
      remove(el)
      el.parent = parent
      parent.children.splice(anchor ? parent.children.indexOf(anchor) : parent.children.length, 0, el)
    },
    remove, parentNode: el => el.parent,
    nextSibling: el => el.parent?.children[el.parent.children.indexOf(el) + 1] ?? null
  })
  const originalWindow = globalThis.window, originalDocument = globalThis.document
  globalThis.window = { setInterval: () => 1, clearInterval() {} }
  globalThis.document = { activeElement: null }
  const pinia = ui.createPinia()
  let app
  t.after(() => { app.unmount(); globalThis.window = originalWindow; globalThis.document = originalDocument })
  const container = node('root')
  const store = ui.useGameStore(pinia)
  store.ingest(twoImportedGames())
  const flush = async () => { await settledImports(); await ui.nextTick() }
  const remount = async () => {
    app?.unmount()
    app = renderer.createApp(ui.Library).use(pinia)
    app.component('n-button', () => null).component('n-dropdown', () => null)
    app.mount(container)
    ui.apiTest.resolveRefresh(null)
    await flush()
  }
  await remount()
  const flatten = el => [el, ...el.children.flatMap(flatten)]
  const text = el => (el.text + el.children.map(text).join('')).trim()
  const find = predicate => flatten(container).find(predicate)
  const click = async label => {
    const button = find(el => el.tag === 'button' && (el.props['aria-label'] === label || text(el) === label))
    assert.ok(button, 'Missing button: ' + label)
    assert.ok(!button.props.disabled, 'Disabled button: ' + label)
    button.props.onClick({})
    await flush()
  }
  return { api: ui.apiTest, store, find, click, flush, remount }
}

test('the actual game controls can launch B and reopen A while its selected metadata is being applied', async t => {
  const { api, store, find, click, flush } = await mountGameLibrary(t, 'game-library-controls')
  const work = deferred()
  api.delayMatch(work.promise)
  api.setManualSearch({ query: 'A', candidates: [metadataCandidate(1), metadataCandidate(2)], warnings: [] })
  await click('查看 A 的资料')
  await click('匹配网络资料')
  find(el => el.tag === 'form').props.onSubmit({ preventDefault() {} })
  await flush()
  assert.deepEqual(api.manualSearchCalls(), [{ query: 'A', source: 'all', gameId: 'game-1' }])
  find(el => el.props.role === 'radio').props.onClick({})
  await flush()
  await click('应用所选资料')
  assert.equal(api.matchCalls().length, 1)
  assert.equal(api.matchCalls()[0].expectedRevision, 1)
  await click('转到后台')
  assert.equal(find(el => el.tag === 'dialog'), undefined)
  const launch = twoImportedGames()
  launch.revision = 2
  launch.activeGameIds = ['game-2']
  launch.sessions = [{ ...session('playing', 1000, null), gameId: 'game-2' }]
  api.setLaunchResult(launch)
  await click('启动 B')
  assert.deepEqual(api.launchCalls(), ['game-2'])
  assert.deepEqual(store.activeGameIds, ['game-2'])
  await click('查看匹配进度')
  assert.ok(find(el => el.props.role === 'radio' && el.props['aria-checked']))
  assert.equal(store.metadataDialog.applying, true)
  const applied = structuredClone(launch)
  applied.revision = 3
  applied.gameRevisions['game-1'] = 2
  applied.games[0].title = 'Applied A'
  work.resolve(applied)
  await flush()
  assert.equal(store.games[0].title, 'Applied A')
  assert.equal(find(el => el.tag === 'dialog'), undefined)
  assert.deepEqual(store.activeGameIds, ['game-2'])
})

test('background search survives navigation and reopens on its original game after another is selected', async t => {
  const { api, store, find, click, flush, remount } = await mountGameLibrary(t, 'game-library-navigation')
  const work = deferred()
  api.setManualSearch(work.promise)
  await click('查看 A 的资料')
  await click('匹配网络资料')
  find(el => el.tag === 'form').props.onSubmit({ preventDefault() {} })
  await flush()
  await click('转到后台')
  await click('选择 B')
  assert.equal(store.selectedId, 'game-2')
  await remount()
  assert.equal(store.metadataDialog.searching, true)
  work.resolve({ query: 'A', candidates: [metadataCandidate(5)], warnings: ['部分结果'] })
  await flush()
  assert.equal(find(el => el.tag === 'dialog'), undefined)
  await click('查看匹配进度')
  assert.equal(store.metadataDialog.gameId, 'game-1')
  assert.deepEqual(store.metadataDialog.warnings, ['部分结果'])
  assert.ok(find(el => el.props.role === 'radio'))
  find(el => el.props.role === 'radio').props.onClick({})
  await flush()
  const change = twoImportedGames()
  change.games[0].title = 'Edited while matching'
  change.revision = change.gameRevisions['game-1'] = 2
  store.ingest(change)
  await flush()
  assert.equal(find(el => el.props.role === 'radio'), undefined)
  assert.match(store.metadataDialog.error, /重新搜索/)
  assert.deepEqual(api.matchCalls(), [])
})

test('a failed background application retains the selection across remount and can be retried', async t => {
  const { api, store, find, click, flush, remount } = await mountGameLibrary(t, 'game-library-retry')
  const work = deferred()
  api.setManualSearch({ query: 'A', candidates: [metadataCandidate(4)], warnings: [] })
  api.delayMatch(work.promise)
  await click('查看 A 的资料')
  await click('匹配网络资料')
  find(el => el.tag === 'form').props.onSubmit({ preventDefault() {} })
  await flush()
  find(el => el.props.role === 'radio').props.onClick({})
  await flush()
  await click('应用所选资料')
  await click('转到后台')
  await remount()
  work.reject(new Error('保存失败'))
  await flush()
  assert.equal(store.metadataDialog.applyError, '保存失败')
  assert.equal(store.metadataDialog.applying, false)
  assert.equal(store.games[0].title, 'A')
  await click('查看匹配进度')
  assert.ok(find(el => el.props.role === 'radio' && el.props['aria-checked']))
  const retry = twoImportedGames()
  retry.games[0].title = 'Retry succeeded'
  retry.revision = retry.gameRevisions['game-1'] = 2
  api.delayMatch(Promise.resolve(retry))
  await click('应用所选资料')
  assert.equal(store.games[0].title, 'Retry succeeded')
  assert.equal(store.metadataDialog.applyError, '')
  assert.equal(find(el => el.tag === 'dialog'), undefined)
})
