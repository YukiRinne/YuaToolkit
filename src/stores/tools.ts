import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { Tool } from '../types/tool'
import { listTools } from '../api/tools'

/** 左侧导航页 key */
export type NavKey = 'home' | 'unpack' | 'compose' | 'games' | 'settings'

export const useToolStore = defineStore('tools', () => {
  const tools = ref<Tool[]>([])
  const loading = ref(false)
  const error = ref('')
  const keyword = ref('')
  /** 当前导航页（Reina 风格左侧导航） */
  const currentNav = ref<NavKey>('home')
  /** 刷新进行中的 Promise，供启动和手动刷新共同复用 */
  let refreshPromise: Promise<boolean> | null = null

  /** 扫描工具目录 */
  function refresh(): Promise<boolean> {
    if (refreshPromise) return refreshPromise

    loading.value = true
    error.value = ''
    refreshPromise = (async () => {
      try {
        tools.value = await listTools()
        return true
      } catch (e) {
        error.value = e instanceof Error ? e.message : String(e)
        return false
      } finally {
        loading.value = false
        refreshPromise = null
      }
    })()

    return refreshPromise
  }

  /** 分类列表（带数量），顺序按工具清单里出现的先后 */
  const categories = computed(() => {
    const order: string[] = []
    const count = new Map<string, number>()
    for (const t of tools.value) {
      if (!count.has(t.category)) order.push(t.category)
      count.set(t.category, (count.get(t.category) ?? 0) + 1)
    }
    return order.map(name => ({ name, count: count.get(name) ?? 0 }))
  })

  /** 按关键词过滤 */
  const filtered = computed(() => {
    const kw = keyword.value.trim().toLowerCase()
    if (!kw) return tools.value
    return tools.value.filter(t =>
      t.name.toLowerCase().includes(kw) ||
      t.description.toLowerCase().includes(kw) ||
      t.id.toLowerCase().includes(kw) ||
      t.category.toLowerCase().includes(kw)
    )
  })

  const availableCount = computed(() => tools.value.filter(t => t.available).length)

  return {
    tools,
    loading,
    error,
    keyword,
    currentNav,
    categories,
    filtered,
    availableCount,
    refresh
  }
})
