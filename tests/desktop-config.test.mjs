import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const read = name => readFileSync(new URL('../' + name, import.meta.url), 'utf8')
const config = JSON.parse(read('src-tauri/tauri.conf.json'))
const main = read('src-tauri/src/main.rs')

test('desktop and portable builds use the same identity and version as the UI', () => {
  const pkg = JSON.parse(read('package.json'))
  const cargo = read('src-tauri/Cargo.toml')
  assert.equal(config.identifier, 'com.yuToolkit.app')
  assert.equal(config.productName, 'YuaToolkit')
  assert.equal(config.mainBinaryName, config.productName)
  assert.equal(config.version, pkg.version)
  assert.equal(cargo.match(/^version\s*=\s*"([^"]+)"/m)?.[1], pkg.version)
  assert.equal(config.build.frontendDist, '../dist')
})

test('the capability covers exactly the registered workbench commands', () => {
  const capability = JSON.parse(read('src-tauri/capabilities/main.json'))
  const { permission } = JSON.parse(read('src-tauri/permissions/workbench.json'))
  assert.deepEqual(config.app.security.capabilities, [capability.identifier])
  assert.equal(capability.local, true)
  assert.equal(capability.remote, undefined)
  assert.deepEqual(capability.windows, ['main'])
  assert.deepEqual(capability.permissions.toSorted(), permission.map(item => item.identifier).sort())
  const handler = main.match(/tauri::generate_handler!\[([^\]]+)\]/)[1]
  const commands = handler.split(',').map(name => name.trim()).filter(Boolean).sort()
  assert.deepEqual(permission.flatMap(group => group.commands.allow).sort(), commands)
  const declared = [...(main + read('src-tauri/src/games.rs')).matchAll(
    /#\[tauri::command\]\s+(?:pub\s+)?(?:async\s+)?fn\s+(\w+)/g
  )].map(match => match[1]).sort()
  assert.deepEqual(commands, declared)
})

test('manual WebView2 creation preserves the v1 origin and scopes file access dynamically', () => {
  assert.deepEqual(config.app.windows, [])
  assert.match(main, /\.use_https_scheme\(true\)/)
  assert.match(main, /\.data_directory\(/)
  const security = config.app.security
  assert.deepEqual(security.assetProtocol, { enable: true, scope: [] })
  for (const csp of [security.csp, security.devCsp]) {
    assert.match(csp, /connect-src [^;]*https:\/\/ipc\.localhost/)
    assert.match(csp, /img-src [^;]*https:\/\/asset\.localhost/)
  }
})
