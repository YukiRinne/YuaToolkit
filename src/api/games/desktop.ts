import { convertFileSrc, invoke } from '@tauri-apps/api/tauri'
import type { GamePatch, ImportResult, LibrarySnapshot, MetadataCandidate, MetadataSearchResult } from '../../types/game'
import {
  assertImportResult,
  assertLibrarySnapshot,
  assertMetadataSearchResult,
  invalid
} from './validation'

async function invokeSnapshot(
  command: string,
  args?: Record<string, unknown>
): Promise<LibrarySnapshot> {
  const result = await invoke<unknown>(command, args)
  assertLibrarySnapshot(result, command)
  return result
}

export async function getGameLibrary(sinceRevision?: number): Promise<LibrarySnapshot | null> {
  const command = 'get_game_library'
  if (sinceRevision === undefined) return invokeSnapshot(command)
  const result = await invoke<unknown>(command, { sinceRevision })
  if (result === null) return null
  assertLibrarySnapshot(result, command)
  return result
}

export async function pickGameFiles(): Promise<string[]> {
  const result = await invoke<unknown>('pick_game_files')
  if (!Array.isArray(result) || !result.every(path => typeof path === 'string' && path !== '')) {
    invalid('pick_game_files', 'expected an array of paths')
  }
  return result
}

export async function pickGameFolder(): Promise<string | null> {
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
  if (!Array.isArray(paths) || paths.length === 0 || !paths.every(path => typeof path === 'string' && path !== '')) {
    throw new Error('import_games requires at least one non-empty path')
  }
  if (typeof scanFolders !== 'boolean') throw new Error('scanFolders must be a boolean')

  const result = await invoke<unknown>('import_games', { paths, scanFolders })
  assertImportResult(result)
  return result
}

export function updateGame(id: string, patch: GamePatch): Promise<LibrarySnapshot> {
  return invokeSnapshot('update_game', { id, patch })
}

export function removeGame(id: string): Promise<LibrarySnapshot> {
  return invokeSnapshot('remove_game', { id })
}

export async function searchGameMetadata(
  query: string,
  source: 'all' | 'bangumi' | 'vndb',
  gameId?: string
): Promise<MetadataSearchResult> {
  if (typeof query !== 'string' || query.trim() === '') {
    throw new Error('搜索关键词不能为空')
  }
  if (source !== 'all' && source !== 'bangumi' && source !== 'vndb') {
    throw new Error('元数据来源必须是 all、bangumi 或 vndb')
  }

  if (gameId !== undefined && !gameId.trim()) throw new Error('searchGameMetadata requires a game id')
  const args = gameId === undefined ? { query, source } : { query, source, gameId }
  const result = await invoke<unknown>('search_game_metadata', args)
  assertMetadataSearchResult(result, 'search_game_metadata')
  return result
}

export async function searchImportGameMetadata(id: string): Promise<MetadataSearchResult> {
  if (!id?.trim()) throw new Error('searchImportGameMetadata requires a game id')
  const command = 'search_import_game_metadata'
  const result = await invoke<unknown>(command, { id })
  assertMetadataSearchResult(result, command)
  return result
}

export function applyGameMetadata(
  id: string,
  candidate: MetadataCandidate,
  expectedRevision: number
): Promise<LibrarySnapshot> {
  return invokeSnapshot('apply_game_metadata', { id, candidate, expectedRevision })
}

export async function pickGameImage(
  id: string,
  kind: 'cover' | 'background'
): Promise<LibrarySnapshot | null> {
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
  if (!id?.trim()) throw new Error('launchGame requires a game id')
  return invokeSnapshot('launch_game', { id })
}

export async function revealGame(id: string): Promise<void> {
  if (!id?.trim()) throw new Error('revealGame requires a game id')
  await invoke<void>('reveal_game', { id })
}

export function addPlayRecord(
  gameId: string,
  startedAt: number,
  durationSeconds: number
): Promise<LibrarySnapshot> {
  return invokeSnapshot('add_play_record', { gameId, startedAt, durationSeconds })
}

export function deletePlayRecord(id: string): Promise<LibrarySnapshot> {
  return invokeSnapshot('delete_play_record', { id })
}

export async function exportGameLibrary(): Promise<boolean> {
  const result = await invoke<unknown>('export_game_library')
  if (typeof result !== 'boolean') invalid('export_game_library', 'expected a boolean')
  return result
}

export async function importGameLibrary(): Promise<LibrarySnapshot | null> {
  const result = await invoke<unknown>('import_game_library')
  if (result === null) return null
  assertLibrarySnapshot(result, 'import_game_library')
  return result
}

export function gameImageUrl(path: string): string {
  return convertFileSrc(path)
}
