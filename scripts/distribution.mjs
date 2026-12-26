import { createHash } from 'node:crypto'
import { lstatSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const sha256 = data => createHash('sha256').update(data).digest('hex')
const json = data => JSON.stringify(data, null, 2) + '\n'
const readJson = file => JSON.parse(readFileSync(file, 'utf8').replace(/^\uFEFF/, ''))
const slash = value => value.split(path.sep).join('/')

function check(condition, message) {
  if (!condition) throw new Error(message)
}

function checkedPath(name) {
  check(typeof name === 'string' && name.split('/').every(part => part &&
    !/[<>:"\\|?*\x00-\x1f]/.test(part) && !/[. ]$/.test(part) &&
    !/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(part) &&
    !/^(?:\.runtime-temp|\.git|webview-data|node_modules)$/i.test(part)), 'Invalid distribution path: ' + name)
  return name
}

function readSource(root, name) {
  let file = root
  for (const part of checkedPath(name).split('/')) {
    file = path.join(file, part)
    check(!lstatSync(file).isSymbolicLink(), 'Linked distribution input: ' + name)
  }
  const relative = path.relative(realpathSync(root), realpathSync(file))
  check(!relative.startsWith('..' + path.sep) && !path.isAbsolute(relative) && lstatSync(file).isFile(), 'Invalid input: ' + name)
  return readFileSync(file)
}

function provenance(item, fallback = {}) {
  const result = {}
  for (const key of ['source', 'author', 'license']) {
    const value = item[key] ?? fallback[key]
    check(typeof value === 'string' && value.trim() && !/^(unknown|tbd|n\/a|pending)$/i.test(value.trim()),
      (item.id ?? item.path) + ' requires ' + key)
    result[key] = value.trim()
  }
  return result
}

function stageTool(root, entry, add) {
  const { id, version, files, licenseFile } = entry
  check(typeof id === 'string' && /^[a-z0-9][a-z0-9._-]*$/i.test(id), 'Invalid tool ID: ' + id)
  const origin = provenance(entry)
  check(typeof version === 'string' && version.trim(), id + ' requires a version')
  check(Array.isArray(files) && files.length, id + ' requires a list of approved files')
  const references = new Set(files.map(item => checkedPath(item.path)))
  const prefix = 'tools/' + checkedPath(id) + '/'
  const requireFile = name => check(references.has(checkedPath(name)), id + ' is missing an approved file: ' + name)
  requireFile('tool.json')
  requireFile(licenseFile)
  const manifestBytes = readSource(root, prefix + 'tool.json')
  const manifest = JSON.parse(manifestBytes.toString('utf8'))
  check(manifest.id === id && manifest.version === version && manifest.enabled !== false, id + ' ID, version or enabled state differs from tool.json')
  check(typeof manifest.name === 'string' && manifest.name.trim(), id + ' requires a display name')
  requireFile(manifest.executable)
  if (manifest.icon && /[.\\/]/.test(manifest.icon)) requireFile(manifest.icon)
  if (manifest.workingDir && manifest.workingDir !== '.') {
    const dir = checkedPath(manifest.workingDir) + '/'
    check(files.some(item => item.path.startsWith(dir)), id + ' has no approved files in ' + dir)
  }
  for (const item of files) {
    const name = prefix + item.path
    const data = item.path === 'tool.json' ? manifestBytes : readSource(root, name)
    check(data.length && sha256(data) === item.sha256, 'Invalid or missing SHA-256 for ' + name)
    add(name, data, provenance(item, origin))
  }
  return { id, version, name: manifest.name, ...origin, licenseFile: prefix + licenseFile }
}

// Both bundle formats consume the same validated bytes. The unfiltered tools
// tree must never be handed to a glob, including in an installer build.
export function stageDistribution({ root, destination, publicDir, version, architecture, toolManifest }) {
  const base = readJson(path.join(root, 'packaging/base.json'))
  check(base.schemaVersion === 1 && base.notices.length && base.assets.length, 'Invalid base manifest')
  const files = []
  const paths = new Set()
  const resources = {}
  function write(dir, name, data) {
    const target = path.join(dir, checkedPath(name))
    mkdirSync(path.dirname(target), { recursive: true })
    writeFileSync(target, data, { flag: 'wx' })
    return target
  }
  function add(name, data, origin) {
    check(!paths.has(name.toLowerCase()), 'Duplicate distribution path: ' + name)
    paths.add(name.toLowerCase())
    const file = write(destination, name, data)
    resources[slash(path.relative(path.join(root, 'src-tauri'), file))] = name
    if (origin) files.push({ path: name, ...origin, bytes: data.length, sha256: sha256(data) })
  }
  for (const item of base.assets) {
    const data = readSource(root, 'public/' + item.path)
    check(sha256(data) === item.sha256, 'Asset SHA-256 mismatch: ' + item.path)
    write(publicDir, item.path, data)
  }
  for (const notice of base.notices) {
    check(notice.path.startsWith('third-party-notices/'), 'Invalid notice path')
    const data = Buffer.from(readSource(root, 'public/' + notice.path).toString('utf8').replaceAll('\r\n', '\n'))
    check(sha256(data) === notice.lfSha256, 'Notice SHA-256 mismatch: ' + notice.path)
    add(notice.path, data, provenance(notice))
    write(publicDir, notice.path, data)
  }
  const tools = []
  if (toolManifest) {
    const plan = readJson(toolManifest)
    check(plan.schemaVersion === 1 && Array.isArray(plan.tools), 'Invalid tool manifest')
    const errors = (plan.excluded ?? []).map(({ id, reason }) => id + ': ' + reason)
    for (const tool of plan.tools) {
      try { tools.push(stageTool(root, tool, add)) }
      catch (error) { errors.push(tool.id + ': ' + error.message) }
    }
    if (!tools.length) errors.push('No approved tools in the full distribution.')
    check(!errors.length, errors.join('\n'))
  }
  const edition = toolManifest ? 'full' : 'base'
  const inventory = { schemaVersion: 1, version, architecture, edition, tools, files }
  const readme = [
    'YuaToolkit ' + version + ' · Windows ' + architecture,
    '', '此版本需要 Microsoft WebView2 Runtime。',
    '在工作台打开工具目录，放入含 tool.json 和程序的工具文件夹后重新扫描。',
    '游戏库和偏好保存在应用数据目录。更换电脑前可在游戏库中导出 .yuagames 备份。',
    '', tools.length ? '随包工具' : '基础包未附带外部工具。',
    ...tools.map(tool => '- ' + tool.name + ' ' + tool.version + ' (' + tool.author + ')'),
    '', '文件来源、许可及校验值见 distribution.json。第三方声明见 third-party-notices。', ''
  ].join('\r\n')
  add('README.txt', Buffer.from('\uFEFF' + readme))
  add('distribution.json', Buffer.from(json(inventory)))
  return { inventory, resources }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [destination, publicDir, override, version, architecture, toolManifest] = process.argv.slice(2)
  try {
    const { resources } = stageDistribution({ root: process.cwd(), destination, publicDir, version, architecture, toolManifest })
    // Tauri 1 appends each source basename to the configured directory.
    const targets = Object.fromEntries(Object.entries(resources).map(([file, target]) => [file, path.posix.dirname(target)]))
    writeFileSync(override, json({ tauri: { bundle: { resources: targets } } }), { flag: 'wx' })
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
