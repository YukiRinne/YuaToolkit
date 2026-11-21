<template>
  <svg :width="size" :height="size" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class="app-icon">
    <path v-for="(path, index) in paths" :key="index" :d="path" />
  </svg>
</template>

<script setup lang="ts">
import { computed } from 'vue'
const props = withDefaults(defineProps<{ name: string; size?: number }>(), { size: 20 })
const icons: Record<string, string[]> = {
  home: ['M3 10.5 12 3l9 7.5', 'M5 9.5v10A1.5 1.5 0 0 0 6.5 21H10v-6h4v6h3.5a1.5 1.5 0 0 0 1.5-1.5v-10'],
  box: ['M3 7 12 3l9 4v10l-9 4-9-4Z', 'M3 7l9 4 9-4M12 11v10M7.5 5l9 4'],
  layers: ['m12 3 9 4.5-9 4.5-9-4.5Z', 'm3 12 9 4.5 9-4.5M3 16.5 12 21l9-4.5'],
  game: ['M7 7h10c2 0 3.4 1.5 3.7 3.5l1 6c.5 3-2.3 4-4 2L15 16H9l-2.7 2.5c-1.7 2-4.5 1-4-2l1-6C3.6 8.5 5 7 7 7Z', 'M6 11v4M4 13h4M16 11h.01M19 14h.01'],
  settings: ['M4 7h4m4 0h8M4 17h8m4 0h4', 'M9 4h2a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM13 14h2a1 1 0 0 1 1 1v4a1 1 0 0 1-1 1h-2a1 1 0 0 1-1-1v-4a1 1 0 0 1 1-1Z'],
  search: ['M10.5 18a7.5 7.5 0 1 0 0-15 7.5 7.5 0 0 0 0 15Z', 'm16 16 5 5'],
  refresh: ['M20 7A9 9 0 0 0 4 7M4 3v4h4M4 17a9 9 0 0 0 16 0M20 21v-4h-4'],
  folder: ['M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z', 'M3 10h18'],
  arrow: ['M5 12h14m-5-5 5 5-5 5'],
  chevron: ['m9 5 7 7-7 7'],
  chevronDown: ['m5 9 7 7 7-7'],
  collapse: ['M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z', 'M9 3v18', 'm16.5 8.5-3.5 3.5 3.5 3.5'],
  expand: ['M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2Z', 'M9 3v18', 'm13 8.5 3.5 3.5-3.5 3.5'],
  grid: [
    'M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z',
    'M15 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1Z',
    'M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1Z',
    'M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1Z',
  ],
  list: ['M9 5h12M9 12h12M9 19h12M3.5 5h.5M3.5 12h.5M3.5 19h.5'],
  moon: ['M21 13a9 9 0 1 1-10-10 7 7 0 0 0 10 10Z'],
  sun: ['M16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0Z', 'M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5'],
  monitor: ['M4 4h16a1.5 1.5 0 0 1 1.5 1.5v10A1.5 1.5 0 0 1 20 17H4a1.5 1.5 0 0 1-1.5-1.5v-10A1.5 1.5 0 0 1 4 4Z', 'M8 21h8M12 17v4'],
  check: ['m5 12 4 4L19 6'],
  clock: ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z', 'M12 7v5l3 2'],
  info: ['M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0Z', 'M12 11v6M12 7h.01'],
  sparkles: ['m12 3 2.5 6.5L21 12l-6.5 2.5L12 21l-2.5-6.5L3 12l6.5-2.5Z', 'M21 2v4m-2-2h4'],
  heart: ['M20.8 4.6a5.5 5.5 0 0 0-7.8 0L12 5.7l-1.1-1.1a5.5 5.5 0 0 0-7.8 7.8L12 21l8.8-8.6a5.5 5.5 0 0 0 0-7.8Z'],
  play: ['M8 5v14l11-7Z'],
  calendar: ['M5 5h14a1.5 1.5 0 0 1 1.5 1.5v13A1.5 1.5 0 0 1 19 21H5a1.5 1.5 0 0 1-1.5-1.5v-13A1.5 1.5 0 0 1 5 5Z', 'M8 3v4m8-4v4M3.5 10h17', 'M8 14h.01M12 14h.01M16 14h.01M8 18h.01M12 18h.01'],
  edit: ['m14 5 5 5M4 20l4.5-1 10-10a2 2 0 0 0-5-5l-10 10Z'],
  image: ['M5 4h14a1.5 1.5 0 0 1 1.5 1.5v13A1.5 1.5 0 0 1 19 20H5a1.5 1.5 0 0 1-1.5-1.5v-13A1.5 1.5 0 0 1 5 4Z', 'm5 17 5-5 4 4 2-2 3 3M9 9h.01'],
  plus: ['M12 5v14M5 12h14'],
  x: ['M6 6l12 12M18 6 6 18'],
  trash: ['M4 7h16M9 7V4h6v3m-8 0 1 14h8l1-14M10 11v6m4-6v6'],
  download: ['M12 3v12m-5-5 5 5 5-5M4 20h16'],
  upload: ['M12 16V4m-5 5 5-5 5 5M4 20h16'],
  tag: ['M3 3h8l10 10-8 8L3 11ZM7.5 7.5h.01'],
  chevronLeft: ['m15 5-7 7 7 7'],
  chevronRight: ['m9 5 7 7-7 7'],
  external: ['M14 4h6v6m0-6-9 9M19 13v6H5V5h6'],
  more: ['M5 12h.01M12 12h.01M19 12h.01'],
  alert: ['M12 3 2.5 20h19ZM12 9v5m0 3h.01'],
  undo: ['M9 7 4 12l5 5M4 12h10a6 6 0 0 1 6 6v1'],
}
const paths = computed(() => icons[props.name] ?? icons.box)
</script>

<style scoped>
.app-icon { flex-shrink: 0; vertical-align: middle; }
</style>
