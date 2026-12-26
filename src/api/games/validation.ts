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
} from '../../types/game'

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

export function isRecord(value: unknown): value is UnknownRecord {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

export function invalid(command: string, detail: string): never {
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

export function assertRevision(value: unknown, label: string): asserts value is number {
  if (typeof value !== 'number' || !Number.isSafeInteger(value) || value < 0) {
    invalid(label, 'revision must be a non-negative safe integer')
  }
}

export function assertLibrarySnapshot(
  value: unknown,
  command = 'game library'
): asserts value is LibrarySnapshot {
  if (!isRecord(value)) invalid(command, 'snapshot must be an object')
  if (value.version !== 1) invalid(command, 'version must be 1')
  assertRevision(value.revision, command)
  const gameRevisions = value.gameRevisions
  if (!isRecord(gameRevisions)) invalid(command, 'gameRevisions must be an object')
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

  if (Object.keys(gameRevisions).length !== gameIds.length) {
    invalid(command, 'gameRevisions must contain exactly one revision per game')
  }
  for (const id of gameIds) {
    if (!Object.prototype.hasOwnProperty.call(gameRevisions, id)) {
      invalid(command, 'gameRevisions is missing a game')
    }
    assertRevision(gameRevisions[id], command + '.gameRevisions')
    if (gameRevisions[id] > value.revision) {
      invalid(command, 'gameRevisions cannot exceed the library revision')
    }
  }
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

export function assertMetadataCandidate(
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

  const sourceId = requiredString(value, 'sourceId', command, false)
  // Match the native positive u64 IDs without losing digits to Number rounding.
  const pattern = value.source === 'vndb' ? /^v0*([1-9][0-9]*)$/ : /^0*([1-9][0-9]*)$/
  const digits = pattern.exec(sourceId)?.[1]
  if (!digits || digits.length > 20 || (digits.length === 20 && digits > '18446744073709551615')) {
    invalid(command, 'sourceId does not match its metadata source')
  }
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

export function assertImportResult(value: unknown): asserts value is ImportResult {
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
  assertUniqueIds(value.addedIds, 'addedIds', 'import_games')
  const gameIds = new Set(value.library.games.map(game => game.id))
  if (value.addedIds.some(id => !gameIds.has(id))) {
    invalid('import_games', 'addedIds contains an unknown game')
  }
}

export function cloneLibrarySnapshot(snapshot: LibrarySnapshot): LibrarySnapshot {
  assertLibrarySnapshot(snapshot)
  return {
    version: 1,
    revision: snapshot.revision,
    gameRevisions: { ...snapshot.gameRevisions },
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

export function assertMetadataSearchResult(value: unknown, command: string): asserts value is MetadataSearchResult {
  if (!isRecord(value)) invalid(command, 'result must be an object')
  requiredString(value, 'query', command)
  if (!Array.isArray(value.candidates)) invalid(command, 'candidates must be an array')
  for (const candidate of value.candidates) assertMetadataCandidate(candidate, command)
  if (!Array.isArray(value.warnings) || !value.warnings.every(item => typeof item === 'string' && item.trim())) {
    invalid(command, 'warnings must contain non-empty strings')
  }
}
