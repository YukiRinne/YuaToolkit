import type { GamePatch, LibrarySnapshot, MetadataCandidate } from '../types/game'
import { isTauri } from './tools'
import * as browser from './games/browser'
import * as desktop from './games/desktop'
import { assertGamePatch, assertMetadataCandidate, assertRevision } from './games/validation'

export { BROWSER_LIBRARY_STORAGE_KEY, saveBrowserLibrary } from './games/browser'
export { createDemoLibrary } from './games/demo'
export { assertGamePatch, assertLibrarySnapshot, cloneLibrarySnapshot } from './games/validation'

function desktopOnly<Args extends unknown[], Result>(
  action: string,
  run: (...args: Args) => Promise<Result>
): (...args: Args) => Promise<Result> {
  return async (...args) => {
    if (!isTauri()) throw new Error(`浏览器模式无法${action}；请使用桌面版`)
    return run(...args)
  }
}

export const pickGameFiles = desktopOnly('打开文件选择器', desktop.pickGameFiles)
export const pickGameFolder = desktopOnly('打开文件夹选择器', desktop.pickGameFolder)
export const importGames = desktopOnly('导入本地游戏', desktop.importGames)
export const searchGameMetadata = desktopOnly('搜索在线元数据', desktop.searchGameMetadata)
export const searchImportGameMetadata = desktopOnly('自动获取游戏资料', desktop.searchImportGameMetadata)
export const pickGameImage = desktopOnly('选择游戏图片', desktop.pickGameImage)
export const launchGame = desktopOnly('启动本地游戏', desktop.launchGame)
export const revealGame = desktopOnly('在资源管理器中打开游戏目录', desktop.revealGame)
export const exportGameLibrary = desktopOnly('导出游戏库备份', desktop.exportGameLibrary)
export const importGameLibrary = desktopOnly('导入游戏库备份', desktop.importGameLibrary)

function adapter() {
  return isTauri() ? desktop : browser
}

export function getGameLibrary(): Promise<LibrarySnapshot>
export function getGameLibrary(sinceRevision?: number): Promise<LibrarySnapshot | null>
export async function getGameLibrary(sinceRevision?: number): Promise<LibrarySnapshot | null> {
  if (sinceRevision !== undefined) assertRevision(sinceRevision, 'getGameLibrary')
  return adapter().getGameLibrary(sinceRevision)
}

export async function updateGame(id: string, patch: GamePatch): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('updateGame requires a game id')
  assertGamePatch(patch)
  return adapter().updateGame(id, patch)
}

export async function removeGame(id: string): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('removeGame requires a game id')
  return adapter().removeGame(id)
}

export async function applyGameMetadata(
  id: string,
  candidate: MetadataCandidate,
  expectedRevision: number
): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('applyGameMetadata requires a game id')
  assertMetadataCandidate(candidate)
  assertRevision(expectedRevision, 'applyGameMetadata')
  return adapter().applyGameMetadata(id, candidate, expectedRevision)
}

export async function addPlayRecord(
  gameId: string,
  startedAt: number,
  durationSeconds: number
): Promise<LibrarySnapshot> {
  if (!gameId?.trim()) throw new Error('addPlayRecord requires a game id')
  if (!Number.isSafeInteger(startedAt) || startedAt < 0) {
    throw new Error('startedAt must be a Unix millisecond timestamp')
  }
  if (!Number.isSafeInteger(durationSeconds) || durationSeconds <= 0) {
    throw new Error('游玩时长必须是正整数秒数')
  }
  const endedAt = startedAt + durationSeconds * 1000
  if (!Number.isSafeInteger(endedAt) || endedAt > Date.now() + 300_000) {
    throw new Error('游玩记录不能结束在未来')
  }
  return adapter().addPlayRecord(gameId, startedAt, durationSeconds)
}

export async function deletePlayRecord(id: string): Promise<LibrarySnapshot> {
  if (!id?.trim()) throw new Error('deletePlayRecord requires a session id')
  return adapter().deletePlayRecord(id)
}

/** Native paths use the asset protocol. Browser previews only accept local assets and data images. */
export function gameImageUrl(path: string): string {
  if (typeof path !== 'string' || path.trim() === '') return ''
  return adapter().gameImageUrl(path)
}
