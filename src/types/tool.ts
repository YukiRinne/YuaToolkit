export interface Tool {
  id: string
  revision: string
  name: string
  category: string
  description: string
  version: string
  /** 原始 icon 字段，可能是文件名、emoji 或短文本 */
  icon: string
  /** icon 指向真实文件时的绝对路径 */
  icon_path: string | null
  executable: string
  args: string[]
  run_as_admin: boolean
  working_dir: string
  dir: string
  /** "user" 用户目录 | "builtin" 随应用分发 */
  source: 'user' | 'builtin'
  /** 可执行文件是否存在 */
  available: boolean
  /** 缺失项提示 */
  missing: string[]
}

/** 图标文件加载失败或路径无效时，为卡片生成可读的文字回退。 */
export function toolIconText(tool: Pick<Tool, 'icon' | 'icon_path' | 'name'>): string {
  const fallbackText = Array.from(tool.name.trim())[0] ?? '?'
  if (tool.icon_path) return fallbackText

  const icon = tool.icon.trim()
  const looksLikeImagePath =
    /\.(?:avif|bmp|gif|ico|jpe?g|png|svg|webp)(?:[?#].*)?$/i.test(icon)
  if (icon && !looksLikeImagePath) return icon
  return fallbackText
}
