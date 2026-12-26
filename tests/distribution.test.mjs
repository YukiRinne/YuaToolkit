import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { test } from 'node:test'
import { stageDistribution } from '../scripts/distribution.mjs'

const project = path.resolve(import.meta.dirname, '..')
const sha = bytes => createHash('sha256').update(bytes).digest('hex')
const list = directory => readdirSync(directory, { recursive: true, withFileTypes: true })
  .filter(item => item.isFile())
  .map(item => path.relative(directory, path.join(item.parentPath, item.name)).split(path.sep).join('/')).sort()

function fixture(t) {
  const root = mkdtempSync(path.join(tmpdir(), 'yua-package-'))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  for (const dir of ['packaging', 'public']) cpSync(path.join(project, dir), path.join(root, dir), { recursive: true })
  writeFileSync(path.join(root, 'public', 'local.cache'), 'must not be embedded')
  const destination = path.join(root, 'portable')
  const publicDir = path.join(root, 'web')
  const toolManifest = path.join(root, 'packaging/tools.json')
  const run = full => stageDistribution({ root, destination, publicDir, version: '1.2.3', architecture: 'x64', toolManifest: full ? toolManifest : undefined })
  function sample(change = () => {}) {
    const folder = path.join(root, 'tools', 'sample')
    mkdirSync(path.join(folder, 'bin'), { recursive: true })
    const manifest = { id: 'sample', version: '1.0', name: '本地样例', executable: 'bin/sample.exe', workingDir: 'bin', icon: 'icon.png' }
    const approved = { 'tool.json': JSON.stringify(manifest), 'bin/sample.exe': 'example', 'bin/shared.dll': 'dependency', 'icon.png': 'icon', 'LICENSE.txt': 'sample license' }
    const entry = { id: manifest.id, version: manifest.version, source: 'fixture', author: 'QA', license: 'MIT', licenseFile: 'LICENSE.txt',
      files: Object.entries(approved).map(([path, data]) => ({ path, sha256: sha(data) })) }
    for (const [name, data] of Object.entries({ ...approved, 'cache.log': 'private', 'unlisted.exe': 'not in manifest' })) writeFileSync(path.join(folder, name), data)
    change(entry, folder)
    writeFileSync(toolManifest, JSON.stringify({ schemaVersion: 1, tools: [entry] }))
  }
  return { root, run, sample, destination, publicDir }
}

test('base distribution works without local tool files and only embeds approved public assets', t => {
  const { run, destination, publicDir } = fixture(t)
  const { inventory, resources } = run(false)
  assert.equal(inventory.edition, 'base')
  assert.deepEqual(inventory.tools, [])
  assert.equal(inventory.files.length, 3)
  assert.deepEqual(list(destination), Object.values(resources).sort())
  assert.deepEqual(list(publicDir), ['brand/yuatoolkit.png', 'favicon.png', ...inventory.files.map(file => file.path)].sort())
  assert.ok(!list(destination).some(file => file.startsWith('tools/')))
  const config = JSON.parse(readFileSync(path.join(project, 'src-tauri/tauri.conf.json')))
  const defaults = config.bundle.resources
  assert.deepEqual(defaults.toSorted(), inventory.files.map(file => '../public/' + file.path).sort())
})

test('Tauri 2 receives individual file destinations for root and nested installer resources', t => {
  const { root, destination, publicDir, sample } = fixture(t)
  sample()
  const override = path.join(root, 'tauri.release.json')
  execFileSync(process.execPath, [path.join(project, 'scripts/distribution.mjs'), destination, publicDir,
    override, '1.2.3', 'x64', path.join(root, 'packaging/tools.json')], { cwd: root })
  const resources = Object.fromEntries(list(destination).map(name => ['../portable/' + name, name]))
  assert.equal(resources['../portable/README.txt'], 'README.txt')
  assert.equal(resources['../portable/tools/sample/bin/shared.dll'], 'tools/sample/bin/shared.dll')
  assert.deepEqual(JSON.parse(readFileSync(override)), { bundle: { resources } })
})

test('full distribution reports all unapproved tools and never falls back to an incomplete bundle', t => {
  const { run } = fixture(t)
  assert.throws(() => run(true), /assetstudio[\s\S]*garbro-mod[\s\S]*yua-extract/)
})

test('approved tools use identical files for ZIP and installer and exclude extra binaries and caches', t => {
  const { run, sample, destination, root } = fixture(t)
  sample()
  const { inventory, resources } = run(true)
  assert.equal(inventory.edition, 'full')
  assert.deepEqual(inventory.tools.map(tool => tool.id), ['sample'])
  assert.match(readFileSync(path.join(destination, 'README.txt'), 'utf8'), /本地样例 1\.0/)
  assert.deepEqual(list(destination), Object.values(resources).sort())
  assert.ok(!list(destination).some(file => /cache|unlisted/.test(file)))
  assert.equal(inventory.files.length, 8)
  for (const file of inventory.files) {
    assert.ok(file.source && file.license && file.author)
    assert.equal(sha(readFileSync(path.join(destination, file.path))), file.sha256)
  }
  for (const [from, to] of Object.entries(resources)) {
    assert.equal(path.resolve(root, 'src-tauri', from), path.join(destination, to))
  }
})

for (const [problem, change, message] of [
  ['missing executable', (_, folder) => rmSync(path.join(folder, 'bin/sample.exe')), /ENOENT/],
  ['changed dependency', (_, folder) => writeFileSync(path.join(folder, 'bin/shared.dll'), 'modified'), /SHA-256/],
  ['missing icon', tool => { tool.files = tool.files.filter(f => f.path !== 'icon.png') }, /missing an approved file/],
  ['missing provenance', tool => { delete tool.author }, /requires author/],
  ['missing license file', tool => { tool.licenseFile = 'absent' }, /missing an approved file/],
  ['different version', tool => { tool.version = '0.9' }, /version/],
  ['path traversal', tool => { tool.files[0].path = '../outside' }, /Invalid distribution path/],
  ['cached runtime data', tool => { tool.files[0].path = '.runtime-temp/out' }, /Invalid distribution path/],
  ['duplicate files', tool => { tool.files.push(tool.files[0]) }, /Duplicate distribution path/]
]) {
  test('full distribution rejects ' + problem, t => {
    const { run, sample } = fixture(t)
    sample(change)
    assert.throws(() => run(true), message)
  })
}
