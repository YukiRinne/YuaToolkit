import assert from 'node:assert/strict'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath, pathToFileURL } from 'node:url'

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const tempDir = mkdtempSync(path.join(tmpdir(), 'yua-game-tags-test-'))
const require = createRequire(import.meta.url)
const viteEntry = require.resolve('vite')
const esbuildEntry = require.resolve('esbuild', { paths: [path.dirname(viteEntry)] })
const esbuild = await import(pathToFileURL(esbuildEntry).href)

async function importLibrary(name, plugins = []) {
  const outfile = path.join(tempDir, `${name}.mjs`)
  await esbuild.build({
    entryPoints: [path.join(root, 'src', 'utils', 'game-library.ts')],
    bundle: true,
    format: 'esm',
    logLevel: 'silent',
    outfile,
    platform: 'node',
    target: 'node18',
    plugins
  })
  return import(`${pathToFileURL(outfile).href}?test=${name}`)
}

function glossaryFixturePlugin(vndbTags, curatedTags) {
  return {
    name: 'glossary-fixture',
    setup(build) {
      build.onResolve(
        { filter: /(?:vndb-tags|game-tags)\.zh-CN\.json$/ },
        args => ({ path: args.path, namespace: 'glossary-fixture' })
      )
      build.onLoad(
        { filter: /.*/, namespace: 'glossary-fixture' },
        args => ({
          contents: JSON.stringify(
            args.path.includes('vndb-tags') ? vndbTags : curatedTags
          ),
          loader: 'json'
        })
      )
    }
  }
}

after(() => {
  rmSync(tempDir, { recursive: true, force: true })
})

test('imports the verified 5,438-entry dictionary with curated overrides', async () => {
  const dictionary = JSON.parse(
    readFileSync(path.join(root, 'src', 'data', 'vndb-tags.zh-CN.json'), 'utf8')
  )
  const stringEntries = Object.entries(dictionary).filter(
    ([key, value]) => key !== '_attribution' && typeof value === 'string'
  )

  assert.equal(stringEntries.length, 5438)
  assert.equal(dictionary._attribution.author, 'rui li 2')
  assert.deepEqual(dictionary._attribution.verified_original_script, {
    author: 'aotmd',
    license: 'MIT',
    version: '5.0.0',
    verified_file: '.preview/ReinaManager-reference/VNDBTranslatorLib_.js',
    verification: 'All 5438 string terms are identical to the verified script text; missing 0, different 0.',
    audit_report: '.preview/reina-dictionary-audit.json'
  })

  const library = await importLibrary('actual-glossary')
  assert.equal(dictionary.Protagonist, '主人公')
  assert.equal(dictionary.School, '学校')
  assert.equal(library.translateTag('Protagonist'), '主人公')
  assert.equal(library.translateTag('School'), '校园')
})

test('normalizes tag names and keeps unknown originals unchanged', async () => {
  const library = await importLibrary('actual-normalization')

  assert.equal(library.translateTag('Ｐｒｏｔａｇｏｎｉｓｔ'), '主人公')
  assert.equal(library.translateTag('  PROTAGONIST\t'), '主人公')
  assert.equal(library.translateTag('protagonist_with-a_face'), '有立绘的主角')
  assert.equal(library.translateTag('NTR'), '牛头人')
  assert.equal(library.translateTag('Provider Custom Tag'), 'Provider Custom Tag')
  assert.equal(library.translateTag(''), '')
})

test('filters underscore metadata and non-string dictionary values', async () => {
  const library = await importLibrary('metadata-filter', [
    glossaryFixturePlugin(
      {
        _attribution: { license: 'MIT' },
        _metadata: ['fixture metadata'],
        'Fixture Tag': '测试标签',
        'Number Tag': 7,
        'Object Tag': { translation: 'ignored' },
        'Null Tag': null,
        'Blank Tag': '   ',
        _metadata_string: 'ignored'
      },
      {
        tags: {
          _curated_metadata: { translation: 'ignored' },
          'Fixture Tag': '精选标签',
          'Boolean Tag': false
        }
      }
    )
  ])

  assert.equal(library.translateTag('Fixture Tag'), '精选标签')
  assert.equal(library.translateTag('_attribution'), '_attribution')
  assert.equal(library.translateTag('_metadata'), '_metadata')
  assert.equal(library.translateTag('_curated_metadata'), '_curated_metadata')
  assert.equal(library.translateTag('Number Tag'), 'Number Tag')
  assert.equal(library.translateTag('Object Tag'), 'Object Tag')
  assert.equal(library.translateTag('Null Tag'), 'Null Tag')
  assert.equal(library.translateTag('Boolean Tag'), 'Boolean Tag')
  assert.equal(library.translateTag('Blank Tag'), 'Blank Tag')
  assert.equal(library.translateTag('_metadata_string'), '_metadata_string')
})

test('frontend and backend share canonical alias regression cases', async () => {
  const cases = JSON.parse(readFileSync(path.join(root, 'tests', 'fixtures', 'game-tag-localization.json'), 'utf8'))
  const library = await importLibrary('canonical-aliases')
  for (const { input, expected } of cases) {
    assert.equal(library.translateTag(input), expected, input)
    assert.equal(library.getTagDisplayName({ name: input }), expected, input)
  }
})

test('legacy tags prefer the original word and canonical display can toggle', async () => {
  const library = await importLibrary('display-names')
  const legacyTag = { name: '百合', original: 'Yuri' }
  const unknownOriginalTag = { name: '本地标签', original: 'Provider Custom Tag' }
  const chineseOnlyTag = { name: '男主角' }

  assert.equal(library.getTagOriginalName('Yuri'), 'Yuri')
  assert.equal(library.getTagOriginalName(legacyTag), 'Yuri')
  assert.equal(library.getTagOriginalName(chineseOnlyTag), '男主角')

  assert.equal(library.getTagDisplayName('Yuri'), '百合')
  assert.equal(library.getTagDisplayName('Yuri', false), 'Yuri')
  assert.equal(library.getTagDisplayName(legacyTag), '百合')
  assert.equal(library.getTagDisplayName(legacyTag, false), 'Yuri')
  assert.equal(library.getTagDisplayName(unknownOriginalTag), '本地标签')
  assert.equal(library.getTagDisplayName(unknownOriginalTag, false), 'Provider Custom Tag')
  assert.equal(library.getTagDisplayName(chineseOnlyTag), '男主角')
  assert.equal(library.getTagDisplayName(chineseOnlyTag, false), '男主角')
})
