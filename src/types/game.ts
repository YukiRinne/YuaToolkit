export type GameStatus =
  | 'unplayed'
  | 'playing'
  | 'finished'
  | 'onhold'
  | 'dropped'

export interface GameTag {
  name: string
  original?: string
  source?: string
}

export interface Game {
  id: string
  title: string
  originalTitle: string
  executable: string
  workingDir: string
  description: string
  descriptionOriginal?: string
  translationSource?: string
  metadataWarnings?: string[]
  developer: string
  releaseDate: string
  coverPath: string
  backgroundPath: string
  tags: GameTag[]
  favorite: boolean
  status: GameStatus
  addedAt: number
  updatedAt: number
  metadataSource: string
  metadataId: string
  totalPlaySeconds: number
  launchCount: number
  lastPlayedAt: number | null
}

export interface PlaySession {
  id: string
  gameId: string
  startedAt: number
  endedAt: number | null
  durationSeconds: number
  kind: 'tracked' | 'manual'
  interrupted: boolean
}

export interface LibrarySnapshot {
  version: 1
  games: Game[]
  sessions: PlaySession[]
  activeGameIds: string[]
  dataDir: string
  readOnlyReason?: string
}

export interface MetadataCandidate {
  source: 'bangumi' | 'vndb'
  sourceId: string
  title: string
  originalTitle: string
  description: string
  developer: string
  releaseDate: string
  coverUrl: string
  backgroundUrl: string
  tags: GameTag[]
  imageUrls: string[]
  score: number | null
  aliases?: string[]
}

export interface MetadataSearchResult {
  query: string
  candidates: MetadataCandidate[]
  warnings: string[]
}

export interface ImportMetadataJob {
  gameId: string
  query: string
  candidates: MetadataCandidate[]
  warnings: string[]
  status: 'queued' | 'searching' | 'choosing' | 'applying'
  needsChoice: boolean
  error: string
}

export interface ImportResult {
  library: LibrarySnapshot
  addedIds: string[]
  skipped: number
}

export type GamePatch = Partial<
  Pick<
    Game,
    | 'title'
    | 'originalTitle'
    | 'executable'
    | 'workingDir'
    | 'description'
    | 'developer'
    | 'releaseDate'
    | 'tags'
    | 'favorite'
    | 'status'
  >
>
