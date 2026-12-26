import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const tempDir = mkdtempSync(path.join(tmpdir(), 'yua-localization-preferences-'))
const require = createRequire(import.meta.url)
const viteEntry = require.resolve('vite')
const esbuildEntry = require.resolve('esbuild', { paths: [path.dirname(viteEntry)] })
const esbuild = await import(pathToFileURL(esbuildEntry).href)

after(() => {
  rmSync(tempDir, { recursive: true, force: true })
})

async function importPreferences(name, state) {
  globalThis.__localizationPreferenceState = {
    stored: null,
    getThrows: false,
    setThrows: false,
    writeKeys: [],
    writes: [],
    systemDark: false,
    ...state
  }

  const outfile = path.join(tempDir, `${name}.mjs`)
  await esbuild.build({
    stdin: {
      contents: `
        export { usePreferencesStore } from './src/stores/preferences'
        export { createPinia, setActivePinia } from 'pinia'
        export { nextTick } from 'vue'
        export { getTagDisplayName, translateTag } from './src/utils/game-library'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: `${name}.ts`
    },
    banner: {
      js: `
        const preferenceState = globalThis.__localizationPreferenceState
        const testStorage = {
          getItem() {
            if (preferenceState.getThrows) throw new Error('storage unavailable')
            return preferenceState.stored
          },
          setItem(_key, value) {
            if (preferenceState.setThrows) throw new Error('storage unavailable')
            preferenceState.writeKeys.push(String(_key))
            preferenceState.writes.push(String(value))
          }
        }
        globalThis.window = {
          localStorage: testStorage,
          matchMedia() { return { matches: preferenceState.systemDark } }
        }
        globalThis.localStorage = testStorage
        globalThis.document = {
          documentElement: {
            dataset: {},
            style: {}
          },
          createElement() { return {} }
        }
      `
    },
    bundle: true,
    format: 'esm',
    logLevel: 'silent',
    outfile,
    platform: 'node',
    target: 'node18'
  })

  const module = await import(`${pathToFileURL(outfile).href}?test=${name}`)
  module.setActivePinia(module.createPinia())
  return {
    ...module,
    store: module.usePreferencesStore(),
    state: globalThis.__localizationPreferenceState
  }
}

function gameApiStubPlugin() {
  return {
    name: 'localization-game-api-stub',
    setup(build) {
      build.onResolve({ filter: /^(?:\.\.\/api\/games|\.\/src\/api\/games)$/ }, () => ({
        path: 'games-api',
        namespace: 'localization-game-api-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'localization-game-api-stub' }, () => ({
        loader: 'js',
        contents: `
          const emptyLibrary = {
            version: 1,
            revision: 0,
            gameRevisions: {},
            games: [],
            sessions: [],
            activeGameIds: [],
            dataDir: ''
          }
          const unavailable = () => Promise.reject(new Error('unavailable in test'))
          export const getGameLibrary = () => Promise.resolve(emptyLibrary)
          export const addPlayRecord = unavailable
          export const applyGameMetadata = unavailable
          export const deletePlayRecord = unavailable
          export const exportGameLibrary = unavailable
          export const importGameLibrary = unavailable
          export const importGames = unavailable
          export const launchGame = unavailable
          export const pickGameFiles = unavailable
          export const pickGameFolder = unavailable
          export const pickGameImage = unavailable
          export const removeGame = unavailable
          export const saveBrowserLibrary = () => true
          export const searchImportGameMetadata = unavailable
          export const updateGame = unavailable
          export function assertGamePatch(value) {
            if (!value || typeof value !== 'object') throw new Error('invalid patch')
          }
          export function assertLibrarySnapshot(value) {
            if (!value || value.version !== 1 || !Array.isArray(value.games)) {
              throw new Error('invalid snapshot')
            }
          }
          export function cloneLibrarySnapshot(value) {
            return JSON.parse(JSON.stringify(value))
          }
          export function createDemoLibrary() {
            return JSON.parse(JSON.stringify(emptyLibrary))
          }
        `
      }))
    }
  }
}

function toolsApiStubPlugin() {
  return {
    name: 'localization-tools-api-stub',
    setup(build) {
      build.onResolve({ filter: /^(?:\.\.\/api\/tools|\.\/src\/api\/tools)$/ }, () => ({
        path: 'tools-api',
        namespace: 'localization-tools-api-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'localization-tools-api-stub' }, () => ({
        loader: 'js',
        contents: `export function isTauri() { return false }`
      }))
    }
  }
}

function lastSavedPreference(state) {
  return JSON.parse(state.writes.at(-1))
}

test('legacy appearance data keeps existing preferences and enables Chinese tags by default', async () => {
  const bundle = await importPreferences('legacy-appearance', {
    stored: JSON.stringify({
      theme: 'dark',
      view: 'list',
      gameView: 'grid'
    })
  })

  assert.equal(bundle.store.theme, 'dark')
  assert.equal(bundle.store.view, 'list')
  assert.equal(bundle.store.gameView, 'grid')
  assert.equal(bundle.store.gameTagTranslation, true)

  bundle.store.gameTagTranslation = false
  await bundle.nextTick()
  assert.equal(bundle.state.writeKeys.at(-1), 'yua-toolkit.appearance.v1')
  assert.deepEqual(lastSavedPreference(bundle.state), {
    theme: 'dark',
    view: 'list',
    gameView: 'grid',
    gameTagTranslation: false
  })

  bundle.store.gameTagTranslation = true
  await bundle.nextTick()
  assert.deepEqual(lastSavedPreference(bundle.state), {
    theme: 'dark',
    view: 'list',
    gameView: 'grid',
    gameTagTranslation: true
  })

  const persistedOff = await importPreferences('persisted-off', {
    stored: JSON.stringify({ gameTagTranslation: false })
  })
  assert.equal(persistedOff.store.gameTagTranslation, false)
})

test('unreadable or malformed preference storage falls back to the default without blocking changes', async () => {
  const unreadable = await importPreferences('unreadable-storage', {
    getThrows: true,
    setThrows: true
  })

  assert.equal(unreadable.store.gameTagTranslation, true)
  assert.doesNotThrow(() => {
    unreadable.store.gameTagTranslation = false
  })
  await unreadable.nextTick()
  assert.equal(unreadable.store.gameTagTranslation, false)
  assert.deepEqual(unreadable.state.writes, [])

  const malformed = await importPreferences('malformed-json', {
    stored: '{not valid json'
  })

  assert.equal(malformed.store.gameTagTranslation, true)
  malformed.store.gameTagTranslation = false
  await malformed.nextTick()
  assert.equal(lastSavedPreference(malformed.state).gameTagTranslation, false)
})

test('switching tag display never rewrites canonical tags and keeps equivalent originals distinct', async () => {
  const bundle = await importPreferences('tag-display-read-only')
  const tags = Object.freeze([
    Object.freeze({ name: '百合', original: 'Yuri', source: 'vndb' }),
    Object.freeze({ name: '百合', original: "Girls' Love", source: 'bangumi' }),
    Object.freeze({ name: '自定义标签', original: 'Provider Custom Tag', source: 'vndb' })
  ])
  const before = JSON.stringify(tags)

  assert.equal(bundle.getTagDisplayName(tags[0], true), '百合')
  assert.equal(bundle.getTagDisplayName(tags[1], true), '百合')
  assert.equal(bundle.getTagDisplayName(tags[2], true), '自定义标签')
  assert.equal(bundle.getTagDisplayName(tags[0], false), 'Yuri')
  assert.equal(bundle.getTagDisplayName(tags[1], false), "Girls' Love")
  assert.equal(bundle.getTagDisplayName(tags[2], false), 'Provider Custom Tag')

  bundle.store.gameTagTranslation = false
  await bundle.nextTick()
  bundle.store.gameTagTranslation = true
  await bundle.nextTick()

  assert.equal(bundle.translateTag("Girls' Love"), '百合')
  assert.equal(bundle.translateTag('百合'), '百合')
  assert.equal(JSON.stringify(tags), before)
})

test('game search accepts Chinese labels and original tag names regardless of display preference', async () => {
  globalThis.__localizationPreferenceState = {
    stored: null,
    getThrows: false,
    setThrows: false,
    writeKeys: [],
    writes: [],
    systemDark: false
  }

  const outfile = path.join(tempDir, 'tag-search.mjs')
  await esbuild.build({
    stdin: {
      contents: `
        export { useGameStore } from './src/stores/games'
        export { usePreferencesStore } from './src/stores/preferences'
        export { createPinia, setActivePinia } from 'pinia'
        export { nextTick } from 'vue'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'tag-search.ts'
    },
    banner: {
      js: `
        const preferenceState = globalThis.__localizationPreferenceState
        globalThis.window = {
          localStorage: {
            getItem() { return preferenceState.stored },
            setItem(key) { preferenceState.writeKeys.push(String(key)) }
          },
          matchMedia() { return { matches: preferenceState.systemDark } }
        }
        globalThis.localStorage = globalThis.window.localStorage
        globalThis.document = {
          documentElement: { dataset: {}, style: {} },
          createElement() { return {} }
        }
      `
    },
    bundle: true,
    format: 'esm',
    logLevel: 'silent',
    outfile,
    platform: 'node',
    plugins: [gameApiStubPlugin(), toolsApiStubPlugin()],
    target: 'node18'
  })

  const bundle = await import(`${pathToFileURL(outfile).href}?test=tag-search`)
  bundle.setActivePinia(bundle.createPinia())
  const games = bundle.useGameStore()
  const preferences = bundle.usePreferencesStore()
  const timestamp = Date.UTC(2026, 0, 1)
  games.ingest({
    version: 1,
    revision: 1,
    gameRevisions: { 'game-1': 1 },
    games: [{
      id: 'game-1',
      title: 'Test game',
      originalTitle: '',
      executable: '',
      workingDir: '',
      description: '',
      developer: '',
      releaseDate: '',
      coverPath: '',
      backgroundPath: '',
      tags: [{ name: '百合', original: 'Yuri', source: 'vndb' }],
      favorite: false,
      status: 'unplayed',
      addedAt: timestamp,
      updatedAt: timestamp,
      metadataSource: '',
      metadataId: '',
      totalPlaySeconds: 0,
      launchCount: 0,
      lastPlayedAt: null
    }],
    sessions: [],
    activeGameIds: [],
    dataDir: ''
  })
  const canonicalTags = JSON.stringify(games.games[0].tags)

  for (const keyword of ['百合', 'Yuri']) {
    games.keyword = keyword
    assert.equal(games.filteredGames.length, 1)
    preferences.gameTagTranslation = false
    await bundle.nextTick()
    assert.equal(games.filteredGames.length, 1)
    preferences.gameTagTranslation = true
    await bundle.nextTick()
  }
  assert.equal(JSON.stringify(games.games[0].tags), canonicalTags)
})
