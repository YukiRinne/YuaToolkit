import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, afterEach, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = fileURLToPath(new URL('../', import.meta.url))
const require = createRequire(import.meta.url)
const esbuild = createRequire(require.resolve('vite'))('esbuild')
const dir = mkdtempSync(path.join(tmpdir(), 'yua-game-api-'))
after(() => rmSync(dir, { recursive: true, force: true }))
const outfile = path.join(dir, 'api.mjs')
await esbuild.build({
  stdin: {
    contents: "export * from './src/api/games'; export { calls, reply } from '@tauri-apps/api/core'",
    loader: 'ts', resolveDir: root
  },
  bundle: true, platform: 'node', format: 'esm', target: 'node18', outfile,
  plugins: [{
    name: 'game-ipc',
    setup(build) {
      build.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({ path: 'ipc', namespace: 'stub' }))
      build.onLoad({ filter: /.*/, namespace: 'stub' }, () => ({
        contents: [
          'export const calls = []',
          'export function isTauri() { return !!globalThis.window?.__TAURI_INTERNALS__ }',
          'let result',
          'export function reply(value) { result = value }',
          'export function convertFileSrc(value) { return value }',
          'export async function invoke(command, args) { calls.push({ command, args }); return result }'
        ].join('\n')
      }))
    }
  }]
})
const api = await import(pathToFileURL(outfile).href)
const previous = globalThis.window
afterEach(() => {
  if (previous === undefined) delete globalThis.window
  else globalThis.window = previous
  api.calls.length = 0
  api.reply(undefined)
})

const candidate = {
  source: 'vndb', sourceId: 'v42', title: 'Matched', originalTitle: '', description: '',
  developer: '', releaseDate: '', coverUrl: '', backgroundUrl: '', tags: [], imageUrls: [], score: null
}

function inBrowser(snapshot) {
  const storage = { raw: snapshot ? JSON.stringify(snapshot) : null, writes: 0 }
  globalThis.window = { localStorage: {
    getItem(key) {
      assert.equal(key, 'yua-toolkit.game-library.v1')
      return storage.raw
    },
    setItem(key, value) {
      assert.equal(key, 'yua-toolkit.game-library.v1')
      storage.raw = value
      storage.writes += 1
    }
  } }
  return storage
}

test('desktop IPC distinguishes a full read from an unchanged poll and targets searches and writes', async () => {
  globalThis.window = { __TAURI_INTERNALS__: {} }
  const snapshot = api.createDemoLibrary()
  const id = snapshot.games[0].id
  api.reply(null)
  await assert.rejects(api.getGameLibrary(), /snapshot/)
  assert.equal(await api.getGameLibrary(1), null)
  api.reply(snapshot)
  assert.deepEqual(await api.getGameLibrary(0), snapshot)
  api.reply({ query: 'test', candidates: [candidate], warnings: [] })
  await api.searchGameMetadata('test', 'all', id)
  await api.searchGameMetadata('test', 'vndb')
  await api.searchImportGameMetadata(id)
  api.reply(snapshot)
  await api.applyGameMetadata(id, candidate, 1)
  assert.deepEqual(api.calls, [
    { command: 'get_game_library', args: undefined },
    { command: 'get_game_library', args: { sinceRevision: 1 } },
    { command: 'get_game_library', args: { sinceRevision: 0 } },
    { command: 'search_game_metadata', args: { query: 'test', source: 'all', gameId: id } },
    { command: 'search_game_metadata', args: { query: 'test', source: 'vndb' } },
    { command: 'search_import_game_metadata', args: { id } },
    { command: 'apply_game_metadata', args: { id, candidate, expectedRevision: 1 } }
  ])
})

test('invalid revisions and malformed source IDs never reach IPC', async () => {
  globalThis.window = { __TAURI_INTERNALS__: {} }
  await assert.rejects(api.applyGameMetadata('a', candidate), /revision/)
  for (const revision of [null, '1', -1, 0.5, NaN, Infinity, Number.MAX_SAFE_INTEGER + 1]) {
    await assert.rejects(api.getGameLibrary(revision), /revision/)
    await assert.rejects(api.applyGameMetadata('a', candidate, revision), /revision/)
  }
  for (const sourceId of ['v0', '42', 'v-2', 'v18446744073709551616']) {
    await assert.rejects(api.applyGameMetadata('a', { ...candidate, sourceId }, 1), /sourceId/)
  }
  await assert.rejects(api.searchGameMetadata('test', 'all', ' '), /game id/)
  await assert.rejects(api.addPlayRecord('a', 100, 0), /正整数/)
  assert.deepEqual(api.calls, [])
})

test('IPC rejects missing, extra, unsafe and future game revisions and duplicate imported IDs', async () => {
  globalThis.window = { __TAURI_INTERNALS__: {} }
  const snapshot = api.createDemoLibrary()
  const { gameRevisions, games } = snapshot
  const id = games[0].id
  for (const map of [undefined, {}, { ...gameRevisions, missing: 1 },
    ...[-1, 1.2, NaN, 2].map(value => ({ ...gameRevisions, [id]: value }))]) {
    api.reply({ ...snapshot, gameRevisions: map })
    await assert.rejects(api.getGameLibrary(), /gameRevisions/)
  }
  api.reply({ ...snapshot, revision: undefined })
  await assert.rejects(api.getGameLibrary(), /revision/)
  api.reply({ library: snapshot, addedIds: [id, id], skipped: 0 })
  await assert.rejects(api.importGames(['game.exe'], false), /duplicate/)
  const copy = api.cloneLibrarySnapshot(snapshot)
  copy.gameRevisions[id] = 0
  copy.games[0].tags[0].name = 'changed'
  assert.equal(snapshot.gameRevisions[id], 1)
  assert.notEqual(snapshot.games[0].tags[0].name, 'changed')
})

test('legacy v1 browser data gets revisions in memory only, preserving read-only and malformed storage', async () => {
  const snapshot = api.createDemoLibrary()
  const { revision, gameRevisions, ...legacy } = snapshot
  const storage = inBrowser(legacy)
  assert.deepEqual(await api.getGameLibrary(), snapshot)
  assert.equal(await api.getGameLibrary(1), null)
  assert.equal(storage.raw, JSON.stringify(legacy))
  const id = legacy.games[0].id
  for (const malformed of [{ ...legacy, revision }, { ...legacy, gameRevisions },
    { ...legacy, gameRevisions, revision: -1 }]) {
    storage.raw = JSON.stringify(malformed)
    await assert.rejects(api.getGameLibrary(1), /损坏/)
    assert.throws(() => api.saveBrowserLibrary(snapshot), /损坏/)
  }
  storage.raw = JSON.stringify({ ...legacy, readOnlyReason: '只读' })
  assert.equal((await api.getGameLibrary()).readOnlyReason, '只读')
  await assert.rejects(api.updateGame(id, { favorite: false }), /只读/)
  assert.throws(() => api.saveBrowserLibrary(snapshot), /只读/)
  assert.equal(storage.writes, 0)
  storage.raw = JSON.stringify(legacy)
  await api.updateGame(id, { favorite: false })
  assert.equal(JSON.parse(storage.raw).gameRevisions[id], 2)
})

test('browser edits invalidate only their game while record changes affect only the library revision', async () => {
  const initial = api.createDemoLibrary()
  const storage = inBrowser(initial)
  const [a, b] = initial.games
  const edited = await api.updateGame(a.id, { status: 'finished' })
  assert.equal(edited.revision, 2)
  assert.equal(edited.gameRevisions[a.id], 2)
  assert.equal(edited.gameRevisions[b.id], 1)
  await assert.rejects(api.applyGameMetadata(a.id, candidate, 1), /重新搜索/)
  assert.equal(storage.writes, 1)
  const start = Date.now() - 60_000
  const manual = await api.addPlayRecord(b.id, start, 60)
  assert.equal(manual.revision, 3)
  assert.deepEqual(manual.gameRevisions, edited.gameRevisions)
  assert.equal(manual.games[1].launchCount, b.launchCount)
  assert.equal(manual.games[1].lastPlayedAt, start)
  assert.equal(manual.games[1].totalPlaySeconds, b.totalPlaySeconds + 60)
  const removed = await api.deletePlayRecord(manual.sessions.at(-1).id)
  assert.equal(removed.revision, 4)
  assert.deepEqual(removed.games[1], b)
  const applied = await api.applyGameMetadata(b.id, candidate, 1)
  assert.equal(applied.gameRevisions[b.id], 5)
  assert.equal(applied.games[1].title, candidate.title)
  await assert.rejects(api.applyGameMetadata(b.id, candidate, 1), /重新搜索/)
  const without = await api.removeGame(b.id)
  assert.equal(without.revision, 6)
  assert.equal(Object.hasOwn(without.gameRevisions, b.id), false)
  assert.equal(await api.getGameLibrary(6), null)
  assert.deepEqual(await api.getGameLibrary(5), without)
})

test('replacing the demo rejects stale saves and retires same-ID candidates even after removal', async () => {
  const storage = inBrowser()
  const demo = api.createDemoLibrary()
  const id = demo.games[0].id
  assert.equal(await api.getGameLibrary(1), null)
  assert.equal(api.saveBrowserLibrary(demo, 1), true)
  assert.equal(demo.revision, 1)
  const first = await api.getGameLibrary()
  assert.equal(first.gameRevisions[id], 2)
  await api.removeGame(id)
  assert.throws(() => api.saveBrowserLibrary(demo, first.revision), /刷新/)
  assert.equal(api.saveBrowserLibrary(demo, 3), true)
  assert.equal((await api.getGameLibrary()).gameRevisions[id], 4)
  await assert.rejects(api.applyGameMetadata(id, candidate, first.gameRevisions[id]), /重新搜索/)
  assert.equal(storage.writes, 3)
})

test('game revisions use own properties even for IDs matching object properties', async () => {
  const { games, version, dataDir } = api.createDemoLibrary()
  const ids = ['__proto__', 'constructor', 'toString']
  inBrowser({ version, dataDir, activeGameIds: [], sessions: [], games: games.map((game, i) => ({ ...game, id: ids[i] })) })
  const initial = api.cloneLibrarySnapshot(await api.getGameLibrary())
  for (const id of ids) assert.equal(initial.gameRevisions[id], 1)
  const changed = await api.applyGameMetadata('__proto__', candidate, 1)
  assert.equal(changed.gameRevisions.__proto__, 2)
  assert.equal(changed.gameRevisions.constructor, 1)
  assert.equal(Object.hasOwn((await api.removeGame('__proto__')).gameRevisions, '__proto__'), false)
})
