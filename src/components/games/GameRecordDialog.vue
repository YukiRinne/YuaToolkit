<template>
  <GameDialog
    :open="open"
    title="记录游玩时长"
    description="补记一次已经结束的游玩。跨过午夜的时长会分摊到对应日期。"
    eyebrow="MANUAL SESSION"
    size="small"
    :close-disabled="saving"
    @close="emit('close')"
  >
    <form class="gl-form" @submit.prevent="submit">
      <label class="gl-field">
        <span>游戏</span>
        <select v-model="form.gameId" data-autofocus required>
          <option v-for="game in games" :key="game.id" :value="game.id">{{ game.title }}</option>
        </select>
      </label>
      <div class="gl-form-grid">
        <label class="gl-field">
          <span>开始日期</span>
          <input v-model="form.date" type="date" required />
        </label>
        <label class="gl-field">
          <span>开始时间</span>
          <input v-model="form.time" type="time" required />
        </label>
        <label class="gl-field">
          <span>小时</span>
          <input v-model.number="form.hours" type="number" min="0" max="99" step="1" inputmode="numeric" />
        </label>
        <label class="gl-field">
          <span>分钟</span>
          <input v-model.number="form.minutes" type="number" min="0" max="59" step="1" inputmode="numeric" />
        </label>
      </div>
      <div class="gl-quick-durations" role="group" aria-label="快速选择时长">
        <button v-for="preset in presets" :key="preset.label" type="button" :class="{ active: form.hours * 60 + form.minutes === preset.minutes }" @click="setPreset(preset.minutes)">{{ preset.label }}</button>
      </div>
      <p class="gl-form-help">将记录 <strong>{{ formatPlayTime(durationSeconds) }}</strong>，保存后计入作品总时长与日历。</p>
      <p v-if="error" class="gl-form-error" role="alert"><AppIcon name="alert" :size="15" />{{ error }}</p>
    </form>

    <template #footer>
      <div class="gl-dialog-footer-split">
        <p class="gl-footer-note">手动记录可随时删除</p>
        <div>
          <button type="button" class="gl-secondary-button" :disabled="saving" @click="emit('close')">取消</button>
          <button type="button" class="gl-primary-button" :disabled="!canSubmit || saving" :aria-busy="saving" @click="submit">
            <span v-if="saving" class="gl-spinner gl-spinner--small"></span>{{ saving ? '正在保存' : '保存记录' }}
          </button>
        </div>
      </div>
    </template>
  </GameDialog>
</template>

<script setup lang="ts">
import { computed, reactive, watch } from 'vue'
import type { Game } from '../../types/game'
import { formatPlayTime } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameDialog from './GameDialog.vue'

const props = defineProps<{
  open: boolean
  games: Game[]
  initialGameId: string
  initialDate: string
  saving: boolean
  readOnly: boolean
  error: string
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'save', payload: { gameId: string; startedAt: number; durationSeconds: number }): void
}>()

const presets = [
  { label: '30 分钟', minutes: 30 },
  { label: '1 小时', minutes: 60 },
  { label: '2 小时', minutes: 120 },
  { label: '4 小时', minutes: 240 },
]

const form = reactive({
  gameId: '',
  date: '',
  time: '20:00',
  hours: 1,
  minutes: 0,
})

const durationSeconds = computed(() => Math.max(0, Number(form.hours || 0) * 3600 + Number(form.minutes || 0) * 60))
const canSubmit = computed(() => !props.readOnly && !!form.gameId && !!form.date && !!form.time &&
  Number.isInteger(form.hours) && form.hours >= 0 && form.hours <= 99 &&
  Number.isInteger(form.minutes) && form.minutes >= 0 && form.minutes <= 59 && durationSeconds.value > 0)

watch(() => props.open, open => {
  if (!open) return
  const availableId = props.games.some(game => game.id === props.initialGameId) ? props.initialGameId : props.games[0]?.id ?? ''
  form.gameId = availableId
  form.date = props.initialDate || localDateKey(new Date())
  form.time = '20:00'
  form.hours = 1
  form.minutes = 0
  const today = new Date()
  if (form.date === localDateKey(today)) {
    const start = new Date(today.getTime() - 60 * 60 * 1000)
    form.date = localDateKey(start)
    form.time = `${String(start.getHours()).padStart(2, '0')}:${String(start.getMinutes()).padStart(2, '0')}`
  }
}, { immediate: true })

function localDateKey(date: Date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`
}

function setPreset(minutes: number) {
  form.hours = Math.floor(minutes / 60)
  form.minutes = minutes % 60
}

function submit() {
  if (!canSubmit.value || props.saving) return
  const [year, month, day] = form.date.split('-').map(Number)
  const [hour, minute] = form.time.split(':').map(Number)
  const startedAt = new Date(year, month - 1, day, hour, minute, 0, 0).getTime()
  emit('save', { gameId: form.gameId, startedAt, durationSeconds: durationSeconds.value })
}
</script>
