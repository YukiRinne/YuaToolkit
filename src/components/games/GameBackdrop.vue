<template>
  <div class="gl-backdrop" aria-hidden="true">
    <GameArtwork class="gl-backdrop-image" :path="displayed.path" :title="displayed.title" kind="backdrop" decorative />
    <GameArtwork
      v-if="previous"
      :key="previous.key"
      class="gl-backdrop-image gl-backdrop-image--leaving"
      :path="previous.path"
      :title="previous.title"
      kind="backdrop"
      decorative
      @animationend="previous = null"
    />
    <div class="gl-backdrop-mask"></div>
  </div>
</template>

<script setup lang="ts">
import { ref, watch } from 'vue'
import { gameImageUrl } from '../../api/games'
import GameArtwork from './GameArtwork.vue'

const props = defineProps<{ path: string; fallbackPath: string; title: string }>()
const displayed = ref({ path: '', title: props.title })
const previous = ref<{ path: string; title: string; key: number } | null>(null)
let generation = 0

// Keep the current art visible until the next image is decoded. A newer selection
// cancels pending loads, so slow images cannot overwrite the selected game.
watch(() => [props.path, props.fallbackPath, props.title] as const, async ([path, fallbackPath, title], _, onCleanup) => {
  const key = ++generation
  let cancelled = false
  let cancelLoad = () => {}
  onCleanup(() => { cancelled = true; cancelLoad() })

  async function preload(candidate: string): Promise<boolean> {
    if (!candidate) return false
    return new Promise(resolve => {
      const img = new Image()
      const finish = (ok: boolean) => {
        img.onload = null
        img.onerror = null
        resolve(ok)
      }
      cancelLoad = () => finish(false)
      img.onload = async () => {
        try { await img.decode() } catch { /* A loaded image can still be displayed. */ }
        finish(true)
      }
      img.onerror = () => finish(false)
      img.src = gameImageUrl(candidate)
    })
  }

  let nextPath = ''
  for (const candidate of new Set([path, fallbackPath].filter(Boolean))) {
    if (cancelled) return
    if (candidate === displayed.value.path || await preload(candidate)) {
      nextPath = candidate
      break
    }
  }
  if (cancelled) return
  if (nextPath !== displayed.value.path || (!nextPath && title !== displayed.value.title)) {
    previous.value = { ...displayed.value, key }
  }
  displayed.value = { path: nextPath, title }
}, { immediate: true })
</script>

<style scoped>
.gl-backdrop { overflow: hidden; pointer-events: none; user-select: none; background: var(--background); }
.gl-backdrop-image { position: absolute; inset: 0; width: 100%; height: 100%; }
.gl-backdrop-image :deep(img) { width: 100%; height: 100%; display: block; object-fit: cover; object-position: center; }
.gl-backdrop-image :deep(.gl-artwork-fallback) { position: absolute; inset: 0; }
.gl-backdrop-image--leaving { z-index: 1; animation: gl-backdrop-fade 500ms ease forwards; }
.gl-backdrop-mask {
  position: absolute; z-index: 2; inset: 0;
  background: linear-gradient(90deg, rgba(0, 0, 0, .08), transparent 18%),
    radial-gradient(ellipse at 55% 16%, color-mix(in srgb, var(--primary) 7%, transparent), transparent 55%);
}
@keyframes gl-backdrop-fade { from { opacity: 1; } to { opacity: 0; } }
@media (prefers-reduced-motion: reduce) { .gl-backdrop-image--leaving { animation-duration: .01ms; } }
</style>
