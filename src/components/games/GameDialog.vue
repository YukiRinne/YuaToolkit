<template>
  <Teleport to="body">
    <dialog
      ref="dialogRef"
      class="gl-dialog"
      :class="`gl-dialog--${size}`"
      :aria-labelledby="titleId"
      :aria-describedby="description ? descriptionId : undefined"
      @cancel.prevent="requestClose"
      @close="handleClosed"
    >
      <div class="gl-dialog-shell">
        <header class="gl-dialog-header">
          <div>
            <p v-if="eyebrow" class="gl-dialog-eyebrow">{{ eyebrow }}</p>
            <h2 :id="titleId">{{ title }}</h2>
            <p v-if="description" :id="descriptionId" class="gl-dialog-description">{{ description }}</p>
          </div>
          <button type="button" class="gl-icon-button gl-dialog-close" aria-label="关闭对话框" title="关闭" :disabled="closeDisabled" @click="requestClose">
            <AppIcon name="x" :size="18" />
          </button>
        </header>
        <div class="gl-dialog-content">
          <slot />
        </div>
        <footer v-if="$slots.footer" class="gl-dialog-footer">
          <slot name="footer" />
        </footer>
      </div>
    </dialog>
  </Teleport>
</template>

<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue'
import AppIcon from '../AppIcon.vue'

const props = withDefaults(defineProps<{
  open: boolean
  title: string
  description?: string
  eyebrow?: string
  size?: 'small' | 'medium' | 'large' | 'drawer'
  closeDisabled?: boolean
}>(), {
  description: '',
  eyebrow: '',
  size: 'medium',
  closeDisabled: false,
})

const emit = defineEmits<{ (event: 'close'): void }>()
const dialogRef = ref<HTMLDialogElement | null>(null)
const titleId = `game-dialog-title-${useId()}`
const descriptionId = `game-dialog-description-${useId()}`
let previousFocus: HTMLElement | null = null
let hasOpenLock = false

function lockPageScroll() {
  if (hasOpenLock) return
  const root = document.documentElement
  const count = Number(root.dataset.gameDialogLocks ?? 0)
  if (count === 0) root.classList.add('game-dialog-open')
  root.dataset.gameDialogLocks = String(count + 1)
  hasOpenLock = true
}

function unlockPageScroll() {
  if (!hasOpenLock) return
  hasOpenLock = false
  const root = document.documentElement
  const count = Math.max(0, Number(root.dataset.gameDialogLocks ?? 1) - 1)
  if (count === 0) {
    root.classList.remove('game-dialog-open')
    delete root.dataset.gameDialogLocks
  } else {
    root.dataset.gameDialogLocks = String(count)
  }
}

async function openDialog() {
  await nextTick()
  const dialog = dialogRef.value
  if (!props.open || !dialog || dialog.open || !dialog.isConnected) return
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null
  lockPageScroll()
  dialog.showModal()
  await nextTick()
  const preferred = dialog.querySelector<HTMLElement>('[data-autofocus]')
    ?? dialog.querySelector<HTMLElement>('input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled])')
  preferred?.focus()
}

function requestClose() {
  if (!props.closeDisabled) emit('close')
}

function handleClosed() {
  if (dialogRef.value?.open) return
  unlockPageScroll()
  const focusTarget = previousFocus
  previousFocus = null
  nextTick(() => {
    const anotherDialogOpen = Array.from(document.querySelectorAll('dialog')).some(dialog => dialog.open)
    if (!anotherDialogOpen && focusTarget?.isConnected) focusTarget.focus()
  })
}

watch(() => props.open, open => {
  if (open) void openDialog()
  else if (dialogRef.value?.open) dialogRef.value.close()
}, { immediate: true })

onBeforeUnmount(() => {
  const dialog = dialogRef.value
  if (dialog?.open) dialog.close()
  previousFocus = null
  unlockPageScroll()
})
</script>
