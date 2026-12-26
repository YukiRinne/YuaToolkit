<template>
  <div class="gl-calendar-scroll">
    <section class="gl-calendar-view" aria-labelledby="gl-calendar-title">
      <header class="gl-view-heading gl-calendar-heading">
        <div>
          <h2 id="gl-calendar-title">游玩日历</h2>
        </div>
        <button type="button" class="gl-secondary-button" :disabled="readOnly" @click="emit('add-record', selectedKey)">
          <AppIcon name="plus" :size="15" />记录时长
        </button>
      </header>

      <div class="gl-calendar-layout">
        <div class="gl-calendar-panel">
          <div class="gl-month-toolbar">
            <div class="gl-month-title">
              <button type="button" class="gl-icon-button" aria-label="上个月" title="上个月" @click="moveMonth(-1)"><AppIcon name="chevronLeft" :size="18" /></button>
              <h2>{{ monthLabel }}</h2>
              <button type="button" class="gl-icon-button" aria-label="下个月" title="下个月" @click="moveMonth(1)"><AppIcon name="chevronRight" :size="18" /></button>
            </div>
            <div class="gl-month-summary">
              <span><strong>{{ formatPlayTime(monthTotal) }}</strong>本月</span>
              <span><strong>{{ monthSessionCount }}</strong>次记录</span>
              <button type="button" class="gl-text-button" @click="goToday">回到今天</button>
            </div>
          </div>

          <div class="gl-calendar-grid" role="grid" :aria-label="`${monthLabel} 游玩日历`">
            <div v-for="label in weekdays" :key="label" class="gl-weekday" role="columnheader">{{ label }}</div>
            <template v-for="(day, index) in calendarCells" :key="`${displayYear}-${displayMonth}-${index}`">
              <span v-if="day === null" class="gl-day gl-day--empty" role="gridcell" aria-hidden="true"></span>
              <button
                v-else
                type="button"
                role="gridcell"
                class="gl-day"
                :class="{
                  'is-today': dateKeyFor(day) === todayKey,
                  'is-selected': dateKeyFor(day) === selectedKey,
                  'has-playtime': totalFor(day) > 0,
                  'is-heat-1': totalFor(day) > 0 && totalFor(day) < 3600,
                  'is-heat-2': totalFor(day) >= 3600 && totalFor(day) < 10800,
                  'is-heat-3': totalFor(day) >= 10800,
                }"
                :aria-label="dayAriaLabel(day)"
                :aria-selected="dateKeyFor(day) === selectedKey"
                @click="selectedKey = dateKeyFor(day)"
              >
                <span class="gl-day-number">{{ day }}</span>
                <span v-if="totalFor(day)" class="gl-day-time">{{ compactTime(totalFor(day)) }}</span>
                <span v-else class="gl-day-dot" aria-hidden="true"></span>
              </button>
            </template>
          </div>
        </div>

        <aside class="gl-day-detail" aria-labelledby="gl-day-detail-title">
          <header>
            <div>
              <p>{{ selectedDayLabel }}</p>
              <h2 id="gl-day-detail-title">{{ selectedDayTitle }}</h2>
            </div>
            <strong>{{ formatPlayTime(selectedDayTotal) }}</strong>
          </header>

          <div v-if="selectedDaySessions.length" class="gl-session-list">
            <article v-for="session in selectedDaySessions" :key="session.id" class="gl-session-item">
              <span class="gl-session-mark" :class="{ 'is-live': session.endedAt === null }" aria-hidden="true"></span>
              <div class="gl-session-copy">
                <button type="button" class="gl-session-game" @click="emit('select-game', session.gameId)">
                  {{ gameTitle(session.gameId) }}
                </button>
                <span class="gl-session-meta">
                  <span>{{ sessionTimeLabel(session) }}</span>
                  <span class="gl-session-kind" :class="`gl-session-kind--${session.kind}`">{{ session.kind === 'manual' ? '手动记录' : '自动记录' }}</span>
                </span>
                <span v-if="session.interrupted" class="gl-session-warning">上次异常结束，时长已按最后心跳保存</span>
              </div>
              <div class="gl-session-end">
                <strong>{{ formatPlayTime(sessionShare(session)) }}</strong>
                <button
                  v-if="canDelete(session)"
                  type="button"
                  class="gl-icon-button gl-session-delete"
                  :aria-label="`删除 ${gameTitle(session.gameId)} 的这条记录`"
                  :aria-busy="session.id === deletingSessionId"
                  :disabled="readOnly || !!deletingSessionId"
                  title="删除记录"
                  @click="emit('delete-record', session)"
                >
                  <span v-if="session.id === deletingSessionId" class="gl-spinner gl-spinner--small"></span>
                  <AppIcon v-else name="trash" :size="14" />
                </button>
              </div>
            </article>
          </div>

          <div v-else class="gl-day-empty">
            <span class="gl-empty-icon"><AppIcon name="calendar" :size="23" /></span>
            <strong>这一天还没有记录</strong>
            <p>补记一段游玩时间，日历会立即更新。</p>
            <button type="button" class="gl-secondary-button" :disabled="readOnly" @click="emit('add-record', selectedKey)">补记时长</button>
          </div>
        </aside>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { Game, PlaySession } from '../../types/game'
import { calendarMonthSummary, dateKey, formatPlayTime, sessionDayTotals } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'

const props = defineProps<{
  sessions: PlaySession[]
  games: Game[]
  deletingSessionId: string
  readOnly: boolean
}>()

const emit = defineEmits<{
  (event: 'add-record', date: string): void
  (event: 'delete-record', session: PlaySession): void
  (event: 'select-game', id: string): void
}>()

const now = new Date()
const displayYear = ref(now.getFullYear())
const displayMonth = ref(now.getMonth())
const clock = ref(now.getTime())
const todayKey = computed(() => dateKey(new Date(clock.value)))
const selectedKey = ref(todayKey.value)
let clockTimer: ReturnType<typeof setInterval> | undefined
onMounted(() => { clockTimer = setInterval(() => { clock.value = Date.now() }, 30_000) })
onUnmounted(() => { if (clockTimer !== undefined) clearInterval(clockTimer) })
const weekdays = ['一', '二', '三', '四', '五', '六', '日']

const dayTotals = computed(() => sessionDayTotals(props.sessions, clock.value))
const gameMap = computed(() => new Map(props.games.map(game => [game.id, game])))
const monthLabel = computed(() => `${displayYear.value} 年 ${displayMonth.value + 1} 月`)
const calendarCells = computed(() => {
  const firstWeekday = (new Date(displayYear.value, displayMonth.value, 1).getDay() + 6) % 7
  const days = new Date(displayYear.value, displayMonth.value + 1, 0).getDate()
  const cells: Array<number | null> = Array.from({ length: firstWeekday }, () => null)
  for (let day = 1; day <= days; day += 1) cells.push(day)
  while (cells.length % 7 !== 0) cells.push(null)
  return cells
})
const monthSummary = computed(() => calendarMonthSummary(displayYear.value, displayMonth.value, props.sessions, clock.value))
const monthTotal = computed(() => monthSummary.value.totalSeconds)
const monthSessionCount = computed(() => monthSummary.value.sessionCount)
const selectedDayTotal = computed(() => dayTotals.value[selectedKey.value] ?? 0)
const selectedDaySessions = computed(() => props.sessions
  .filter(session => sessionShare(session) > 0)
  .sort((a, b) => b.startedAt - a.startedAt))
const selectedDayTitle = computed(() => new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric', weekday: 'short' }).format(dateFromKey(selectedKey.value)))
const selectedDayLabel = computed(() => {
  const year = selectedKey.value.slice(0, 4)
  return year === String(new Date().getFullYear()) ? '已选日期' : `${year} 年`
})

watch([displayYear, displayMonth], () => {
  const today = new Date()
  selectedKey.value = today.getFullYear() === displayYear.value && today.getMonth() === displayMonth.value
    ? todayKey.value
    : `${displayYear.value}-${String(displayMonth.value + 1).padStart(2, '0')}-01`
})

function dateKeyFor(day: number) {
  return `${displayYear.value}-${String(displayMonth.value + 1).padStart(2, '0')}-${String(day).padStart(2, '0')}`
}

function totalFor(day: number) {
  return dayTotals.value[dateKeyFor(day)] ?? 0
}

function moveMonth(offset: number) {
  const target = new Date(displayYear.value, displayMonth.value + offset, 1)
  displayYear.value = target.getFullYear()
  displayMonth.value = target.getMonth()
}

function goToday() {
  const today = new Date()
  clock.value = today.getTime()
  displayYear.value = today.getFullYear()
  displayMonth.value = today.getMonth()
  selectedKey.value = todayKey.value
}

function dateFromKey(key: string) {
  const [year, month, day] = key.split('-').map(Number)
  return new Date(year, month - 1, day)
}

function sessionBounds(key: string) {
  const start = dateFromKey(key)
  const end = new Date(start)
  end.setDate(end.getDate() + 1)
  return [start.getTime(), end.getTime()] as const
}

function sessionShare(session: PlaySession) {
  const [start, end] = sessionBounds(selectedKey.value)
  const sessionEnd = session.endedAt ?? (session.interrupted
    ? session.startedAt + session.durationSeconds * 1000
    : clock.value)
  const overlap = Math.max(0, Math.min(sessionEnd, end) - Math.max(session.startedAt, start)) / 1000
  return overlap
}

function canDelete(session: PlaySession) {
  return session.kind === 'manual' || session.endedAt !== null
}

function gameTitle(id: string) {
  return gameMap.value.get(id)?.title ?? '已移除的游戏'
}

function sessionTimeLabel(session: PlaySession) {
  const formatter = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false })
  const start = formatter.format(new Date(session.startedAt))
  if (session.endedAt === null) return `${start} 至今`
  return `${start} – ${formatter.format(new Date(session.endedAt))}`
}

function compactTime(seconds: number) {
  if (seconds >= 3600) return `${(seconds / 3600).toFixed(seconds >= 36000 ? 0 : 1)}h`
  return `${Math.max(1, Math.round(seconds / 60))}m`
}

function dayAriaLabel(day: number) {
  const total = totalFor(day)
  return `${displayMonth.value + 1} 月 ${day} 日${total ? `，游玩 ${formatPlayTime(total)}` : '，无记录'}`
}
</script>
