import { convertFileSrc, invoke } from '@tauri-apps/api/tauri'
import type {
  Game,
  GamePatch,
  GameStatus,
  GameTag,
  ImportResult,
  MetadataSearchResult,
  LibrarySnapshot,
  MetadataCandidate,
  PlaySession
} from '../types/game'
import { isTauri } from './tools'

export const BROWSER_LIBRARY_STORAGE_KEY = 'yua-toolkit.game-library.v1'

const GAME_STATUSES = new Set<GameStatus>([
  'unplayed',
  'playing',
  'finished',
  'onhold',
  'dropped'
])
const SESSION_KINDS = new Set<PlaySession['kind']>(['tracked', 'manual'])
const METADATA_SOURCES = new Set<MetadataCandidate['source']>(['bangumi', 'vndb'])
const PATCH_KEYS = new Set<keyof GamePatch>([
  'title',
  'originalTitle',
  'executable',
  'workingDir',
  'description',
  'developer',
  'releaseDate',
  'tags',
  'favorite',
  'status'
])

type UnknownRecord = Record<string, unknown>

function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function invalid(command: string, detail: string): never {
  throw new Error(`${command} returned invalid data: ${detail}`)
}

function requiredString(
  record: UnknownRecord,
  key: string,
  command: string,
  allowEmpty = true
): string {
  const value = record[key]
  if (typeof value !== 'string' || (!allowEmpty && value.trim() === '')) {
    return invalid(command, `${key} must be ${allowEmpty ? 'a string' : 'a non-empty string'}`)
  }
  return value
}

function finiteNumber(
  record: UnknownRecord,
  key: string,
  command: string,
  options: { min?: number; integer?: boolean } = {}
): number {
  const value = record[key]
  if (
    typeof value !== 'number' ||
    !Number.isFinite(value) ||
    (options.integer && !Number.isInteger(value)) ||
    (options.min !== undefined && value < options.min)
  ) {
    return invalid(command, `${key} is outside its expected range`)
  }
  return value
}

function assertGameTag(value: unknown, command: string): asserts value is GameTag {
  if (!isRecord(value)) invalid(command, 'tag must be an object')
  requiredString(value, 'name', command, false)
  if (value.original !== undefined && typeof value.original !== 'string') {
    invalid(command, 'tag.original must be a string')
  }
  if (value.source !== undefined && typeof value.source !== 'string') {
    invalid(command, 'tag.source must be a string')
  }
}

function assertTags(value: unknown, command: string): asserts value is GameTag[] {
  if (!Array.isArray(value)) invalid(command, 'tags must be an array')
  for (const tag of value) assertGameTag(tag, command)
}

function assertGame(value: unknown, command: string): asserts value is Game {
  if (!isRecord(value)) invalid(command, 'game must be an object')
  requiredString(value, 'id', command, false)
  requiredString(value, 'title', command, false)

  for (const key of [
    'originalTitle',
    'executable',
    'workingDir',
    'description',
    'developer',
    'releaseDate',
    'coverPath',
    'backgroundPath',
    'metadataSource',
    'metadataId'
  ]) {
    requiredString(value, key, command)
  }

  assertTags(value.tags, command)
  for (const key of ['descriptionOriginal', 'translationSource']) {
    if (value[key] !== undefined) requiredString(value, key, command)
  }
  if (value.metadataWarnings !== undefined &&
      (!Array.isArray(value.metadataWarnings) || !value.metadataWarnings.every(item => typeof item === 'string'))) {
    invalid(command, 'metadataWarnings must contain strings')
  }
  if (typeof value.favorite !== 'boolean') invalid(command, 'favorite must be a boolean')
  if (typeof value.status !== 'string' || !GAME_STATUSES.has(value.status as GameStatus)) {
    invalid(command, 'status is not recognized')
  }

  for (const key of ['addedAt', 'updatedAt']) {
    finiteNumber(value, key, command, { min: 0, integer: true })
  }
  finiteNumber(value, 'totalPlaySeconds', command, { min: 0 })
  finiteNumber(value, 'launchCount', command, { min: 0, integer: true })

  if (
    value.lastPlayedAt !== null &&
    (typeof value.lastPlayedAt !== 'number' ||
      !Number.isFinite(value.lastPlayedAt) ||
      !Number.isInteger(value.lastPlayedAt) ||
      value.lastPlayedAt < 0)
  ) {
    invalid(command, 'lastPlayedAt must be null or a Unix millisecond timestamp')
  }
}

function assertSession(value: unknown, command: string): asserts value is PlaySession {
  if (!isRecord(value)) invalid(command, 'session must be an object')
  requiredString(value, 'id', command, false)
  requiredString(value, 'gameId', command, false)
  finiteNumber(value, 'startedAt', command, { min: 0, integer: true })
  finiteNumber(value, 'durationSeconds', command, { min: 0 })

  if (
    value.endedAt !== null &&
    (typeof value.endedAt !== 'number' ||
      !Number.isFinite(value.endedAt) ||
      !Number.isInteger(value.endedAt) ||
      value.endedAt < 0)
  ) {
    invalid(command, 'endedAt must be null or a Unix millisecond timestamp')
  }
  if (typeof value.kind !== 'string' || !SESSION_KINDS.has(value.kind as PlaySession['kind'])) {
    invalid(command, 'session kind is not recognized')
  }
  if (typeof value.interrupted !== 'boolean') {
    invalid(command, 'session interrupted must be a boolean')
  }
}

function assertUniqueIds(
  values: string[],
  label: string,
  command: string
): void {
  if (new Set(values).size !== values.length) invalid(command, `${label} contains duplicate ids`)
}

export function assertLibrarySnapshot(
  value: unknown,
  command = 'game library'
): asserts value is LibrarySnapshot {
  if (!isRecord(value)) invalid(command, 'snapshot must be an object')
  if (value.version !== 1) invalid(command, 'version must be 1')
  if (!Array.isArray(value.games)) invalid(command, 'games must be an array')
  if (!Array.isArray(value.sessions)) invalid(command, 'sessions must be an array')
  if (
    !Array.isArray(value.activeGameIds) ||
    !value.activeGameIds.every(id => typeof id === 'string' && id.trim() !== '')
  ) {
    invalid(command, 'activeGameIds must contain non-empty strings')
  }
  requiredString(value, 'dataDir', command)
  if (value.readOnlyReason !== undefined) requiredString(value, 'readOnlyReason', command, false)

  for (const game of value.games) assertGame(game, command)
  for (const session of value.sessions) assertSession(session, command)

  const gameIds = value.games.map(game => (game as Game).id)
  assertUniqueIds(gameIds, 'games', command)
  assertUniqueIds(value.sessions.map(session => (session as PlaySession).id), 'sessions', command)
  assertUniqueIds(value.activeGameIds, 'activeGameIds', command)

  const knownGames = new Set(gameIds)
  const running = new Set(value.activeGameIds)
  for (const session of value.sessions) {
    if (!knownGames.has(session.gameId)) invalid(command, 'sessions contains an unknown game')
    if (session.endedAt !== null) {
      if (session.endedAt < session.startedAt) invalid(command, 'session ends before its start')
    } else if (session.kind !== 'tracked' || !running.delete(session.gameId)) {
      invalid(command, 'invalid or duplicate running session')
    }
  }
  if (running.size) invalid(command, 'activeGameIds contains a game without a running session')
}

export function assertGamePatch(value: unknown, command = 'game patch'): asserts value is GamePatch {
  if (!isRecord(value)) invalid(command, 'patch must be an object')

  for (const key of Object.keys(value)) {
    if (!PATCH_KEYS.has(key as keyof GamePatch)) {
      invalid(command, `${key} cannot be changed through a game patch`)
    }
  }

  for (const key of [
    'title',
    'originalTitle',
    'executable',
    'workingDir',
    'description',
    'developer',
    'releaseDate'
  ] as const) {
    if (key in value) requiredString(value, key, command, key !== 'title')
  }
  if ('tags' in value) assertTags(value.tags, command)
  if ('favorite' in value && typeof value.favorite !== 'boolean') {
    invalid(command, 'favorite must be a boolean')
  }
  if (
    'status' in value &&
    (typeof value.status !== 'string' || !GAME_STATUSES.has(value.status as GameStatus))
  ) {
    invalid(command, 'status is not recognized')
  }
}

function assertMetadataCandidate(
  value: unknown,
  command = 'metadata search'
): asserts value is MetadataCandidate {
  if (!isRecord(value)) invalid(command, 'candidate must be an object')
  if (
    typeof value.source !== 'string' ||
    !METADATA_SOURCES.has(value.source as MetadataCandidate['source'])
  ) {
    invalid(command, 'source must be bangumi or vndb')
  }

  requiredString(value, 'sourceId', command, false)
  requiredString(value, 'title', command, false)
  for (const key of [
    'originalTitle',
    'description',
    'developer',
    'releaseDate',
    'coverUrl',
    'backgroundUrl'
  ]) {
    requiredString(value, key, command)
  }
  assertTags(value.tags, command)
  if (!Array.isArray(value.imageUrls) || !value.imageUrls.every(url => typeof url === 'string')) {
    invalid(command, 'imageUrls must contain strings')
  }
  if (value.aliases !== undefined &&
      (!Array.isArray(value.aliases) || !value.aliases.every(alias => typeof alias === 'string'))) {
    invalid(command, 'aliases must contain strings')
  }
  if (
    value.score !== null &&
    (typeof value.score !== 'number' || !Number.isFinite(value.score))
  ) {
    invalid(command, 'score must be null or a finite number')
  }
}

function assertImportResult(value: unknown): asserts value is ImportResult {
  if (!isRecord(value)) invalid('import_games', 'result must be an object')
  assertLibrarySnapshot(value.library, 'import_games')
  if (!Array.isArray(value.addedIds) || !value.addedIds.every(id => typeof id === 'string')) {
    invalid('import_games', 'addedIds must contain strings')
  }
  if (
    typeof value.skipped !== 'number' ||
    !Number.isInteger(value.skipped) ||
    value.skipped < 0
  ) {
    invalid('import_games', 'skipped must be a non-negative integer')
  }
  const gameIds = new Set(value.library.games.map(game => game.id))
  if (value.addedIds.some(id => !gameIds.has(id))) {
    invalid('import_games', 'addedIds contains an unknown game')
  }
}

export function cloneLibrarySnapshot(snapshot: LibrarySnapshot): LibrarySnapshot {
  assertLibrarySnapshot(snapshot)
  return {
    version: 1,
    games: snapshot.games.map(game => ({
      ...game,
      ...(game.metadataWarnings ? { metadataWarnings: [...game.metadataWarnings] } : {}),
      tags: game.tags.map(tag => ({ ...tag }))
    })),
    sessions: snapshot.sessions.map(session => ({ ...session })),
    activeGameIds: [...snapshot.activeGameIds],
    dataDir: snapshot.dataDir,
    ...(snapshot.readOnlyReason ? { readOnlyReason: snapshot.readOnlyReason } : {})
  }
}

function emptySnapshot(dataDir = 'browser'): LibrarySnapshot {
  return {
    version: 1,
    games: [],
    sessions: [],
    activeGameIds: [],
    dataDir
  }
}

let browserIdCounter = 0

function readBrowserLibrary(): LibrarySnapshot {
  let raw: string | null
  try {
    raw = window.localStorage.getItem(BROWSER_LIBRARY_STORAGE_KEY)
  } catch {
    throw new Error('无法读取浏览器游戏库，请检查本地存储权限后重试。')
  }
  if (raw === null) return emptySnapshot()
  try {
    const parsed: unknown = JSON.parse(raw)
    assertLibrarySnapshot(parsed, 'browser game library')
    return parsed
  } catch {
    throw new Error('浏览器游戏库损坏或版本不兼容，已保留原数据。')
  }
}

function writeBrowserLibrary(snapshot: LibrarySnapshot): void {
  assertLibrarySnapshot(snapshot, 'browser game update')
  if (snapshot.readOnlyReason) throw new Error(snapshot.readOnlyReason)
  try {
    window.localStorage.setItem(BROWSER_LIBRARY_STORAGE_KEY, JSON.stringify(snapshot))
  } catch {
    throw new Error('浏览器游戏库保存失败，请检查本地存储权限和可用空间。')
  }
}

export function saveBrowserLibrary(snapshot: LibrarySnapshot): boolean {
  // A demo load must never overwrite a library we could not read.
  const current = readBrowserLibrary()
  if (current.readOnlyReason) throw new Error(current.readOnlyReason)
  writeBrowserLibrary(snapshot)
  return true
}

function browserUnavailable(action: string): never {
  throw new Error(`浏览器模式无法${action}；请使用桌面版`)
}

function newBrowserId(prefix: string): string {
  const cryptoApi = globalThis.crypto
  if (cryptoApi && typeof cryptoApi.randomUUID === 'function') {
    return `${prefix}-${cryptoApi.randomUUID()}`
  }
  browserIdCounter += 1
  return `${prefix}-${Date.now().toString(36)}-${browserIdCounter.toString(36)}`
}

function recomputeGame(
  game: Game,
  sessions: PlaySession[],
  updatedAt: number
): Game {
  const completed = sessions.filter(
    session => session.gameId === game.id && session.endedAt !== null
  )
  const totalPlaySeconds = completed.reduce(
    (total, session) => total + Math.max(0, session.durationSeconds),
    0
  )
  const lastPlayedAt = completed.length === 0
    ? null
    : Math.max(...completed.map(session => session.endedAt ?? session.startedAt))
  return {
    ...game,
    totalPlaySeconds,
    lastPlayedAt,
    updatedAt
  }
}

function updateBrowserLibrary(
  updater: (current: LibrarySnapshot, now: number) => LibrarySnapshot
): LibrarySnapshot {
  const current = readBrowserLibrary()
  if (current.readOnlyReason) throw new Error(current.readOnlyReason)
  const next = updater(current, Date.now())
  writeBrowserLibrary(next)
  return cloneLibrarySnapshot(next)
}

function escapeSvgText(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

function svgDataUrl(svg: string): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`
}

function demoArtwork(
  title: string,
  eyebrow: string,
  colors: readonly [string, string, string],
  background = false
): string {
  const width = background ? 1600 : 720
  const height = background ? 900 : 1000
  const safeTitle = escapeSvgText(title)
  const safeEyebrow = escapeSvgText(eyebrow)
  const motif = background
    ? '<circle cx="1280" cy="205" r="145" fill="#fff" opacity=".2"/><path d="M0 640 C310 500 540 790 810 610 S1320 500 1600 710 V900 H0Z" fill="#10233d" opacity=".34"/><path d="M0 720 C330 570 520 840 850 685 S1350 570 1600 760" fill="none" stroke="#fff" stroke-width="8" opacity=".22"/>'
    : '<circle cx="570" cy="180" r="94" fill="#fff" opacity=".16"/><path d="M0 710 C160 610 260 800 420 670 S640 590 720 720 V1000 H0Z" fill="#10233d" opacity=".28"/><path d="M90 790 Q260 650 380 790 T680 760" fill="none" stroke="#fff" stroke-width="5" opacity=".35"/>'
  return svgDataUrl(
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">` +
    `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop stop-color="${colors[0]}"/><stop offset="1" stop-color="${colors[1]}"/></linearGradient></defs>` +
    `<rect width="100%" height="100%" fill="url(#g)"/>` +
    motif +
    (background ? '' :
      `<rect x="54" y="690" width="610" height="250" rx="20" fill="${colors[2]}" opacity=".92"/>` +
      `<text x="90" y="790" fill="#fff" font-family="Segoe UI,Microsoft YaHei,sans-serif" font-size="26" letter-spacing="6">${safeEyebrow}</text>` +
      `<text x="90" y="870" fill="#fff" font-family="Microsoft YaHei,Segoe UI,sans-serif" font-size="62" font-weight="700">${safeTitle}</text>`) +
    '</svg>'
  )
}

export function createDemoLibrary(): LibrarySnapshot {
  const now = new Date()
  const timestamp = now.getTime()
  const at = (daysAgo: number, hour: number, minute: number): number =>
    new Date(
      now.getFullYear(),
      now.getMonth(),
      now.getDate() - daysAgo,
      hour,
      minute,
      0,
      0
    ).getTime()

  const sessions: PlaySession[] = [
    {
      id: 'demo-session-1',
      gameId: 'demo-starlit-corridor',
      startedAt: at(2, 22, 10),
      endedAt: at(2, 23, 50),
      durationSeconds: 6000,
      kind: 'tracked',
      interrupted: false
    },
    {
      id: 'demo-session-2',
      gameId: 'demo-starlit-corridor',
      startedAt: at(9, 14, 0),
      endedAt: at(9, 16, 15),
      durationSeconds: 8100,
      kind: 'manual',
      interrupted: false
    },
    {
      id: 'demo-session-3',
      gameId: 'demo-paper-lanterns',
      startedAt: at(4, 20, 30),
      endedAt: at(4, 21, 20),
      durationSeconds: 3000,
      kind: 'tracked',
      interrupted: false
    },
    {
      id: 'demo-session-4',
      gameId: 'demo-tide-post-office',
      startedAt: at(18, 19, 45),
      endedAt: at(18, 22, 5),
      durationSeconds: 8400,
      kind: 'tracked',
      interrupted: true
    }
  ]

  const game = (
    id: string,
    title: string,
    originalTitle: string,
    description: string,
    developer: string,
    releaseDate: string,
    tags: GameTag[],
    status: GameStatus,
    favorite: boolean,
    colors: readonly [string, string, string]
  ): Game => {
    const base: Game = {
      id,
      title,
      originalTitle,
      executable: '',
      workingDir: '',
      description,
      developer,
      releaseDate,
      coverPath: demoArtwork(title, 'PREVIEW', colors),
      backgroundPath: demoArtwork(title, 'STORY PREVIEW', colors, true),
      tags,
      favorite,
      status,
      addedAt: timestamp,
      updatedAt: timestamp,
      metadataSource: 'demo',
      metadataId: id,
      totalPlaySeconds: 0,
      launchCount: sessions.filter(session => session.gameId === id).length,
      lastPlayedAt: null
    }
    return recomputeGame(base, sessions, timestamp)
  }

  return {
    version: 1,
    dataDir: 'browser-demo',
    activeGameIds: [],
    sessions,
    games: [
      game(
        'demo-starlit-corridor',
        '星落回廊',
        'Starlit Corridor',
        '一封迟到十年的信，把两位旧友带回海边小镇的废弃天文馆。',
        'Lumen Notes',
        '2026-05-22',
        [
          { name: '青春', original: 'Coming of Age', source: 'vndb' },
          { name: '悬疑', original: 'Mystery', source: 'vndb' },
          { name: '青梅竹马', original: 'Childhood Friend', source: 'vndb' }
        ],
        'playing',
        true,
        ['#be6f72', '#405d8f', '#7b3f52']
      ),
      game(
        'demo-paper-lanterns',
        '七月纸灯',
        'Paper Lanterns in July',
        '暑夜祭典前的七天，少女们用一盏盏纸灯记录即将分别的夏天。',
        'Aoiro Studio',
        '2025-07-18',
        [
          { name: '日常', original: 'Slice of Life', source: 'bangumi' },
          { name: '治愈', original: 'Healing', source: 'bangumi' },
          { name: '百合', original: 'Yuri', source: 'vndb' }
        ],
        'finished',
        false,
        ['#db9b52', '#72537d', '#835b35']
      ),
      game(
        'demo-tide-post-office',
        '潮汐邮局',
        'Tidebound Post Office',
        '只在退潮时营业的邮局，替无法离开海岛的人投递那些没有地址的信。',
        'Harbor Signal',
        '2024-11-02',
        [
          { name: '奇幻', original: 'Fantasy', source: 'vndb' },
          { name: '多结局', original: 'Multiple Endings', source: 'bangumi' },
          { name: '全年龄', original: 'All Ages', source: 'vndb' }
        ],
        'onhold',
        false,
        ['#3f8f96', '#264469', '#285d70']
      )
    ]
  }
}

async function invokeSnapshot(
  command: string,
  args?: Record<string, unknown>
): Promise<LibrarySnapshot> {
  const result = await invoke<unknown>(command, args)
  assertLibrarySnapshot(result, command)
  return result
}

export async function getGameLibrary(): Promise<LibrarySnapshot> {
  if (!isTauri()) return readBrowserLibrary()
  return invokeSnapshot('get_game_library')
}

export async function pickGameFiles(): Promise<string[]> {
  if (!isTauri()) browserUnavailable('打开文件选择器')
  const result = await invoke<unknown>('pick_game_files')
  if (!Array.isArray(result) || !result.every(path => typeof path === 'string' && path !== '')) {
    invalid('pick_game_files', 'expected an array of paths')
  }
  return result
}

export async function pickGameFolder(): Promise<string | null> {
  if (!isTauri()) browserUnavailable('打开文件夹选择器')
  const result = await invoke<unknown>('pick_game_folder')
  if (result !== null && (typeof result !== 'string' || result === '')) {
    invalid('pick_game_folder', 'expected a path or null')
  }
  return result
}

export async function importGames(
  paths: string[],
  scanFolders: boolean
): Promise<ImportResult> {
  if (!isTauri()) browserUnavailable('导入本地游戏')
  if (!Array.isArray(paths) || paths.length === 0 || !paths.every(path => typeof path === 'string' && path !== '')) {
    throw new Error('import_games requires at least one non-empty path')
  }
  if (typeof scanFolders !== 'boolean') throw new Error('scanFolders must be a boolean')

  const result = await invoke<unknown>('import_games', { paths, scanFolders })
  assertImportResult(result)
  return result
}

export async function updateGame(id: string, patch: GamePatch): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('updateGame requires a game id')
  assertGamePatch(patch)
  if (!isTauri()) {
    return updateBrowserLibrary(current => {
      const now = Date.now()
      if (!current.games.some(game => game.id === id)) {
        throw new Error(`找不到游戏 ${id}`)
      }
      return {
        ...current,
        games: current.games.map(game => {
          if (game.id !== id) return game
          const descriptionChanged = patch.description !== undefined && patch.description !== game.description
          return {
            ...game, ...patch, id: game.id, updatedAt: now,
            ...(descriptionChanged ? { descriptionOriginal: '', translationSource: '' } : {})
          }
        })
      }
    })
  }
  return invokeSnapshot('update_game', { id, patch })
}

export async function removeGame(id: string): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('removeGame requires a game id')
  if (!isTauri()) {
    return updateBrowserLibrary(current => {
      if (current.activeGameIds.includes(id)) {
        throw new Error('正在运行的游戏不能从游戏库移除')
      }
      if (!current.games.some(game => game.id === id)) {
        throw new Error(`找不到游戏 ${id}`)
      }
      return {
        ...current,
        games: current.games.filter(game => game.id !== id),
        sessions: current.sessions.filter(session => session.gameId !== id)
      }
    })
  }
  return invokeSnapshot('remove_game', { id })
}

function assertMetadataSearchResult(value: unknown, command: string): asserts value is MetadataSearchResult {
  if (!isRecord(value)) invalid(command, 'result must be an object')
  requiredString(value, 'query', command)
  if (!Array.isArray(value.candidates)) invalid(command, 'candidates must be an array')
  for (const candidate of value.candidates) assertMetadataCandidate(candidate, command)
  if (!Array.isArray(value.warnings) || !value.warnings.every(item => typeof item === 'string' && item.trim())) {
    invalid(command, 'warnings must contain non-empty strings')
  }
}

export async function searchGameMetadata(
  query: string,
  source: 'all' | 'bangumi' | 'vndb'
): Promise<MetadataSearchResult> {
  if (!isTauri()) browserUnavailable('搜索在线元数据')
  if (typeof query !== 'string' || query.trim() === '') {
    throw new Error('搜索关键词不能为空')
  }
  if (source !== 'all' && source !== 'bangumi' && source !== 'vndb') {
    throw new Error('元数据来源必须是 all、bangumi 或 vndb')
  }

  const result = await invoke<unknown>('search_game_metadata', { query, source })
  assertMetadataSearchResult(result, 'search_game_metadata')
  return result
}

export async function searchImportGameMetadata(id: string): Promise<MetadataSearchResult> {
  if (!id?.trim()) throw new Error('searchImportGameMetadata requires a game id')
  if (!isTauri()) browserUnavailable('自动获取游戏资料')
  const command = 'search_import_game_metadata'
  const result = await invoke<unknown>(command, { id })
  assertMetadataSearchResult(result, command)
  return result
}

export async function applyGameMetadata(
  id: string,
  candidate: MetadataCandidate
): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('applyGameMetadata requires a game id')
  assertMetadataCandidate(candidate)
  if (!isTauri()) {
    return updateBrowserLibrary(current => {
      if (!current.games.some(game => game.id === id)) {
        throw new Error(`找不到游戏 ${id}`)
      }
      return {
        ...current,
        games: current.games.map(game => {
          if (game.id !== id) return game
          return {
            ...game,
            title: candidate.title || game.title,
            originalTitle: candidate.originalTitle || game.originalTitle,
            description: candidate.description || game.description,
            developer: candidate.developer || game.developer,
            releaseDate: candidate.releaseDate || game.releaseDate,
            coverPath: candidate.coverUrl || game.coverPath,
            backgroundPath: candidate.backgroundUrl || game.backgroundPath,
            tags: candidate.tags.length > 0
              ? candidate.tags.map(tag => ({ ...tag }))
              : game.tags,
            metadataSource: candidate.source,
            metadataId: candidate.sourceId,
            updatedAt: Date.now()
          }
        })
      }
    })
  }
  return invokeSnapshot('apply_game_metadata', { id, candidate })
}

export async function pickGameImage(
  id: string,
  kind: 'cover' | 'background'
): Promise<LibrarySnapshot | null> {
  if (!isTauri()) browserUnavailable('选择游戏图片')
  if (!id?.trim()) throw new Error('pickGameImage requires a game id')
  if (kind !== 'cover' && kind !== 'background') {
    throw new Error('图片类型必须是 cover 或 background')
  }

  const result = await invoke<unknown>('pick_game_image', { id, kind })
  if (result === null) return null
  assertLibrarySnapshot(result, 'pick_game_image')
  return result
}

export async function launchGame(id: string): Promise<LibrarySnapshot> {
  if (!isTauri()) browserUnavailable('启动本地游戏')
  if (!id?.trim()) throw new Error('launchGame requires a game id')
  return invokeSnapshot('launch_game', { id })
}

export async function revealGame(id: string): Promise<void> {
  if (!isTauri()) browserUnavailable('在资源管理器中打开游戏目录')
  if (!id?.trim()) throw new Error('revealGame requires a game id')
  await invoke<void>('reveal_game', { id })
}

export async function addPlayRecord(
  gameId: string,
  startedAt: number,
  durationSeconds: number
): Promise<LibrarySnapshot> {
  if (!gameId?.trim()) throw new Error('addPlayRecord requires a game id')
  if (!Number.isFinite(startedAt) || !Number.isInteger(startedAt) || startedAt < 0) {
    throw new Error('startedAt must be a Unix millisecond timestamp')
  }
  if (!Number.isSafeInteger(durationSeconds) || durationSeconds < 0) {
    throw new Error('游玩时长必须是非负的整数秒数')
  }
  if (!Number.isSafeInteger(startedAt + durationSeconds * 1000) ||
    startedAt + durationSeconds * 1000 > Date.now() + 300_000) {
    throw new Error('游玩记录不能结束在未来')
  }

  if (!isTauri()) {
    const duration = Math.round(durationSeconds * 1000) / 1000
    return updateBrowserLibrary((current, now) => {
      if (!current.games.some(game => game.id === gameId)) {
        throw new Error(`找不到游戏 ${gameId}`)
      }
      const session: PlaySession = {
        id: newBrowserId('session'),
        gameId,
        startedAt,
        endedAt: startedAt + Math.round(duration * 1000),
        durationSeconds: duration,
        kind: 'manual',
        interrupted: false
      }
      const sessions = [...current.sessions, session]
      return {
        ...current,
        sessions,
        games: current.games.map(game =>
          game.id === gameId ? recomputeGame(game, sessions, now) : game
        )
      }
    })
  }
  return invokeSnapshot('add_play_record', { gameId, startedAt, durationSeconds })
}

export async function deletePlayRecord(id: string): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('deletePlayRecord requires a session id')
  if (!isTauri()) {
    return updateBrowserLibrary((current, now) => {
      const session = current.sessions.find(item => item.id === id)
      if (!session) throw new Error(`找不到游玩记录 ${id}`)
      if (session.kind !== 'manual' && session.endedAt === null) {
        throw new Error('只能删除手动记录或已经结束的记录')
      }
      const sessions = current.sessions.filter(item => item.id !== id)
      return {
        ...current,
        sessions,
        games: current.games.map(game =>
          game.id === session.gameId ? recomputeGame(game, sessions, now) : game
        )
      }
    })
  }
  return invokeSnapshot('delete_play_record', { id })
}

export async function exportGameLibrary(): Promise<boolean> {
  if (!isTauri()) browserUnavailable('导出游戏库备份')
  const result = await invoke<unknown>('export_game_library')
  if (typeof result !== 'boolean') invalid('export_game_library', 'expected a boolean')
  return result
}

export async function importGameLibrary(): Promise<LibrarySnapshot | null> {
  if (!isTauri()) browserUnavailable('导入游戏库备份')
  const result = await invoke<unknown>('import_game_library')
  if (result === null) return null
  assertLibrarySnapshot(result, 'import_game_library')
  return result
}

function safeSvgDataUrl(value: string): boolean {
  if (!/^data:image\/svg\+xml(?:;charset=[^;,]+)?(?:;base64)?,/i.test(value)) return false

  let svg = ''
  try {
    const comma = value.indexOf(',')
    const metadata = value.slice(5, comma)
    const payload = value.slice(comma + 1)
    svg = /;base64(?:;|$)/i.test(metadata)
      ? atob(payload)
      : decodeURIComponent(payload)
  } catch {
    return false
  }
  return !/(?:<script\b|<style\b|<foreignObject\b|<a\b|\son[a-z]+\s*=|\bhref\s*=|<![dD][oO][cC][tT][yY][pP][eE])/i.test(svg)
}

function safeBrowserImageUrl(value: string): boolean {
  if (/^data:image\/(?:avif|gif|jpe?g|png|webp);base64,[a-z0-9+/=\s]+$/i.test(value)) {
    return true
  }
  if (safeSvgDataUrl(value)) return true
  if (/^(?:[a-z][a-z\d+.-]*:|\/\/|[\\/])/i.test(value) || value.includes('\\')) return false

  try {
    const decoded = decodeURIComponent(value)
    if (/^(?:[a-z][a-z\d+.-]*:|\/\/|[\\/])/i.test(decoded) || decoded.includes('\\')) {
      return false
    }
    const base = new URL('https://yua.invalid/')
    return new URL(decoded, base).origin === base.origin
  } catch {
    return false
  }
}

/** Native paths go through Tauri's asset protocol; web previews accept only data images or local relative assets. */
export function gameImageUrl(path: string): string {
  if (typeof path !== 'string' || path.trim() === '') return ''
  if (isTauri()) return convertFileSrc(path)
  return safeBrowserImageUrl(path) ? path : ''
}
