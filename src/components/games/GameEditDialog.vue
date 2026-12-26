<template>
  <GameDialog
    :open="open"
    title="编辑游戏资料"
    :description="`${game?.title ?? '游戏'} · 本地资料修改后会立即保存`"
    eyebrow="GAME DETAILS"
    size="large"
    :close-disabled="saving || removing"
    @close="emit('close')"
  >
    <form v-if="game" class="gl-form" @submit.prevent="submit">
      <div class="gl-form-section">
        <div class="gl-form-section-heading">
          <div>
            <h3>基础信息</h3>
            <p>{{ metadataBlocked || '标题和标签会同步用于搜索与筛选。' }}</p>
          </div>
          <button type="button" class="gl-secondary-button" :disabled="saving || removing || !!metadataBlocked" :title="metadataBlocked || undefined" @click="emit('metadata')"><AppIcon name="sparkles" :size="15" />匹配网络资料</button>
        </div>
        <div class="gl-form-grid">
          <label class="gl-field gl-field--wide">
            <span>游戏标题</span>
            <input v-model.trim="form.title" data-autofocus autocomplete="off" required maxlength="240" />
          </label>
          <label class="gl-field gl-field--wide">
            <span>原始标题</span>
            <input v-model.trim="form.originalTitle" autocomplete="off" maxlength="240" placeholder="日文、英文或作品原名" />
          </label>
          <label class="gl-field">
            <span>开发商</span>
            <input v-model.trim="form.developer" autocomplete="off" maxlength="160" />
          </label>
          <label class="gl-field">
            <span>发行日期</span>
            <input v-model.trim="form.releaseDate" autocomplete="off" maxlength="40" placeholder="例如 2024-03-29" />
          </label>
          <label class="gl-field">
            <span>游玩状态</span>
            <select v-model="form.status">
              <option v-for="option in statusOptions" :key="option.value" :value="option.value">{{ option.label }}</option>
            </select>
          </label>
          <label class="gl-field gl-field--check">
            <input v-model="form.favorite" type="checkbox" />
            <span>加入收藏</span>
          </label>
          <label class="gl-field gl-field--wide">
            <span>标签</span>
            <textarea v-model="form.tags" aria-label="标签" aria-describedby="game-edit-tags-help" rows="3" placeholder="每行输入一个标签"></textarea>
            <small id="game-edit-tags-help">每行一个标签，使用原词编辑。已有标签会保留原始语言与来源信息。</small>
          </label>
          <label class="gl-field gl-field--wide">
            <span>简介</span>
            <textarea v-model="form.description" rows="5" maxlength="4000" placeholder="补充关于这部作品的介绍"></textarea>
          </label>
        </div>
      </div>

      <div class="gl-form-section">
        <div class="gl-form-section-heading">
          <div>
            <h3>启动信息</h3>
            <p>修改路径不会移动或删除游戏文件。</p>
          </div>
          <span v-if="game.metadataSource" class="gl-source-chip">{{ game.metadataSource }}</span>
        </div>
        <div class="gl-form-grid">
          <label class="gl-field gl-field--wide">
            <span>可执行文件</span>
            <input v-model.trim="form.executable" autocomplete="off" spellcheck="false" />
          </label>
          <label class="gl-field gl-field--wide">
            <span>工作目录</span>
            <input v-model.trim="form.workingDir" autocomplete="off" spellcheck="false" />
          </label>
        </div>
      </div>

      <p v-if="error" class="gl-form-error" role="alert"><AppIcon name="alert" :size="15" />{{ error }}</p>
    </form>

    <template #footer>
      <div class="gl-dialog-footer-split">
        <button type="button" class="gl-danger-button" :disabled="saving || removing || readOnly" @click="emit('remove')">
          <span v-if="removing" class="gl-spinner gl-spinner--small"></span><AppIcon v-else name="trash" :size="15" />从游戏库移除
        </button>
        <div>
          <button type="button" class="gl-secondary-button" :disabled="saving || removing" @click="emit('close')">取消</button>
          <button type="button" class="gl-primary-button" :disabled="saving || removing || !game || readOnly" :aria-busy="saving" @click="submit">
            <span v-if="saving" class="gl-spinner gl-spinner--small"></span>{{ saving ? '正在保存' : '保存修改' }}
          </button>
        </div>
      </div>
    </template>
  </GameDialog>
</template>

<script setup lang="ts">
import { reactive, watch } from 'vue'
import type { Game, GamePatch, GameStatus, GameTag } from '../../types/game'
import { getTagOriginalName } from '../../utils/game-library'
import AppIcon from '../AppIcon.vue'
import GameDialog from './GameDialog.vue'

const props = defineProps<{
  open: boolean
  game: Game | null
  saving: boolean
  removing: boolean
  readOnly: boolean
  metadataBlocked: string
  error: string
}>()

const emit = defineEmits<{
  (event: 'close'): void
  (event: 'save', patch: GamePatch): void
  (event: 'remove'): void
  (event: 'metadata'): void
}>()

const statusOptions: Array<{ value: GameStatus; label: string }> = [
  { value: 'unplayed', label: '未开始' },
  { value: 'playing', label: '游玩中' },
  { value: 'finished', label: '已通关' },
  { value: 'onhold', label: '搁置' },
  { value: 'dropped', label: '弃置' },
]

const form = reactive({
  title: '',
  originalTitle: '',
  developer: '',
  releaseDate: '',
  description: '',
  executable: '',
  workingDir: '',
  tags: '',
  favorite: false,
  status: 'unplayed' as GameStatus,
})

let originalTags: GameTag[] = []
let originalTagText = ''
let initialForm = { ...form }

function resetForm(game: Game | null) {
  originalTags = (game?.tags ?? []).map(tag => ({ ...tag }))
  form.title = game?.title ?? ''
  form.originalTitle = game?.originalTitle ?? ''
  form.developer = game?.developer ?? ''
  form.releaseDate = game?.releaseDate ?? ''
  form.description = game?.description ?? ''
  form.executable = game?.executable ?? ''
  form.workingDir = game?.workingDir ?? ''
  originalTagText = originalTags.map(getTagOriginalName).join('\n')
  form.tags = originalTagText
  form.favorite = game?.favorite ?? false
  form.status = game?.status ?? 'unplayed'
  initialForm = { ...form }
}

watch([() => props.open, () => props.game?.id], ([open]) => {
  if (open) resetForm(props.game)
}, { immediate: true })

function submit() {
  if (props.saving || props.removing || !props.game || props.readOnly) return
  const patch: GamePatch = {}
  for (const key of ['title', 'originalTitle', 'developer', 'releaseDate', 'executable', 'workingDir'] as const) {
    if (form[key] !== initialForm[key]) patch[key] = form[key].trim()
  }
  if (patch.title === '') patch.title = initialForm.title
  if (form.description !== initialForm.description) patch.description = form.description
  if (form.tags !== originalTagText) {
    const remaining = [...originalTags]
    patch.tags = form.tags.split(/\r?\n/).map(value => value.trim()).filter(Boolean).map(value => {
      const index = remaining.findIndex(tag => getTagOriginalName(tag) === value || tag.name === value)
      const existing = index >= 0 ? remaining.splice(index, 1)[0] : undefined
      return existing ? { ...existing } : { name: value }
    })
  }
  if (form.favorite !== initialForm.favorite) patch.favorite = form.favorite
  if (form.status !== initialForm.status) patch.status = form.status
  emit('save', patch)
}
</script>
