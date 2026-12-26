import { invoke } from '@tauri-apps/api/tauri'
import type { Tool } from '../types/tool'

/**
 * 是否运行在 Tauri 壳里。
 * 不在壳里时（比如直接 `pnpm dev` 用浏览器打开）走 mock，
 * 这样界面开发不用每次都编译 Rust。
 */
export function isTauri(): boolean {
  if (typeof window === 'undefined') return false
  const w = window as unknown as Record<string, unknown>
  return '__TAURI_IPC__' in w || '__TAURI__' in w || '__TAURI_INTERNALS__' in w
}

/** 仅在浏览器调试时使用的假数据，和 tools/ 下的工具清单保持一致。 */
const MOCK_TOOLS: Tool[] = [
  {
    id: 'assetstudio',
    revision: 'preview-assetstudio',
    name: 'AssetStudio 汉化版',
    category: '解包工具',
    description: 'Unity 资源浏览与导出工具，支持纹理、模型、音频与动画；默认使用 .NET 8 版本。',
    version: '1.36.00',
    icon: 'icon.png',
    icon_path: 'tools/assetstudio/icon.png',
    executable: 'net8.0-windows/AssetStudio.GUI.exe',
    args: [],
    run_as_admin: false,
    working_dir: 'tools/assetstudio/net8.0-windows',
    dir: 'tools/assetstudio',
    source: 'builtin',
    available: true,
    missing: []
  },
  {
    id: 'garbro-mod',
    revision: 'preview-garbro-mod',
    name: 'GARbro-Mod',
    category: '解包工具',
    description: 'Galgame 资源浏览与解包工具，支持多种游戏封包格式及图像、音频转换。',
    version: '1.5.44.3043',
    icon: 'icon.png',
    icon_path: 'tools/garbro-mod/icon.png',
    executable: 'GARbro.GUI.exe',
    args: [],
    run_as_admin: false,
    working_dir: 'tools/garbro-mod',
    dir: 'tools/garbro-mod',
    source: 'builtin',
    available: true,
    missing: []
  },
  {
    id: 'yua-extract',
    revision: 'preview-yua-extract',
    name: 'YuaExtract',
    category: '解包工具',
    description: 'KiriKiri / XP3 资源提取工具，集成 Cxdec 解包、密钥提取与回封组件。',
    version: '1.2.0',
    icon: 'icon.png',
    icon_path: 'tools/yua-extract/icon.png',
    executable: 'YuaExtract.exe',
    args: [],
    run_as_admin: false,
    working_dir: 'tools/yua-extract',
    dir: 'tools/yua-extract',
    source: 'builtin',
    available: true,
    missing: []
  }
]

function cloneTool(tool: Tool): Tool {
  return {
    ...tool,
    args: [...tool.args],
    missing: [...tool.missing]
  }
}

export async function listTools(): Promise<Tool[]> {
  if (!isTauri()) return MOCK_TOOLS.map(cloneTool)
  return invoke<Tool[]>('list_tools')
}

type ToolReference = Pick<Tool, 'id' | 'revision'>

function actionTarget({ id, revision }: ToolReference): ToolReference {
  if (!id || !revision) throw new Error('工具信息不完整，请重新扫描后再操作。')
  return { id, revision }
}

export async function launchTool(tool: ToolReference): Promise<void> {
  if (!isTauri()) {
    throw new Error(`浏览器调试模式：无法启动 ${tool.id}`)
  }
  return invoke<void>('launch_tool', actionTarget(tool))
}

export async function revealTool(tool: ToolReference): Promise<void> {
  if (!isTauri()) {
    throw new Error(`浏览器调试模式：无法打开目录`)
  }
  return invoke<void>('reveal_tool', actionTarget(tool))
}

export async function openToolsDir(): Promise<void> {
  if (!isTauri()) {
    throw new Error('浏览器调试模式：无法打开目录')
  }
  return invoke<void>('open_tools_dir')
}
