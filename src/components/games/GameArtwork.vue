<template>
  <div class="gl-artwork" :class="[`gl-artwork--${kind}`, `gl-artwork--tone-${tone}`]" :aria-hidden="decorative ? 'true' : undefined" :role="decorative ? undefined : 'img'" :aria-label="decorative ? undefined : label">
    <img v-if="source && !failed" :src="source" :alt="decorative ? '' : label" draggable="false" @error="failed = true" />
    <div v-else class="gl-artwork-fallback">
      <span class="gl-artwork-monogram">{{ monogram }}</span>
      <span class="gl-artwork-title">{{ title }}</span>
      <span class="gl-artwork-lines" aria-hidden="true"></span>
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { gameImageUrl } from '../../api/games'

const props = withDefaults(defineProps<{
  path?: string
  title: string
  kind?: 'cover' | 'thumb' | 'backdrop'
  decorative?: boolean
}>(), {
  path: '',
  kind: 'cover',
  decorative: false,
})

const failed = ref(false)
const source = computed(() => props.path ? gameImageUrl(props.path) : '')
const monogram = computed(() => Array.from(props.title.trim()).slice(0, 2).join('').toUpperCase() || 'YU')
const label = computed(() => props.title ? `${props.title} 封面` : '游戏封面')
const tone = computed(() => {
  let hash = 0
  for (const char of props.title) hash = (hash * 31 + char.codePointAt(0)!) % 997
  return hash % 6
})

watch(source, () => { failed.value = false })
</script>
