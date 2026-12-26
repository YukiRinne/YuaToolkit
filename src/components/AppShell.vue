<template>
  <div class="shell">
    <div class="ambient-orb ambient-orb-primary" aria-hidden="true"></div>
    <div class="ambient-orb ambient-orb-accent" aria-hidden="true"></div>

    <aside class="nav" :class="{ collapsed: navCollapsed }">
      <button class="nav-brand" aria-label="返回工具箱首页" @click="navigate('home')">
        <img class="brand-logo" src="/brand/yuatoolkit.png" alt="" aria-hidden="true" width="38" height="38" draggable="false" />
        <span class="brand-copy"><strong>YuaToolkit</strong><small>VISUAL NOVEL WORKSPACE</small></span>
      </button>
      <div class="nav-section-label">我的工作台</div>
      <nav class="nav-items" aria-label="主导航">
        <button
          v-for="item in workspaceNav"
          :key="item.key"
          class="nav-item"
          :class="{ active: store.currentNav === item.key }"
          :aria-current="store.currentNav === item.key ? 'page' : undefined"
          :title="item.label"
          @click="navigate(item.key)"
        >
          <AppIcon :name="item.icon" :size="18" />
          <span class="nav-label">{{ item.label }}</span>
          <span v-if="navCount(item.key) !== null" class="nav-count">{{ navCount(item.key) }}</span>
        </button>
      </nav>
      <div class="sidebar-guide">
        <div class="guide-head">
          <span class="guide-icon"><AppIcon name="folder" :size="16" /></span>
          <strong>让工具各就各位</strong>
        </div>
        <p>放入工具文件夹，重新扫描<br>就能在这里找到它。</p>
        <button @click="handleOpenDir">打开工具目录 <AppIcon name="arrow" :size="14" /></button>
      </div>
      <div class="nav-foot">
        <button
          class="nav-item settings-nav"
          :class="{ active: store.currentNav === 'settings' }"
          :aria-current="store.currentNav === 'settings' ? 'page' : undefined"
          title="设置"
          @click="navigate('settings')"
        >
          <AppIcon name="settings" :size="18" /><span class="nav-label">设置</span>
        </button>
        <button
          class="nav-item theme-nav"
          :aria-label="preferences.isDark ? '切换浅色主题' : '切换深色主题'"
          :title="preferences.isDark ? '切换浅色主题' : '切换深色主题'"
          @click="preferences.toggleTheme()"
        >
          <AppIcon :name="preferences.isDark ? 'sun' : 'moon'" :size="18" /><span class="nav-label">{{ preferences.isDark ? '浅色主题' : '深色主题' }}</span>
        </button>
        <div class="nav-version">
          <span>v{{ appVersion }}</span>
          <button
            class="icon-button collapse-btn"
            :aria-label="navCollapsed ? '展开侧栏' : '折叠侧栏'"
            :title="navCollapsed ? '展开侧栏' : '折叠侧栏'"
            :aria-expanded="!navCollapsed"
            @click="navCollapsed = !navCollapsed"
          >
            <AppIcon :name="navCollapsed ? 'expand' : 'collapse'" :size="17" />
          </button>
        </div>
      </div>
    </aside>

    <div class="main-area">
      <header class="topbar">
        <div class="topbar-glass">
          <div class="topbar-left">
            <span class="breadcrumb-root">工作台</span>
            <AppIcon name="chevron" :size="12" />
            <span class="page-title">{{ currentPageTitle }}</span>
            <span class="topbar-divider" aria-hidden="true"></span>
            <span
              class="status-pill"
              :class="statusClass"
              :title="statusText"
            >
              <span class="status-dot" :class="statusClass"></span>
              <span class="status-text">{{ statusText }}</span>
            </span>
          </div>
          <div class="topbar-right">
            <n-input
              ref="searchInput"
              v-model:value="searchKeyword"
              :placeholder="isGamePage ? '搜索游戏、开发商或标签…' : '搜索工具…'"
              clearable
              class="search-input"
              :aria-label="isGamePage ? '搜索游戏' : '搜索工具'"
              :disabled="!isToolsPage && !isGamePage"
            >
              <template #prefix><AppIcon name="search" :size="16" /></template>
              <template #suffix><kbd v-if="!searchKeyword">Ctrl K</kbd></template>
            </n-input>
            <button
              class="icon-button topbar-theme-btn"
              :aria-label="preferences.isDark ? '切换浅色主题' : '切换深色主题'"
              :title="preferences.isDark ? '切换浅色主题' : '切换深色主题'"
              @click="preferences.toggleTheme()"
            >
              <AppIcon :name="preferences.isDark ? 'sun' : 'moon'" :size="17" />
            </button>
          </div>
        </div>
      </header>

      <main ref="contentArea" class="content">
        <div class="content-inner">
          <template v-if="isToolsPage">
            <div class="page-heading tools-heading">
              <div><h1>{{ pageHeading }}</h1><p>{{ pageDescription }}</p></div>
              <div class="page-actions">
                <n-button :loading="store.loading" @click="handleRefresh"><template #icon><AppIcon name="refresh" :size="16" /></template>重新扫描</n-button>
                <n-button type="primary" @click="handleOpenDir"><template #icon><AppIcon name="folder" :size="16" /></template>打开工具目录</n-button>
              </div>
            </div>

            <div v-if="store.currentNav === 'home'" class="bento-overview">
              <section class="welcome-banner" aria-label="工具箱介绍">
                <div class="welcome-copy">
                  <span class="welcome-eyebrow"><span></span> YOUR GALGAME, YOUR WORKSPACE</span>
                  <h2>把热爱，整理得井井有条。</h2>
                  <p>从资源解包到立绘合成，让每一个工具触手可及。</p>
                  <div class="welcome-links">
                    <button @click="navigate('unpack')">探索解包工具 <AppIcon name="arrow" :size="14" /></button>
                    <button @click="navigate('compose')">立绘与 CG 合成 <AppIcon name="arrow" :size="14" /></button>
                  </div>
                </div>
                <WorkbenchArt class="welcome-art" />
              </section>
              <div class="stats-row" aria-label="工具概览">
                <div class="stat-card">
                  <span class="stat-icon"><AppIcon name="box" :size="20" /></span>
                  <div>
                    <div class="stat-label">工具总数</div>
                    <div class="stat-value">{{ addedTools.length }}<small>个工具</small></div>
                  </div>
                  <span class="stat-meta">随时取用</span>
                </div>
                <div class="stat-card">
                  <span class="stat-icon stat-icon-green"><AppIcon name="check" :size="20" /></span>
                  <div>
                    <div class="stat-label">可用工具</div>
                    <div class="stat-value">{{ addedTools.length }}<small>个就绪</small></div>
                  </div>
                  <span class="stat-meta">全部就绪</span>
                </div>
                <div class="stat-card">
                  <span class="stat-icon stat-icon-accent"><AppIcon name="layers" :size="20" /></span>
                  <div>
                    <div class="stat-label">工具分类</div>
                    <div class="stat-value">{{ addedCategories.length }}<small>个分类</small></div>
                  </div>
                  <span class="stat-meta">各有所长</span>
                </div>
              </div>
            </div>

            <section class="library-section" aria-label="工具列表">
              <div class="library-heading">
                <div><h2>{{ store.keyword.trim() ? '搜索结果' : '工具库' }}</h2><span>{{ visibleTools.length }} 个工具</span></div>
                <span class="library-hint">双击卡片启动 · 右键查看更多</span>
              </div>
              <div class="library-toolbar">
                <div class="category-filters" role="group" aria-label="按分类筛选">
                  <button :class="{ active: activeCategory === '' }" :aria-pressed="activeCategory === ''" @click="activeCategory = ''">{{ store.currentNav === 'home' ? '全部工具' : '全部' }}<span>{{ baseTools.length }}</span></button>
                  <template v-if="store.currentNav === 'home'">
                    <button
                      v-for="category in addedCategories"
                      :key="category.name"
                      :class="{ active: activeCategory === category.name }"
                      :aria-pressed="activeCategory === category.name"
                      @click="activeCategory = category.name"
                    >
                      {{ shortCategory(category.name) }}<span>{{ category.count }}</span>
                    </button>
                  </template>
                </div>
                <div class="view-controls">
                  <div class="view-switch" role="group" aria-label="工具显示方式">
                    <button :class="{ active: preferences.view === 'grid' }" :aria-pressed="preferences.view === 'grid'" aria-label="网格视图" title="网格视图" @click="preferences.view = 'grid'"><AppIcon name="grid" :size="16" /></button>
                    <button :class="{ active: preferences.view === 'list' }" :aria-pressed="preferences.view === 'list'" aria-label="列表视图" title="列表视图" @click="preferences.view = 'list'"><AppIcon name="list" :size="17" /></button>
                  </div>
                </div>
              </div>
              <ToolGrid
                :tools="visibleTools"
                :loading="store.loading"
                :error="store.error"
                :selected-id="selectedId"
                :view="preferences.view"
                :launching-ids="Array.from(launchingIds)"
                :empty-title="emptyTitle"
                :empty-description="emptyDescription"
                @select="handleSelect"
                @launch="handleLaunch"
                @context="handleContext"
                @open-dir="handleOpenDir"
                @retry="handleRefresh"
              />
            </section>
          </template>

          <GameLibrary v-else-if="store.currentNav === 'games'" />
          <Settings v-else @open-dir="handleOpenDir" @refresh="handleRefresh" />
        </div>
      </main>
    </div>
    <n-dropdown trigger="manual" placement="bottom-start" :show="ctx.show" :x="ctx.x" :y="ctx.y" :options="ctxOptions" @select="handleCtxSelect" @clickoutside="ctx.show = false" />
  </div>
</template>

<script setup lang="ts">
import { computed, defineAsyncComponent, onMounted, onUnmounted, reactive, ref, shallowRef, watch } from 'vue'
import { getActivePinia } from 'pinia'
import { useMessage, type DropdownOption, type InputInst } from 'naive-ui'
import ToolGrid from './ToolGrid.vue'
import Settings from './Settings.vue'
import AppIcon from './AppIcon.vue'
import WorkbenchArt from './WorkbenchArt.vue'
import { useToolStore, type NavKey } from '../stores/tools'
import type { useGameStore } from '../stores/games'
import { appVersion, usePreferencesStore } from '../stores/preferences'
import type { Tool } from '../types/tool'
import { launchTool, openToolsDir, revealTool } from '../api/tools'

// Load the translated game search index with the game page. The toolbar can
// receive input while the page loads and keeps its summary after navigating away.
const pinia = getActivePinia()
const gameSummary = shallowRef<ReturnType<typeof useGameStore>>()
const pendingGameKeyword = ref<string>()
const GameLibrary = defineAsyncComponent(async () => {
  const [page, { useGameStore }] = await Promise.all([
    import('./GameLibrary.vue'),
    import('../stores/games'),
  ])
  const games = useGameStore(pinia)
  if (pendingGameKeyword.value !== undefined) games.keyword = pendingGameKeyword.value
  gameSummary.value = games
  return page.default
})

const store = useToolStore()
const preferences = usePreferencesStore()
const message = useMessage()
const navCollapsed = ref(true)
const selectedId = ref('')
const launchingIds = reactive(new Set<string>())
const activeCategory = ref('')
const searchInput = ref<InputInst | null>(null)
const contentArea = ref<HTMLElement | null>(null)
const ctx = reactive({ show: false, x: 0, y: 0, toolId: '', revision: '' })
const addedTools = computed(() => store.tools.filter(t => t.available))
const addedCategories = computed(() => {
  const order: string[] = []
  const count = new Map<string, number>()
  for (const t of addedTools.value) {
    if (!count.has(t.category)) order.push(t.category)
    count.set(t.category, (count.get(t.category) ?? 0) + 1)
  }
  return order.map(name => ({ name, count: count.get(name) ?? 0 }))
})
const filteredAddedTools = computed(() => store.filtered.filter(t => t.available))
const ctxTool = computed(() => addedTools.value.find(tool => tool.id === ctx.toolId && tool.revision === ctx.revision) ?? null)
const workspaceNav: { key: NavKey; label: string; icon: string }[] = [
  { key: 'home', label: '工具箱首页', icon: 'home' },
  { key: 'unpack', label: '解包工具库', icon: 'box' },
  { key: 'compose', label: '立绘合成工具库', icon: 'layers' },
  { key: 'games', label: 'Galgame 游戏仓库', icon: 'game' },
]
const currentPageTitle = computed(() => store.currentNav === 'settings' ? '设置' : workspaceNav.find(item => item.key === store.currentNav)?.label ?? '工具箱首页')
const isToolsPage = computed(() => ['home', 'unpack', 'compose'].includes(store.currentNav))
const isGamePage = computed(() => store.currentNav === 'games')
const searchKeyword = computed({
  get: () => isGamePage.value ? gameSummary.value?.keyword ?? pendingGameKeyword.value ?? '' : store.keyword,
  set(value: string) {
    if (!isGamePage.value) store.keyword = value
    else if (gameSummary.value) gameSummary.value.keyword = value
    else pendingGameKeyword.value = value
  },
})
const statusClass = computed(() => ({
  error: !!(isGamePage.value ? gameSummary.value?.error : store.error),
  busy: isGamePage.value ? gameSummary.value?.loading ?? true : store.loading,
}))
const statusText = computed(() => {
  if (isGamePage.value) {
    const gameStore = gameSummary.value
    if (!gameStore || gameStore.loading) return '正在读取游戏库…'
    if (gameStore.error) return '游戏库更新失败，请重试'
    if (gameStore.readOnlyReason) return `游戏库为只读 · ${gameStore.games.length} 部作品`
    return `游戏库已就绪 · ${gameStore.games.length} 部作品${gameStore.activeGameIds.length ? ` · ${gameStore.activeGameIds.length} 部运行中` : ''}`
  }
  return store.loading ? '正在扫描工具…' : store.error ? '扫描失败，请重试' : `工具库已就绪 · ${addedTools.value.length} 个工具`
})
const pageHeading = computed(() => store.currentNav === 'home' ? '工具箱' : store.currentNav === 'unpack' ? '解包工具库' : '立绘合成工具库')
const pageDescription = computed(() => store.currentNav === 'home' ? '你的 Galgame 工具，都在这里。' : store.currentNav === 'unpack' ? '从封包中找回立绘、CG 与剧本，让资源归于有序。' : '叠加差分、拼接图层，还原每一幅完整画面。')
const baseTools = computed(() => store.currentNav === 'unpack' ? addedTools.value.filter(t => t.category === '解包工具') : store.currentNav === 'compose' ? addedTools.value.filter(t => t.category === '立绘 / CG 合成') : addedTools.value)
const visibleTools = computed(() => {
  const ids = new Set(baseTools.value.map(t => t.id))
  return filteredAddedTools.value.filter(t => ids.has(t.id) && (!activeCategory.value || t.category === activeCategory.value))
})
const emptyTitle = computed(() => store.keyword.trim() ? '没有找到匹配的工具' : '这里还没有工具')
const emptyDescription = computed(() => store.keyword.trim() ? '试试工具名称、引擎名或其他关键词。' : '把包含 tool.json 与程序文件的工具文件夹放入工具目录，然后重新扫描。')
const ctxOptions = computed<DropdownOption[]>(() => [
  { label: launchingIds.has(ctx.toolId) ? '正在启动…' : '启动', key: 'launch', disabled: !ctxTool.value?.available || launchingIds.has(ctx.toolId) },
  { label: '打开所在目录', key: 'reveal', disabled: !ctxTool.value },
  { type: 'divider', key: 'divider' },
  { label: '复制路径', key: 'copy', disabled: !ctxTool.value },
])

function navCount(key: NavKey) {
  if (key === 'home') return addedTools.value.length
  if (key === 'unpack') {
    const n = addedTools.value.filter(t => t.category === '解包工具').length
    return n > 0 ? n : null
  }
  if (key === 'compose') {
    const n = addedTools.value.filter(t => t.category === '立绘 / CG 合成').length
    return n > 0 ? n : null
  }
  if (key === 'games') return gameSummary.value?.games.length || null
  return null
}
function shortCategory(name: string) { return name === '立绘 / CG 合成' ? '立绘合成' : name }
function navigate(key: NavKey) { store.currentNav = key }
watch(() => store.currentNav, () => {
  activeCategory.value = ''
  ctx.show = false
  contentArea.value?.scrollTo({ top: 0 })
})
watch(addedCategories, categories => {
  if (activeCategory.value && !categories.some(category => category.name === activeCategory.value)) activeCategory.value = ''
})
function handleShortcut(event: KeyboardEvent) {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    if (isToolsPage.value || isGamePage.value) searchInput.value?.focus()
  }
  if (event.key === 'Escape') ctx.show = false
}
onMounted(() => {
  void store.refresh().then(reconcileSelection)
  window.addEventListener('keydown', handleShortcut)
})
onUnmounted(() => {
  window.removeEventListener('keydown', handleShortcut)
})

function reconcileSelection() {
  if (selectedId.value && !addedTools.value.some(tool => tool.id === selectedId.value)) selectedId.value = ''
  if (ctx.toolId && !ctxTool.value) { ctx.show = false; ctx.toolId = ''; ctx.revision = '' }
}
async function handleRefresh() {
  ctx.show = false
  const refreshed = await store.refresh()
  reconcileSelection()
  if (refreshed) message.success(`扫描完成，共 ${addedTools.value.length} 个工具`)
  else message.error(store.error ? `扫描失败：${store.error}` : '扫描失败')
}
async function handleOpenDir() {
  try { await openToolsDir() } catch (e) { message.warning(e instanceof Error ? e.message : String(e)) }
}
function handleSelect(tool: Tool) { selectedId.value = tool.id }
async function handleLaunch(tool: Tool) {
  selectedId.value = tool.id
  if (!tool.available) { message.warning(tool.missing[0] ?? '工具未安装'); return }
  if (launchingIds.has(tool.id)) return
  launchingIds.add(tool.id)
  try { await launchTool(tool); message.success(`已启动 ${tool.name}`) }
  catch (e) { message.error(e instanceof Error ? e.message : String(e)) }
  finally { launchingIds.delete(tool.id) }
}
function handleContext(tool: Tool, event: MouseEvent) {
  selectedId.value = tool.id
  ctx.toolId = tool.id
  ctx.revision = tool.revision
  ctx.x = event.clientX
  ctx.y = event.clientY
  ctx.show = true
}
async function handleCtxSelect(key: string | number) {
  ctx.show = false
  const tool = ctxTool.value
  if (!tool) { message.warning('工具已不在当前列表中，请重新扫描'); return }
  if (key === 'launch') await handleLaunch(tool)
  else if (key === 'reveal') {
    try { await revealTool(tool) } catch (e) { message.error(e instanceof Error ? e.message : String(e)) }
  } else if (key === 'copy') {
    try { await navigator.clipboard.writeText(tool.dir); message.success('路径已复制') }
    catch { message.error('复制失败') }
  }
}
</script>

<style scoped>
.shell {
  position: relative;
  isolation: isolate;
  display: flex;
  height: 100vh;
  overflow: hidden;
  background: transparent;
}

.ambient-orb {
  position: absolute;
  border-radius: 50%;
  pointer-events: none;
  filter: blur(72px);
  z-index: 0;
}

.ambient-orb-primary {
  width: 440px;
  height: 440px;
  top: -130px;
  left: 140px;
  background: radial-gradient(circle, var(--primary-soft) 0%, transparent 72%);
}

.ambient-orb-accent {
  width: 390px;
  height: 390px;
  bottom: -120px;
  right: 40px;
  background: radial-gradient(circle, var(--accent-soft) 0%, transparent 72%);
}

/* Floating Island Sidebar */
.nav {
  position: relative;
  z-index: 2;
  width: 228px;
  height: calc(100vh - 28px);
  margin: 14px 0 14px 14px;
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  border-radius: var(--radius-lg);
  background: var(--surface-glass);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  border: 1px solid var(--border);
  box-shadow: var(--shadow), var(--glass-highlight);
  overflow: hidden;
  transition: width .22s cubic-bezier(.22, 1, .36, 1);
}

.nav-brand {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 18px 16px 12px;
  flex-shrink: 0;
  border: 0;
  background: transparent;
  text-align: left;
  color: var(--text);
}

.brand-logo {
  width: 36px;
  height: 36px;
  border-radius: 11px;
  display: block;
  object-fit: contain;
  flex-shrink: 0;
  box-shadow: var(--shadow-sm);
}

.brand-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  white-space: nowrap;
  min-width: 0;
}

.brand-copy strong {
  font-size: 16px;
  font-weight: 700;
  letter-spacing: -.03em;
  line-height: 1.2;
}

.brand-copy small {
  font-size: 8px;
  font-weight: 600;
  letter-spacing: .12em;
  color: var(--text-muted);
}

.nav-section-label {
  color: var(--text-muted);
  font-size: 10px;
  font-weight: 600;
  letter-spacing: .12em;
  padding: 6px 18px 8px;
}

.nav-items {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 0 10px;
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
}

.nav-item {
  display: flex;
  align-items: center;
  gap: 10px;
  height: 41px;
  padding: 0 12px;
  border: 1px solid transparent;
  border-radius: 12px;
  background: transparent;
  color: var(--text-secondary);
  font-size: 13px;
  font-weight: 500;
  text-align: left;
  flex-shrink: 0;
  transition: background .18s ease, color .18s ease, transform .18s ease, box-shadow .18s ease, border-color .18s ease;
}

.nav-item:hover {
  background: var(--surface-hover);
  color: var(--text);
  transform: translateX(2px);
}

.nav-item.active {
  background: linear-gradient(135deg, #2563eb 0%, #0891b2 100%);
  color: #ffffff;
  font-weight: 600;
  box-shadow: 0 6px 18px rgba(37, 99, 235, 0.28), inset 0 1px 0 rgba(255, 255, 255, 0.28);
}

.nav-item.active:hover {
  background: linear-gradient(135deg, #2563eb 0%, #0891b2 100%);
  color: #ffffff;
  transform: none;
}

.nav-label {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  min-width: 0;
}

.nav-count {
  margin-left: auto;
  font-size: 11px;
  font-variant-numeric: tabular-nums;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--surface-soft);
  color: var(--text-secondary);
  line-height: 1.45;
}

.nav-item.active .nav-count {
  background: rgba(255, 255, 255, 0.22);
  color: #ffffff;
}

.sidebar-guide {
  background: var(--surface-soft);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  box-shadow: var(--glass-highlight);
  margin: 10px 10px 12px;
  padding: 13px 14px;
  flex-shrink: 0;
}

.guide-head {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 6px;
}

.guide-icon {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  background: var(--primary-soft);
  color: var(--primary);
  flex-shrink: 0;
}

.sidebar-guide strong {
  font-size: 12px;
  font-weight: 600;
  color: var(--text);
}

.sidebar-guide p {
  font-size: 11px;
  color: var(--text-secondary);
  line-height: 1.65;
  margin: 0 0 10px;
}

.sidebar-guide button {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  font-weight: 600;
  background: none;
  color: var(--primary);
  padding: 0;
  border: 0;
  transition: color .16s ease, gap .16s ease;
}

.sidebar-guide button:hover {
  color: var(--primary-hover);
  gap: 9px;
}

.nav-foot {
  padding: 10px 10px 12px;
  border-top: 1px solid var(--border);
  display: flex;
  flex-direction: column;
  gap: 3px;
  flex-shrink: 0;
}

.settings-nav,
.theme-nav {
  width: 100%;
}

.nav-version {
  padding: 6px 8px 0;
  display: flex;
  justify-content: space-between;
  align-items: center;
  color: var(--text-muted);
  font-size: 11px;
  font-variant-numeric: tabular-nums;
}

.nav.collapsed {
  width: 74px;
}

.collapsed .brand-copy,
.collapsed .nav-section-label,
.collapsed .nav-label,
.collapsed .nav-count,
.collapsed .sidebar-guide,
.collapsed .nav-version > span {
  display: none;
}

.collapsed .nav-brand {
  padding: 16px 0 12px;
  justify-content: center;
}

.collapsed .nav-items {
  padding: 0 10px;
}

.collapsed .nav-item {
  padding: 0;
  justify-content: center;
}

.collapsed .nav-item:hover {
  transform: none;
}

.collapsed .nav-version {
  justify-content: center;
  padding: 6px 0 0;
}

/* Boundless Main Canvas */
.main-area {
  position: relative;
  z-index: 1;
  flex: 1;
  min-width: 0;
  min-height: 0;
  height: 100%;
  display: flex;
  flex-direction: column;
}

.topbar {
  position: relative;
  z-index: 3;
  flex-shrink: 0;
  padding: 14px 28px 6px 20px;
}

.topbar-glass {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  min-height: 54px;
  padding: 8px 12px 8px 18px;
  border-radius: 18px;
  background: var(--surface-glass);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  border: 1px solid var(--border);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
}

.topbar-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
  color: var(--text-muted);
  font-size: 12px;
  white-space: nowrap;
}

.breadcrumb-root {
  color: var(--text-muted);
  font-weight: 500;
}

.page-title {
  color: var(--text);
  font-weight: 600;
  font-size: 13px;
  overflow: hidden;
  text-overflow: ellipsis;
}

.topbar-divider {
  height: 16px;
  width: 1px;
  background: var(--border-strong);
  margin: 0 2px;
  flex-shrink: 0;
}

.status-pill {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  padding: 4px 10px;
  border-radius: 999px;
  background: var(--surface-soft);
  border: 1px solid var(--border);
  color: var(--text-secondary);
  font-size: 11px;
  font-weight: 500;
  line-height: 1.3;
}

.status-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 280px;
}

.status-dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  flex-shrink: 0;
  background: var(--success);
  box-shadow: 0 0 0 3px var(--success-soft);
  animation: status-breathe 2.8s ease-in-out infinite;
}

.status-dot.error {
  background: var(--warning);
  box-shadow: 0 0 0 3px var(--warning-soft);
  animation: none;
}

.status-dot.busy {
  background: var(--primary);
  box-shadow: 0 0 0 3px var(--primary-soft);
  animation: status-pulse 1.1s ease-in-out infinite;
}

@keyframes status-breathe {
  0%, 100% { opacity: 1; transform: scale(1); }
  50% { opacity: .72; transform: scale(.92); }
}

@keyframes status-pulse {
  0%, 100% { opacity: 1; transform: scale(1); }
  50% { opacity: .45; transform: scale(1.22); }
}

.topbar-right {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex-shrink: 0;
}

.search-input {
  width: 280px;
}

.search-input kbd {
  font: 10px 'Segoe UI', sans-serif;
  color: var(--text-muted);
  background: var(--surface-soft);
  border: 1px solid var(--border);
  border-radius: 5px;
  padding: 1px 5px;
  white-space: nowrap;
}

.topbar-theme-btn {
  flex-shrink: 0;
  border-color: var(--border);
  background: var(--surface-soft);
  color: var(--text);
}

.topbar-theme-btn:hover {
  border-color: var(--primary-border);
  background: var(--surface-hover);
  color: var(--primary);
}

.content {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  padding: 18px 28px 34px 20px;
}

.content-inner {
  max-width: 1360px;
  margin: 0 auto;
}

.tools-heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  margin-bottom: 20px;
}

.page-actions {
  display: flex;
  gap: 10px;
  flex-shrink: 0;
}

/* Bento Overview */
.bento-overview {
  display: grid;
  gap: 14px;
  margin-bottom: 24px;
}

.welcome-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 20px;
  min-height: 152px;
  padding: 22px 28px;
  background: var(--hero-bg);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  border: 1px solid var(--primary-border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow), var(--glass-highlight);
  position: relative;
  overflow: hidden;
}

.welcome-banner::after {
  content: '';
  position: absolute;
  inset: 0;
  background: radial-gradient(46% 90% at 88% 15%, var(--primary-soft), transparent 70%);
  pointer-events: none;
}

.welcome-copy {
  position: relative;
  z-index: 1;
  min-width: 0;
}

.welcome-eyebrow {
  font-size: 9px;
  font-weight: 700;
  line-height: 1.3;
  letter-spacing: .16em;
  color: var(--primary);
  display: inline-flex;
  align-items: center;
  gap: 7px;
}

.welcome-eyebrow span {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: linear-gradient(135deg, var(--primary), var(--accent));
  box-shadow: 0 0 0 3px var(--primary-soft);
}

.welcome-copy h2 {
  color: var(--hero-text);
  font-size: 24px;
  line-height: 1.28;
  font-weight: 700;
  letter-spacing: -.03em;
  margin: 9px 0 7px;
}

.welcome-copy p {
  color: var(--hero-muted);
  font-size: 13px;
  margin: 0;
  line-height: 1.55;
}

.welcome-links {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  margin-top: 16px;
}

.welcome-links button {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  background: var(--surface-elevated);
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 7px 14px;
  color: var(--hero-text);
  font-size: 12px;
  font-weight: 600;
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  transition: border-color .18s ease, color .18s ease, transform .18s ease, box-shadow .18s ease;
}

.welcome-links button:hover {
  border-color: var(--primary-border);
  color: var(--primary);
  transform: translateY(-1px);
  box-shadow: var(--shadow);
}

.welcome-art {
  position: relative;
  z-index: 1;
  width: 214px;
  height: 146px;
  margin: -14px 2px -14px 8px;
  flex-shrink: 0;
}

.stats-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 14px;
}

.stat-card {
  display: flex;
  gap: 14px;
  align-items: center;
  padding: 15px 18px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface-glass);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
  transition: transform .18s ease, border-color .18s ease, box-shadow .18s ease;
}

.stat-card:hover {
  transform: translateY(-2px);
  border-color: var(--border-strong);
  box-shadow: var(--shadow), var(--glass-highlight);
}

.stat-icon {
  width: 42px;
  height: 42px;
  display: grid;
  place-items: center;
  border-radius: 12px;
  background: var(--primary-soft);
  color: var(--primary);
  flex-shrink: 0;
}

.stat-icon-green {
  background: var(--success-soft);
  color: var(--success);
}

.stat-icon-accent {
  background: var(--accent-soft);
  color: var(--accent);
}

.stat-label {
  color: var(--text-secondary);
  font-size: 11px;
  font-weight: 500;
  line-height: 1.3;
}

.stat-value {
  color: var(--text);
  font-size: 24px;
  font-weight: 700;
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
  letter-spacing: -.02em;
  margin-top: 2px;
}

.stat-value small {
  font-size: 11px;
  color: var(--text-muted);
  font-weight: 400;
  margin-left: 6px;
}

.stat-meta {
  margin-left: auto;
  color: var(--text-muted);
  font-size: 11px;
  white-space: nowrap;
}

/* Tool Library Section */
.library-heading {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 12px;
  gap: 12px;
}

.library-heading > div {
  display: flex;
  align-items: center;
  gap: 10px;
}

.library-heading h2 {
  font-size: 16px;
  margin: 0;
  font-weight: 650;
  letter-spacing: -.02em;
}

.library-heading > div > span {
  font-size: 11px;
  font-weight: 500;
  border-radius: 999px;
  background: var(--surface-soft);
  border: 1px solid var(--border);
  color: var(--text-secondary);
  padding: 2px 9px;
}

.library-hint {
  font-size: 11px;
  color: var(--text-muted);
}

.library-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-bottom: 16px;
  flex-wrap: wrap;
}

.category-filters {
  display: flex;
  gap: 4px;
  flex-wrap: wrap;
  padding: 4px;
  border-radius: 13px;
  background: var(--surface-glass);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  border: 1px solid var(--border);
  box-shadow: var(--shadow-sm), var(--glass-highlight);
}

.category-filters button {
  border: 1px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  border-radius: 9px;
  padding: 6px 12px;
  font-size: 12px;
  font-weight: 500;
  white-space: nowrap;
  transition: background .16s ease, color .16s ease, border-color .16s ease, box-shadow .16s ease;
}

.category-filters button span {
  margin-left: 6px;
  font-size: 10px;
  opacity: .75;
  font-variant-numeric: tabular-nums;
}

.category-filters button:hover {
  background: var(--surface-hover);
  color: var(--text);
}

.category-filters button.active {
  background: var(--surface-elevated);
  color: var(--primary);
  border-color: var(--primary-border);
  box-shadow: var(--shadow-sm);
  font-weight: 600;
}

.view-controls {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-left: auto;
}

.view-switch {
  display: flex;
  padding: 3px;
  background: var(--surface-glass);
  backdrop-filter: var(--blur);
  -webkit-backdrop-filter: var(--blur);
  border: 1px solid var(--border);
  border-radius: 11px;
  gap: 2px;
  box-shadow: var(--shadow-sm), var(--glass-highlight);
}

.view-switch button {
  display: grid;
  place-items: center;
  width: 30px;
  height: 28px;
  border: 0;
  border-radius: 8px;
  background: transparent;
  color: var(--text-muted);
  padding: 0;
  transition: background .16s ease, color .16s ease;
}

.view-switch button:hover {
  color: var(--text);
}

.view-switch button.active {
  background: var(--primary-soft);
  color: var(--primary);
}

@media (max-height: 690px) {
  .sidebar-guide {
    display: none;
  }
}

@media (max-width: 1100px) {
  .nav {
    width: 204px;
  }
  .nav-brand {
    padding: 16px 14px 10px;
    gap: 9px;
  }
  .brand-copy strong {
    font-size: 15px;
  }
  .nav-item {
    font-size: 12px;
    padding: 0 10px;
    gap: 8px;
  }
  .stat-meta {
    display: none;
  }
  .status-text {
    max-width: 190px;
  }
  .welcome-art {
    width: 178px;
    margin-right: -4px;
  }
}

@media (max-width: 900px) {
  .nav {
    width: 74px;
    margin: 12px 0 12px 12px;
    height: calc(100vh - 24px);
  }
  .brand-copy,
  .nav-section-label,
  .nav-label,
  .nav-count,
  .sidebar-guide,
  .nav-version {
    display: none;
  }
  .nav-brand {
    padding: 16px 0 12px;
    justify-content: center;
  }
  .nav-items {
    padding: 0 10px;
  }
  .nav-item {
    padding: 0;
    justify-content: center;
  }
  .nav-item:hover {
    transform: none;
  }
  .topbar {
    padding: 12px 18px 6px 14px;
  }
  .topbar-glass {
    padding: 7px 10px 7px 14px;
  }
  .status-text {
    max-width: 140px;
  }
  .search-input {
    width: 230px;
  }
  .content {
    padding: 14px 18px 26px 14px;
  }
  .welcome-art {
    width: 156px;
    margin-right: -12px;
  }
  .welcome-copy h2 {
    font-size: 21px;
  }
  .stat-card {
    padding: 13px 14px;
    gap: 11px;
  }
}

@media (max-width: 680px) {
  .nav,
  .nav.collapsed {
    width: 64px;
    margin: 10px 0 10px 10px;
    height: calc(100vh - 20px);
    border-radius: 18px;
  }
  .breadcrumb-root,
  .topbar-left > .app-icon,
  .topbar-divider,
  .status-text,
  .welcome-art,
  .library-hint,
  .stat-value small {
    display: none;
  }
  .status-pill {
    padding: 5px;
  }
  .topbar {
    padding: 10px 14px 4px 10px;
  }
  .topbar-glass {
    gap: 10px;
    padding: 6px 8px 6px 12px;
    border-radius: 14px;
  }
  .search-input {
    width: min(200px, 38vw);
  }
  .tools-heading {
    flex-wrap: wrap;
    gap: 12px;
  }
  .content {
    padding: 12px 14px 22px 10px;
  }
  .welcome-banner {
    padding: 20px;
    border-radius: var(--radius);
  }
  .welcome-copy h2 {
    font-size: 19px;
  }
  .stats-row {
    gap: 10px;
  }
  .stat-card {
    gap: 9px;
    padding: 12px 10px;
  }
  .stat-icon {
    width: 32px;
    height: 32px;
    border-radius: 9px;
  }
  .stat-label {
    font-size: 10px;
  }
  .stat-value {
    font-size: 20px;
  }
}
</style>
