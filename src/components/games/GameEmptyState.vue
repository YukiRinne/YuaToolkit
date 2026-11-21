<template>
  <section class="gl-empty-library" aria-labelledby="gl-empty-title">
    <div class="gl-empty-content">
      <span class="gl-empty-mark"><AppIcon name="game" :size="30" /></span>
      <h2 id="gl-empty-title">这里还没有游戏</h2>
      <p>从游戏可执行文件或整个文件夹开始。资料、封面与游玩时长都会留在这台电脑上。</p>
      <div class="gl-empty-actions">
        <button type="button" class="gl-primary-button" :disabled="busy === 'files'" :aria-busy="busy === 'files'" @click="emit('import-files')">
          <span v-if="busy === 'files'" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="plus" :size="16" />导入可执行文件
        </button>
        <button type="button" class="gl-secondary-button" :disabled="busy === 'folder'" :aria-busy="busy === 'folder'" @click="emit('import-folder')">
          <span v-if="busy === 'folder'" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="folder" :size="16" />导入游戏文件夹
        </button>
        <button v-if="canLoadDemo" type="button" class="gl-text-button" :disabled="busy === 'demo'" :aria-busy="busy === 'demo'" @click="emit('load-demo')">
          <span v-if="busy === 'demo'" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="sparkles" :size="15" />载入演示资料
        </button>
      </div>
      <div class="gl-empty-hints">
        <span><AppIcon name="grid" :size="14" />文件夹扫描会排除安装器与卸载程序</span>
        <span><AppIcon name="image" :size="14" />封面与资料可以稍后补充</span>
        <span><AppIcon name="clock" :size="14" />启动后在后台自动记录时长</span>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import AppIcon from '../AppIcon.vue'

defineProps<{
  canLoadDemo: boolean
  busy: '' | 'refresh' | 'files' | 'folder' | 'export' | 'restore' | 'demo' | 'edit' | 'remove' | 'metadata' | 'record' | 'delete-record'
}>()

const emit = defineEmits<{
  (event: 'import-files'): void
  (event: 'import-folder'): void
  (event: 'load-demo'): void
}>()
</script>
