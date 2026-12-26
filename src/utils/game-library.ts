import glossary from '../data/game-tags.zh-CN.json'
import importedTagGlossary from '../data/vndb-tags.zh-CN.json'
import type { GameTag, PlaySession } from '../types/game'

export interface CalendarDay {
  date: string
  day: number
  inCurrentMonth: boolean
  isToday: boolean
  totalSeconds: number
  sessions: PlaySession[]
}

export interface CalendarMonthSummary {
  month: string
  totalSeconds: number
  activeDays: number
  sessionCount: number
  longestSessionSeconds: number
}

function normalizeTag(value: string): string {
  return value
    .normalize('NFKC')
    .trim()
    .toLocaleLowerCase('en-US')
    .replace(/_/g, ' ')
    .replace(/-/g, ' ')
    .replace(/\s+/g, ' ')
    .trim()
}

function buildTagLookup(...sources: Record<string, unknown>[]): ReadonlyMap<string, string> {
  const lookup = new Map<string, string>()
  for (const source of sources) {
    // Raw-key order resolves normalized aliases consistently with the backend.
    for (const name of Object.keys(source).sort()) {
      const translated = source[name]
      if (name.startsWith('_') || typeof translated !== 'string' || !translated.trim()) continue
      const canonical = normalizeTag(name)
      if (canonical) lookup.set(canonical, translated.trim())
    }
  }
  return lookup
}

let tagLookup: ReadonlyMap<string, string> | undefined

function lookupTag(name: string): string | undefined {
  if (typeof name !== 'string' || name.trim() === '') return undefined
  tagLookup ??= buildTagLookup(importedTagGlossary, glossary.tags)
  return tagLookup.get(normalizeTag(name))
}

function tagOriginalName(tag: GameTag): string {
  return tag.original?.trim() ? tag.original : tag.name
}

export function getTagOriginalName(tag: string | GameTag): string {
  return typeof tag === 'string' ? tag : tagOriginalName(tag)
}

export function getTagDisplayName(
  tag: string | GameTag,
  enableTranslation = true
): string {
  if (typeof tag === 'string') {
    return enableTranslation ? translateTag(tag) : tag
  }

  const originalName = tagOriginalName(tag)
  if (!enableTranslation) return originalName
  return lookupTag(originalName) ?? tag.name
}

export function translateTag(name: string): string {
  if (typeof name !== 'string' || name.trim() === '') return ''
  return lookupTag(name) ?? name
}

function validTimestamp(value: number): boolean {
  return Number.isFinite(value) && value >= 0
}

function roundedSeconds(value: number): number {
  return Math.round(value * 1000) / 1000
}

function sessionInterval(session: PlaySession, now: number): [number, number] | null {
  if (!validTimestamp(session.startedAt)) return null
  const recoveredEnd = session.startedAt +
    Math.max(0, Number.isFinite(session.durationSeconds) ? session.durationSeconds : 0) * 1000
  const end = session.endedAt ?? (session.interrupted ? recoveredEnd : now)
  if (!validTimestamp(end) || end <= session.startedAt) return null
  return [session.startedAt, end]
}

function localMidnightAfter(timestamp: number): number {
  const date = new Date(timestamp)
  return new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate() + 1,
    0,
    0,
    0,
    0
  ).getTime()
}

export function formatPlayTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return '0 分钟'

  const totalMinutes = Math.floor(seconds / 60)
  if (totalMinutes === 0) return '不足 1 分钟'

  const hours = Math.floor(totalMinutes / 60)
  const minutes = totalMinutes % 60
  if (hours > 0 && minutes > 0) return `${hours} 小时 ${minutes} 分钟`
  if (hours > 0) return `${hours} 小时`
  return `${minutes} 分钟`
}

export function dateKey(date: Date): string {
  if (Number.isNaN(date.getTime())) throw new RangeError('dateKey requires a valid Date')
  const year = date.getFullYear().toString().padStart(4, '0')
  const month = (date.getMonth() + 1).toString().padStart(2, '0')
  const day = date.getDate().toString().padStart(2, '0')
  return `${year}-${month}-${day}`
}

export function sessionDayTotals(
  sessions: PlaySession[],
  now = Date.now()
): Record<string, number> {
  const totals: Record<string, number> = {}
  if (!Array.isArray(sessions)) return totals

  for (const session of sessions) {
    const interval = sessionInterval(session, now)
    if (!interval) continue
    let [cursor, end] = interval

    while (cursor < end) {
      const boundary = localMidnightAfter(cursor)
      const segmentEnd = Math.min(end, boundary > cursor ? boundary : cursor + 86_400_000)
      const key = dateKey(new Date(cursor))
      totals[key] = roundedSeconds(
        (totals[key] ?? 0) + (segmentEnd - cursor) / 1000
      )
      cursor = segmentEnd
    }
  }
  return totals
}

function assertMonth(year: number, monthZeroBased: number): void {
  if (!Number.isInteger(year) || year < 1 || year > 9999) {
    throw new RangeError('year must be an integer from 1 to 9999')
  }
  if (!Number.isInteger(monthZeroBased) || monthZeroBased < 0 || monthZeroBased > 11) {
    throw new RangeError('monthZeroBased must be an integer from 0 to 11')
  }
}

export function calendarDays(
  year: number,
  monthZeroBased: number,
  sessions: PlaySession[]
): CalendarDay[] {
  assertMonth(year, monthZeroBased)
  if (!Array.isArray(sessions)) throw new TypeError('sessions must be an array')

  const first = new Date(year, monthZeroBased, 1)
  const mondayOffset = (first.getDay() + 6) % 7
  const gridStart = new Date(year, monthZeroBased, 1 - mondayOffset)
  const dayTotals = sessionDayTotals(sessions)
  const now = Date.now()
  const nowDate = new Date(now)
  const today = dateKey(nowDate)
  const intervals = sessions
    .map(session => ({ session, interval: sessionInterval(session, now) }))
    .filter(
      (entry): entry is { session: PlaySession; interval: [number, number] } =>
        entry.interval !== null
    )

  return Array.from({ length: 42 }, (_, index) => {
    const current = new Date(
      gridStart.getFullYear(),
      gridStart.getMonth(),
      gridStart.getDate() + index
    )
    const key = dateKey(current)
    const nightStart = new Date(
      current.getFullYear(),
      current.getMonth(),
      current.getDate() + 1
    ).getTime()
    const start = new Date(
      current.getFullYear(),
      current.getMonth(),
      current.getDate()
    ).getTime()
    return {
      date: key,
      day: current.getDate(),
      inCurrentMonth: current.getMonth() === monthZeroBased,
      isToday: key === today,
      totalSeconds: dayTotals[key] ?? 0,
      sessions: intervals
        .filter(entry => entry.interval[0] < nightStart && entry.interval[1] > start)
        .map(entry => entry.session)
    }
  })
}

export function calendarMonthSummary(
  year: number,
  monthZeroBased: number,
  sessions: PlaySession[],
  now = Date.now()
): CalendarMonthSummary {
  assertMonth(year, monthZeroBased)
  if (!Array.isArray(sessions)) throw new TypeError('sessions must be an array')

  const monthStart = new Date(year, monthZeroBased, 1).getTime()
  const monthEnd = new Date(year, monthZeroBased + 1, 1).getTime()
  const monthLabel = `${year.toString().padStart(4, '0')}-${(monthZeroBased + 1)
    .toString()
    .padStart(2, '0')}`
  const dayTotals = sessionDayTotals(sessions, now)
  let totalSeconds = 0
  let activeDays = 0
  let sessionCount = 0
  let longestSessionSeconds = 0

  for (const [key, seconds] of Object.entries(dayTotals)) {
    if (key.startsWith(`${monthLabel}-`) && seconds > 0) {
      totalSeconds += seconds
      activeDays += 1
    }
  }

  for (const session of sessions) {
    const interval = sessionInterval(session, now)
    if (!interval) continue
    const intersectionStart = Math.max(interval[0], monthStart)
    const intersectionEnd = Math.min(interval[1], monthEnd)
    if (intersectionEnd <= intersectionStart) continue
    sessionCount += 1
    longestSessionSeconds = Math.max(
      longestSessionSeconds,
      roundedSeconds((intersectionEnd - intersectionStart) / 1000)
    )
  }

  return {
    month: monthLabel,
    totalSeconds: roundedSeconds(totalSeconds),
    activeDays,
    sessionCount,
    longestSessionSeconds
  }
}
