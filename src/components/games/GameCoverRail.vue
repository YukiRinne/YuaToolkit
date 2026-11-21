<template>
  <nav class="gl-cover-rail" aria-label="游戏封面列表">
    <button type="button" class="gl-rail-arrow gl-rail-arrow--left" aria-label="向前查看封面" :disabled="!canScrollPrev" @click="scrollByPage(-1)">
      <AppIcon name="chevronLeft" :size="18" />
    </button>
    <div ref="trackRef" class="gl-cover-rail-track" @wheel="scrollByWheel" @scroll="updateScrollState">
      <button
        v-for="(game, index) in games"
        :key="game.id"
        :ref="element => setCardRef(game.id, element)"
        type="button"
        class="gl-rail-card"
        :class="{ 'is-selected': game.id === selectedId, 'is-running': activeIds.includes(game.id) }"
        :aria-label="`${game.title}${game.favorite ? '，已收藏' : ''}${activeIds.includes(game.id) ? '，正在运行' : ''}`"
        :aria-pressed="game.id === selectedId"
        :aria-current="game.id === selectedId ? 'true' : undefined"
        @click="emit('select', game.id)"
        @keydown="handleCardKeydown($event, index)"
      >
        <GameArtwork :path="game.coverPath" :title="game.title" kind="thumb" decorative />
        <span class="gl-rail-shade" aria-hidden="true"></span>
        <span class="gl-rail-title">{{ game.title }}</span>
        <span v-if="game.favorite" class="gl-rail-favorite" aria-hidden="true"><AppIcon name="heart" :size="12" /></span>
        <span v-if="activeIds.includes(game.id)" class="gl-rail-running" aria-label="正在运行">
          <span></span>运行中
        </span>
      </button>
    </div>
    <div
      ref="scrollbarRef"
      class="gl-rail-scrollbar"
      :class="{ 'is-disabled': maxScroll === 0 }"
      role="scrollbar"
      aria-label="拖动浏览游戏列表"
      aria-orientation="horizontal"
      :aria-valuemin="0"
      :aria-valuemax="Math.round(maxScroll)"
      :aria-valuenow="Math.round(scrollPosition)"
      :tabindex="maxScroll > 0 ? 0 : -1"
      @pointerdown.self="jumpToPointer"
      @keydown="handleScrollbarKeydown"
    >
      <div
        class="gl-rail-scrollbar-thumb"
        :style="thumbStyle"
        @pointerdown="startDrag"
        @pointermove="moveDrag"
        @pointerup="endDrag"
        @pointercancel="endDrag"
        @lostpointercapture="dragStart = null"
      ></div>
    </div>
    <span class="gl-rail-fade gl-rail-fade--left" aria-hidden="true"></span>
    <span class="gl-rail-fade gl-rail-fade--right" aria-hidden="true"></span>
    <button type="button" class="gl-rail-arrow gl-rail-arrow--right" aria-label="向后查看封面" :disabled="!canScrollNext" @click="scrollByPage(1)">
      <AppIcon name="chevronRight" :size="18" />
    </button>
  </nav>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { Game } from '../../types/game'
import AppIcon from '../AppIcon.vue'
import GameArtwork from './GameArtwork.vue'

const props = defineProps<{
  games: Game[]
  selectedId: string
  activeIds: string[]
}>()

const emit = defineEmits<{ (event: 'select', id: string): void }>()
const cardRefs = new Map<string, HTMLElement>()
const trackRef = ref<HTMLElement | null>(null)
const canScrollPrev = ref(false)
const canScrollNext = ref(false)
const scrollbarRef = ref<HTMLElement | null>(null)
const scrollPosition = ref(0)
const maxScroll = ref(0)
const viewportRatio = ref(1)
let dragStart: { x: number; left: number } | null = null
const thumbStyle = computed(() => ({
  width: `max(48px, ${viewportRatio.value * 100}%)`,
  left: `${maxScroll.value ? scrollPosition.value / maxScroll.value * 100 : 0}%`,
  transform: `translateX(-${maxScroll.value ? scrollPosition.value / maxScroll.value * 100 : 0}%)`,
}))
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)')
let resizeObserver: ResizeObserver | null = null

function setCardRef(id: string, element: unknown) {
  if (element instanceof HTMLElement) cardRefs.set(id, element)
  else cardRefs.delete(id)
}

function scrollByWheel(event: WheelEvent) {
  const track = trackRef.value
  if (!track || event.ctrlKey || track.scrollWidth <= track.clientWidth + 1) return
  const primaryDelta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX
  if (!primaryDelta) return
  const multiplier = event.deltaMode === WheelEvent.DOM_DELTA_LINE
    ? 16
    : event.deltaMode === WheelEvent.DOM_DELTA_PAGE ? track.clientWidth : 1
  event.preventDefault()
  track.scrollLeft += primaryDelta * multiplier
}

function scrollByPage(direction: -1 | 1) {
  const track = trackRef.value
  if (!track) return
  track.scrollTo({
    left: track.scrollLeft + direction * Math.max(180, track.clientWidth * .72),
    behavior: reducedMotion.matches ? 'auto' : 'smooth',
  })
}

function setThumbPosition(left: number) {
  const bar = scrollbarRef.value
  const track = trackRef.value
  const thumb = bar?.querySelector<HTMLElement>('.gl-rail-scrollbar-thumb')
  if (!bar || !track || !thumb) return
  const travel = bar.clientWidth - thumb.offsetWidth
  track.scrollLeft = travel > 0 ? Math.min(1, Math.max(0, left / travel)) * maxScroll.value : 0
}

function jumpToPointer(event: PointerEvent) {
  const bar = scrollbarRef.value
  const thumb = bar?.querySelector<HTMLElement>('.gl-rail-scrollbar-thumb')
  if (bar && thumb) setThumbPosition(event.clientX - bar.getBoundingClientRect().left - thumb.offsetWidth / 2)
}

function startDrag(event: PointerEvent) {
  if (!maxScroll.value || !scrollbarRef.value) return
  const thumb = event.currentTarget as HTMLElement
  thumb.setPointerCapture(event.pointerId)
  dragStart = { x: event.clientX, left: thumb.getBoundingClientRect().left - scrollbarRef.value.getBoundingClientRect().left }
  event.preventDefault()
}

function moveDrag(event: PointerEvent) {
  if (dragStart) setThumbPosition(dragStart.left + event.clientX - dragStart.x)
}

function endDrag(event: PointerEvent) {
  dragStart = null
  const thumb = event.currentTarget as HTMLElement
  if (thumb.hasPointerCapture(event.pointerId)) thumb.releasePointerCapture(event.pointerId)
}

function handleScrollbarKeydown(event: KeyboardEvent) {
  const track = trackRef.value
  if (!track || !maxScroll.value) return
  const step = Math.max(80, track.clientWidth * .2)
  if (event.key === 'ArrowLeft') track.scrollLeft -= step
  else if (event.key === 'ArrowRight') track.scrollLeft += step
  else if (event.key === 'PageUp') track.scrollLeft -= track.clientWidth * .9
  else if (event.key === 'PageDown') track.scrollLeft += track.clientWidth * .9
  else if (event.key === 'Home') track.scrollLeft = 0
  else if (event.key === 'End') track.scrollLeft = maxScroll.value
  else return
  event.preventDefault()
}

function updateScrollState() {
  const track = trackRef.value
  if (!track) return
  maxScroll.value = Math.max(0, track.scrollWidth - track.clientWidth)
  scrollPosition.value = Math.min(maxScroll.value, Math.max(0, track.scrollLeft))
  viewportRatio.value = track.scrollWidth ? Math.min(1, track.clientWidth / track.scrollWidth) : 1
  canScrollPrev.value = track.scrollLeft > 2
  canScrollNext.value = track.scrollLeft + track.clientWidth < track.scrollWidth - 2
}

function ensureCardVisible(id: string) {
  const track = trackRef.value
  const card = cardRefs.get(id)
  if (!track || !card) return
  const trackRect = track.getBoundingClientRect()
  const cardRect = card.getBoundingClientRect()
  const leftEdge = cardRect.left - trackRect.left + track.scrollLeft
  const rightEdge = leftEdge + cardRect.width
  const edgePadding = 18
  let nextLeft: number | null = null
  if (leftEdge < track.scrollLeft + edgePadding) nextLeft = leftEdge - edgePadding
  else if (rightEdge > track.scrollLeft + track.clientWidth - edgePadding) {
    nextLeft = rightEdge - track.clientWidth + edgePadding
  }
  if (nextLeft === null) return
  track.scrollTo({
    left: Math.max(0, nextLeft),
    behavior: reducedMotion.matches ? 'auto' : 'smooth',
  })
}

async function handleCardKeydown(event: KeyboardEvent, index: number) {
  let nextIndex = index
  if (event.key === 'ArrowLeft') nextIndex = Math.max(0, index - 1)
  else if (event.key === 'ArrowRight') nextIndex = Math.min(props.games.length - 1, index + 1)
  else if (event.key === 'Home') nextIndex = 0
  else if (event.key === 'End') nextIndex = props.games.length - 1
  else return
  event.preventDefault()
  const nextGame = props.games[nextIndex]
  if (!nextGame) return
  emit('select', nextGame.id)
  await nextTick()
  ensureCardVisible(nextGame.id)
  cardRefs.get(nextGame.id)?.focus({ preventScroll: true })
}

watch([() => props.selectedId, () => props.games.length], async ([id]) => {
  await nextTick()
  ensureCardVisible(id)
  updateScrollState()
}, { immediate: true })

onMounted(() => {
  updateScrollState()
  resizeObserver = new ResizeObserver(updateScrollState)
  if (trackRef.value) resizeObserver.observe(trackRef.value)
})

onBeforeUnmount(() => resizeObserver?.disconnect())
</script>
