import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const tempDir = mkdtempSync(path.join(tmpdir(), 'yua-toolkit-test-'))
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

function storeApiStubPlugin() {
  return {
    name: 'store-api-stub',
    setup(build) {
      build.onResolve({ filter: /^(?:\.\.\/api\/tools|\.\/src\/api\/tools)$/ }, () => ({
        path: 'tools-api',
        namespace: 'test-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'test-stub' }, () => ({
        loader: 'js',
        contents: `
          let calls = 0
          let pending = []

          export function listTools() {
            calls += 1
            return new Promise((resolve, reject) => {
              pending.push({ resolve, reject })
            })
          }

          export const apiTest = {
            calls: () => calls,
            resolve(tools) {
              const current = pending
              pending = []
              for (const entry of current) entry.resolve(tools)
            },
            reject(error) {
              const current = pending
              pending = []
              for (const entry of current) entry.reject(error)
            }
          }
        `
      }))
    }
  }
}

function tauriStubPlugin() {
  return {
    name: 'tauri-stub',
    setup(build) {
      build.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({
        path: 'tauri-api',
        namespace: 'test-stub'
      }))
      build.onLoad({ filter: /.*/, namespace: 'test-stub' }, () => ({
        loader: 'js',
        contents: `
          export function isTauri() { return !!globalThis.window?.__TAURI_INTERNALS__ }
          export async function invoke(command, args) {
            if (globalThis.window?.__TAURI_INTERNALS__?.invoke) return window.__TAURI_INTERNALS__.invoke(command, args)
            throw new Error('unexpected Tauri invoke')
          }
          export function convertFileSrc(value) {
            return value
          }
        `
      }))
    }
  }
}

after(() => {
  rmSync(tempDir, { recursive: true, force: true })
})

test('concurrent refresh calls share one request and one loading state', async () => {
  const storeBundle = await importBundle('store-state', {
    stdin: {
      contents: `
        export { useToolStore } from './src/stores/tools'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/tools'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'store-test-entry.ts'
    },
    plugins: [storeApiStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useToolStore()
  const callsBefore = storeBundle.apiTest.calls()

  const first = store.refresh()
  const second = store.refresh()

  assert.equal(store.loading, true)
  assert.equal(storeBundle.apiTest.calls(), callsBefore + 1)

  const tools = [{ id: 'one', name: 'One' }]
  storeBundle.apiTest.resolve(tools)

  assert.deepEqual(await Promise.all([first, second]), [true, true])
  assert.equal(store.loading, false)
  assert.deepEqual(store.tools, tools)
  assert.equal(store.error, '')
})

test('refresh reports failure and clears loading without claiming success', async () => {
  const storeBundle = await importBundle('store-failure', {
    stdin: {
      contents: `
        export { useToolStore } from './src/stores/tools'
        export { createPinia, setActivePinia } from 'pinia'
        export { apiTest } from './src/api/tools'
      `,
      loader: 'ts',
      resolveDir: root,
      sourcefile: 'store-failure-test-entry.ts'
    },
    plugins: [storeApiStubPlugin()]
  })

  storeBundle.setActivePinia(storeBundle.createPinia())
  const store = storeBundle.useToolStore()
  const knownTools = [{ id: 'one', name: 'Known tool' }]
  const initial = store.refresh()
  storeBundle.apiTest.resolve(knownTools)
  assert.equal(await initial, true)
  const pending = store.refresh()

  storeBundle.apiTest.reject(new Error('scan failed'))

  assert.equal(await pending, false)
  assert.equal(store.loading, false)
  assert.equal(store.error, 'scan failed')
  assert.deepEqual(store.tools, knownTools)
  const retried = store.refresh()
  storeBundle.apiTest.resolve([{ id: 'two', name: 'Recovered tool' }])
  assert.equal(await retried, true)
  assert.equal(store.error, '')
  assert.equal(store.tools[0].id, 'two')
})

test('browser mock matches all bundled manifests and isolates mutable data', async () => {
  const api = await importBundle('tools-api', {
    entryPoints: [path.join(root, 'src', 'api', 'tools.ts')],
    plugins: [tauriStubPlugin()]
  })

  const first = await api.listTools()
  const second = await api.listTools()

  assert.notStrictEqual(first, second)
  assert.notStrictEqual(first[0], second[0])
  assert.notStrictEqual(first[0].args, second[0].args)
  assert.notStrictEqual(first[0].missing, second[0].missing)

  first[0].args.push('mutated')
  first[0].missing.push('mutated')
  first[0].source = 'user'
  first.pop()

  const clean = await api.listTools()
  const manifests = readdirSync(path.join(root, 'tools'), { withFileTypes: true })
    .filter(entry => entry.isDirectory())
    .map(entry => JSON.parse(readFileSync(path.join(root, 'tools', entry.name, 'tool.json'), 'utf8')))
    .filter(manifest => manifest.enabled !== false)
  assert.deepEqual(clean.map(tool => tool.id).sort(), manifests.map(manifest => manifest.id).sort())
  assert.deepEqual(clean[0].args, [])
  assert.equal(clean[0].source, 'builtin')

  for (const tool of clean) {
    const manifest = JSON.parse(
      readFileSync(path.join(root, 'tools', tool.id, 'tool.json'), 'utf8')
    )
    assert.equal(tool.id, manifest.id)
    assert.equal(tool.name, manifest.name)
    assert.equal(tool.category, manifest.category)
    assert.equal(tool.description, manifest.description)
    assert.equal(tool.version, manifest.version)
    assert.equal(tool.executable, manifest.executable)
    assert.equal(tool.source, 'builtin')
    assert.equal(tool.dir, `tools/${tool.id}`)
    const workingDir = manifest.workingDir && manifest.workingDir !== '.' ? `${tool.dir}/${manifest.workingDir}` : tool.dir
    assert.equal(tool.working_dir, workingDir)
  }
})

test('desktop tool actions use the displayed revision and never accept a replacement path from the UI', async t => {
  const api = await importBundle('tool-actions', {
    entryPoints: [path.join(root, 'src/api/tools.ts')], plugins: [tauriStubPlugin()]
  })
  const previous = globalThis.window
  t.after(() => { if (previous === undefined) delete globalThis.window; else globalThis.window = previous })
  const calls = []
  globalThis.window = { __TAURI_INTERNALS__: { invoke: (name, args) => calls.push([name, args]) } }
  const ref = { id: 'sample', revision: 'abc' }
  await api.launchTool({ ...ref, executable: 'other.exe', args: ['changed'] })
  await api.revealTool({ ...ref, dir: 'other' })
  await assert.rejects(api.launchTool({ id: 'sample' }), /重新扫描/)
  await assert.rejects(api.revealTool({ ...ref, revision: '' }), /重新扫描/)
  assert.deepEqual(calls, [['launch_tool', ref], ['reveal_tool', ref]])
})

test('image icon filenames fall back to text instead of exposing filenames', async () => {
  const types = await importBundle('tool-types', {
    entryPoints: [path.join(root, 'src', 'types', 'tool.ts')]
  })

  assert.equal(
    types.toolIconText({
      icon: 'logo.tiff',
      icon_path: 'C:\\icons\\logo.tiff',
      name: 'Sample Tool'
    }),
    'S'
  )
  assert.equal(
    types.toolIconText({
      icon: 'C:\\icons\\logo.PNG?cache=1',
      icon_path: 'C:\\icons\\logo.PNG',
      name: 'Sample Tool'
    }),
    'S'
  )
  assert.equal(
    types.toolIconText({ icon: 'BOX', icon_path: null, name: 'Sample Tool' }),
    'BOX'
  )
  assert.equal(types.toolIconText({ icon: '', icon_path: null, name: '🎨 Sample' }), '🎨')
  assert.equal(types.toolIconText({ icon: '', icon_path: null, name: '  ' }), '?')
})
