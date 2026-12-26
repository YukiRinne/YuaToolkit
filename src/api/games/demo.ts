import type { Game, GameStatus, GameTag, LibrarySnapshot, PlaySession } from '../../types/game'
import { recomputeGame, revisionsFor } from './browser'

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
      launchCount: 0,
      lastPlayedAt: null
    }
    return recomputeGame(base, sessions)
  }

  const games = [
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
  return {
    version: 1,
    revision: 1,
    gameRevisions: revisionsFor(games, 1),
    dataDir: 'browser-demo',
    activeGameIds: [],
    sessions,
    games
  }
}
