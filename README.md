# YuaToolkit

基于 **Tauri 2 + Vue 3 + TypeScript** 的桌面端 **Galgame 工具箱与本地游戏仓库**，将本地工具启动与游戏管理整合到同一桌面工作台中。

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

1. 点击工作台的「打开工具目录」，将工具文件夹放入 `%APPDATA%\com.yuToolkit.app\tools\`。也支持程序旁的 `tools/`。
2. 点击「重新扫描」。用户目录优先，同一目录下的重复 ID 按文件夹名排序，优先使用排在前面的清单。工作台只显示就绪工具，卡片显示来源和清单中的版本。
3. 当来源、版本、启动参数、工作目录或程序内容发生变化时，旧卡片会提示重新扫描。扫描完成后核对新卡片再启动。

请只添加自己信任的程序。图标文件应放在对应的工具文件夹中。

最小 `tool.json` 示例：

```json
{
  "id": "my-tool",
  "name": "示例工具",
  "category": "解包工具",
  "description": "工具功能简短说明",
  "version": "1.0.0",
  "executable": "Tool.exe"
}
```

## 开发与构建

### 环境要求

- **Node.js** ≥ 22.13，验证版本见 `.node-version`。使用 `package.json` 指定的 pnpm 11.21.0。
- **Rust** ≥ 1.92。按仓库中的 `Cargo.lock` 构建，避免间接依赖升级后提高编译器要求。
- Windows 平台另需 **Microsoft C++ Build Tools**（含 VCTools 工作负载）与 **WebView2 Runtime**

### 常用命令

| 命令 | 说明 |
| --- | --- |
| `pnpm install --frozen-lockfile` | 按锁文件安装前端依赖 |
| `pnpm run dev` | 仅启动前端开发服务器（浏览器模式，便于界面调试） |
| `pnpm exec tauri dev` | 启动完整桌面应用（首次启动需编译 Rust 依赖） |
| `pnpm run typecheck` | 执行 Vue / TypeScript 与 Vite 配置类型检查 |
| `pnpm test` | 运行前端单元测试 |
| `pnpm run build` | 执行类型检查并构建前端生产资源 |
| `pnpm run release` | 构建 Windows 基础便携包并归档至 `Release/v<版本号>/` |
| `pnpm run release -Installer` | 同时生成 Windows 便携 ZIP、MSI 和 NSIS 安装包 |
| `pnpm run release -Full -ToolManifest 路径` | 根据经过核实的工具清单构建完整包，可加 `-Installer` |

Rust 后端验证命令如下。

```bash
cargo test --manifest-path src-tauri/Cargo.toml --locked
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
```

## 数据和升级

从 v0.4.0 升级到 v0.5.0 时，在同一 Windows 用户下关闭旧版，再启动新版即可。游戏库、封面和用户工具仍使用 `%APPDATA%\com.yuToolkit.app`。WebView2 继续使用 `%LOCALAPPDATA%\com.yuToolkit.app` 和原来的 HTTPS 来源，保留主题、工具视图、游戏视图及中文标签设置。旧版若使用程序旁的 `webview-data` 回退目录，请一并保留该目录。游戏库 JSON 和 `.yuagames` 备份继续使用 v1。

首个实例持有写入锁，另一个实例可在其关闭后通过「重新读取」接管。资料搜索和应用可以转到后台，旧请求无法覆盖后来修改的资料。活动会话约每 10 秒写入独立心跳，异常退出后按最后保存的时间恢复。

桌面端只为本地 `main` 窗口启用 [工作台权限](src-tauri/capabilities/main.json)。新增命令时，同步更新 [命令分组](src-tauri/permissions/workbench.json) 和 Rust 的命令注册。工具图标按扫描结果逐个授权，游戏图片由应用的 `game-art` 缓存目录提供。

## 打包范围

基础包包含工作台、游戏仓库和三份第三方声明。仓库中 `tools/` 的三个清单用于开发示例，外部工具需要自行添加。脚本只选用 [基础清单](packaging/base.json) 中的资源，便携包和安装包共用经过校验的资源。检查 `distribution.json` 可查看实际随包文件来源、许可和哈希，归档中的 `release-info.json` 和 `SHA256SUMS.txt` 记录成品信息。

完整包的 [默认清单](packaging/tools.json) 列出尚缺再分发材料的工具。可用单独的 JSON 文件指定经过核实的工具，根对象包含 `schemaVersion: 1` 和非空 `tools` 数组。每项的 `id`、`version` 需与 `tools/<id>/tool.json` 一致，提供 `source`、`author`、`license`、`licenseFile` 及 `files`。每个文件列明相对工具目录的 `path` 与原始字节的十六进制小写 `sha256`，其他作者或许可的文件可单独覆盖来源信息。逐一列出工具清单、程序、工作目录中的运行依赖、图标和许可原文。清单应在核实分发授权和运行依赖后填写。文件内容不符或仍有 `excluded` 条目会停止构建。

## 目录结构

```text
YuaToolkit/
├── src/        # Vue 3 + TypeScript 前端界面、Pinia 状态与样式
├── src-tauri/  # Rust 后端（工具扫描启动、游戏库持久化、资料匹配与计时）
├── tools/      # 工具目录与 tool.json 清单
├── scripts/    # 版本发布与打包归档等构建脚本
└── tests/      # 前端行为与逻辑单元测试
```

界面改编与标签词典的许可及来源见 `public/third-party-notices/`。
