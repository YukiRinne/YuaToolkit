# YuaToolkit

基于 **Tauri + Vue 3 + TypeScript** 的桌面端 **Galgame 工具箱与本地游戏仓库**，将外部解包工具启动与本地游戏管理整合到同一桌面工作台中。

## 核心功能

- **工具工作台**：仅展示已添加并就绪的工具（不展示未安装占位项），支持分类筛选、`Ctrl + K` 快捷搜索、网格 / 列表切换，以及右键快捷启动、打开所在目录与复制路径。
- **Galgame 游戏仓库**：支持导入本地 EXE 或游戏目录、Bangumi / VNDB 资料与封面匹配（多候选时由用户明确选择）、5,400+ 条目离线中文标签词库、游玩自动计时与手动补记、游玩热度日历，以及 `.yuagames` 离线备份与恢复。

## 如何添加工具

YuaToolkit 采用目录扫描机制：**一个工具 = 一个文件夹（包含 `tool.json` + 程序文件）**。

```text
my-tool/
├── tool.json
└── Tool.exe
```

1. 将工具文件夹放入内置 `tools/` 目录，或点击侧栏「打开工具目录」（`%APPDATA%\com.yuToolkit.app\tools\`）后放入。
2. 在工作台点击「重新扫描」即可生效；用户目录中同名 `id` 的配置可覆盖内置配置。

最小 `tool.json` 示例：

```json
{
  "name": "示例工具",
  "category": "解包工具",
  "description": "工具功能简短说明",
  "version": "1.0.0",
  "executable": "Tool.exe"
}
```

## 开发与构建

### 环境要求

- **Node.js** ≥ 18
- **Rust** ≥ 1.89（游戏库使用标准库文件锁协调多个桌面实例）
- Windows 平台另需 **Microsoft C++ Build Tools**（含 VCTools 工作负载）与 **WebView2 Runtime**

### 常用命令

| 命令 | 说明 |
| --- | --- |
| `npm install` | 安装前端依赖 |
| `npm run dev` | 仅启动前端开发服务器（浏览器模式，便于界面调试） |
| `npm run tauri dev` | 启动完整桌面应用（首次启动需编译 Rust 依赖） |
| `npm run typecheck` | 执行 Vue / TypeScript 与 Vite 配置类型检查 |
| `npm test` | 运行前端单元测试 |
| `npm run build` | 执行类型检查并构建前端生产资源 |
| `npm run release` | 构建 Windows 正式版并按版本归档至 `Release/v<版本号>/` |

> 上述 `npm` 命令亦可替换为 `pnpm`。Rust 后端可通过以下方式执行验证：

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
```

## 目录结构

```text
YuaToolkit/
├── src/        # Vue 3 + TypeScript 前端界面、Pinia 状态与样式
├── src-tauri/  # Rust 后端（工具扫描启动、游戏库持久化、资料匹配与计时）
├── tools/      # 工具目录与 tool.json 清单
├── scripts/    # 版本发布与打包归档等构建脚本
└── tests/      # 前端行为与逻辑单元测试
```

**许可证与第三方声明**：项目依赖与内附工具的开源许可及声明文件位于 `public/third-party-notices/`。
