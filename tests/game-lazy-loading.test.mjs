import assert from 'node:assert/strict'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { build } from 'vite'

test('the workbench loads the game store and both tag dictionaries only on demand', async () => {
  const { output } = await build({
    root: fileURLToPath(new URL('../', import.meta.url)),
    logLevel: 'error',
    build: {
      write: false,
      minify: false,
      // Only the app's import graph matters. Skip bundling UI and desktop dependencies.
      rollupOptions: {
        external: id => ['vue', 'pinia', 'naive-ui'].includes(id) || id.startsWith('@tauri-apps/')
      }
    }
  })
  const chunks = output.filter(item => item.type === 'chunk')
  const html = output.find(item => item.fileName === 'index.html').source
  const initial = new Set(chunks.filter(chunk => chunk.isEntry))
  for (const chunk of initial) {
    for (const filename of chunk.imports) {
      const dependency = chunks.find(item => item.fileName === filename)
      if (dependency) initial.add(dependency)
    }
  }
  for (const module of ['/src/stores/games.ts', '/src/data/game-tags.zh-CN.json', '/src/data/vndb-tags.zh-CN.json']) {
    const owner = chunks.find(chunk => chunk.moduleIds.some(id => id.endsWith(module)))
    assert.ok(owner, 'Missing game module ' + module)
    assert.equal(initial.has(owner), false, 'Static dependency ' + module)
    assert.equal(html.includes(owner.fileName), false, 'Preloaded dependency ' + module)
  }
})
