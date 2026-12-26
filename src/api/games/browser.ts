import type { Game, GamePatch, LibrarySnapshot, MetadataCandidate, PlaySession } from '../../types/game'
import { assertLibrarySnapshot, assertRevision, isRecord } from './validation'

export const BROWSER_LIBRARY_STORAGE_KEY = 'yua-toolkit.game-library.v1'

export function revisionsFor(games: Game[], revision: number): Record<string, number> {
  return Object.fromEntries(games.map(game => [game.id, revision]))
}

function emptySnapshot(dataDir = 'browser'): LibrarySnapshot {
  return {
    version: 1,
    revision: 1,
    gameRevisions: {},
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
    // v0.2.x stored plain v1 snapshots. Upgrade them in memory until a write is requested.
    if (isRecord(parsed) && !('revision' in parsed) && !('gameRevisions' in parsed) && Array.isArray(parsed.games)) {
      parsed.revision = 1
      parsed.gameRevisions = revisionsFor(parsed.games, 1)
    }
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

export function getGameLibrary(sinceRevision?: number): LibrarySnapshot | null {
  const current = readBrowserLibrary()
  return current.revision === sinceRevision ? null : current
}

export function saveBrowserLibrary(snapshot: LibrarySnapshot, expectedRevision?: number): boolean {
  const current = readBrowserLibrary()
  if (current.readOnlyReason) throw new Error(current.readOnlyReason)
  if (expectedRevision !== undefined) {
    assertRevision(expectedRevision, 'saveBrowserLibrary')
    if (current.revision !== expectedRevision) throw new Error('浏览器游戏库已发生变化，请刷新后重试。')
  }
  assertLibrarySnapshot(snapshot)
  // A full replacement retires earlier metadata candidates even for reused IDs.
  const revision = current.revision + 1
  writeBrowserLibrary({ ...snapshot, revision, gameRevisions: revisionsFor(snapshot.games, revision) })
  return true
}

function newBrowserId(prefix: string): string {
  const cryptoApi = globalThis.crypto
  if (cryptoApi && typeof cryptoApi.randomUUID === 'function') {
    return `${prefix}-${cryptoApi.randomUUID()}`
  }
  browserIdCounter += 1
  return `${prefix}-${Date.now().toString(36)}-${browserIdCounter.toString(36)}`
}

export function recomputeGame(game: Game, sessions: PlaySession[]): Game {
  let totalPlaySeconds = 0
  let launchCount = 0
  let lastPlayedAt: number | null = null
  for (const session of sessions) {
    if (session.gameId !== game.id) continue
    totalPlaySeconds += session.durationSeconds
    if (session.kind === 'tracked') launchCount += 1
    lastPlayedAt = Math.max(lastPlayedAt ?? 0, session.startedAt)
  }
  return { ...game, totalPlaySeconds, launchCount, lastPlayedAt }
}

// Each mutation works on a fresh, private parse and publishes only a validated snapshot.
function updateBrowserLibrary(apply: (next: LibrarySnapshot) => void): LibrarySnapshot {
  const next = readBrowserLibrary()
  if (next.readOnlyReason) throw new Error(next.readOnlyReason)
  next.revision += 1
  apply(next)
  writeBrowserLibrary(next)
  return next
}

function findGame(snapshot: LibrarySnapshot, id: string): Game {
  const game = snapshot.games.find(game => game.id === id)
  if (!game) throw new Error(`找不到游戏 ${id}`)
  return game
}

function editGame(id: string, apply: (game: Game, revision: number) => void): LibrarySnapshot {
  return updateBrowserLibrary(next => {
    const game = findGame(next, id)
    apply(game, next.gameRevisions[id])
    game.updatedAt = Date.now()
    next.gameRevisions[id] = next.revision
  })
}

export function updateGame(id: string, patch: GamePatch): LibrarySnapshot {
  return editGame(id, game => {
    if (patch.description !== undefined && patch.description !== game.description) {
      game.descriptionOriginal = ''
      game.translationSource = ''
    }
    Object.assign(game, patch)
    if (patch.title !== undefined) game.title = patch.title.trim()
    if (patch.originalTitle !== undefined) game.originalTitle = patch.originalTitle.trim()
    if (patch.tags) game.tags = patch.tags.map(tag => ({ ...tag }))
  })
}

export function removeGame(id: string): LibrarySnapshot {
  return updateBrowserLibrary(next => {
    if (next.activeGameIds.includes(id)) throw new Error('正在运行的游戏不能从游戏库移除')
    findGame(next, id)
    next.games = next.games.filter(game => game.id !== id)
    next.sessions = next.sessions.filter(session => session.gameId !== id)
    delete next.gameRevisions[id]
  })
}

export function applyGameMetadata(
  id: string,
  candidate: MetadataCandidate,
  expectedRevision: number
): LibrarySnapshot {
  return editGame(id, (game, revision) => {
    if (revision !== expectedRevision) throw new Error('游戏资料已发生变化，请重新搜索后再应用')
    game.title = candidate.title.trim()
    if (candidate.originalTitle.trim()) game.originalTitle = candidate.originalTitle.trim()
    if (candidate.description.trim()) {
      game.description = candidate.description
      game.descriptionOriginal = ''
      game.translationSource = ''
    }
    if (candidate.developer.trim()) game.developer = candidate.developer
    if (candidate.releaseDate.trim()) game.releaseDate = candidate.releaseDate
    if (candidate.coverUrl) game.coverPath = candidate.coverUrl
    if (candidate.backgroundUrl) game.backgroundPath = candidate.backgroundUrl
    if (candidate.tags.length) game.tags = candidate.tags.map(tag => ({ ...tag }))
    game.metadataSource = candidate.source
    game.metadataId = candidate.sourceId
    game.metadataWarnings = []
  })
}

function updateSessions(next: LibrarySnapshot, gameId: string): void {
  const game = findGame(next, gameId)
  Object.assign(game, recomputeGame(game, next.sessions))
}

export function addPlayRecord(gameId: string, startedAt: number, durationSeconds: number): LibrarySnapshot {
  return updateBrowserLibrary(next => {
    next.sessions.push({
      id: newBrowserId('session'),
      gameId,
      startedAt,
      endedAt: startedAt + durationSeconds * 1000,
      durationSeconds,
      kind: 'manual',
      interrupted: false
    })
    updateSessions(next, gameId)
  })
}

export function deletePlayRecord(id: string): LibrarySnapshot {
  return updateBrowserLibrary(next => {
    const session = next.sessions.find(item => item.id === id)
    if (!session) throw new Error(`找不到游玩记录 ${id}`)
    if (session.endedAt === null) throw new Error('正在进行的游玩记录不能删除')
    next.sessions = next.sessions.filter(item => item.id !== id)
    updateSessions(next, session.gameId)
  })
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

export function gameImageUrl(path: string): string {
  return safeBrowserImageUrl(path) ? path : ''
}
