---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 前端 React / TypeScript 与 macOS 体验规范

## 1. 技术栈与类型约束

- **React 19 + TypeScript（`strict: true`）+ Vite + Tailwind CSS + Zustand**。
- 禁止使用 `any`（确实为未知外部数据时用 `unknown` 并做窄化校验）；禁用隐式未处理 Promise。
- 所有与 Rust 交互的请求/响应类型集中维护在 `src/lib/ipc/types.ts`（或按领域拆分），严格与 `_docs/reference/ipc-commands.md` 和 Rust `serde` DTO（`camelCase`）保持一致；后续可按需接入 `ts-rs` 或 `specta` 自动生成类型减少漂移。

## 2. IPC 边界与状态管理

- **唯一 IPC 出口**：仅允许 `src/lib/ipc/*` 导入 `@tauri-apps/api/core`、`@tauri-apps/api/event` 等 Tauri API；React 组件与 Zustand Store **严禁**直接散落调用 `invoke(...)`。
- **统一错误处理**：`src/lib/ipc/client.ts` 统一捕获并规范化 `IpcError`，为调用方提供 `code`、`category`、`retryable`、`message`、`details`；针对 `SAFETY_BLOCKED` 自动衔接高危确认弹窗工作流。
- **状态分层**：
  - `src/stores/useWorkspaceStore.ts`：全局侧边栏模块、打开的标签页、激活标签、分屏布局；
  - `src/stores/useSettingsStore.ts`：主题、字号、快捷键、安全策略；
  - 各工具模块内部局部 UI 状态（如弹窗开关、搜索词、临时编辑器内容）就近管理，避免塞入全局 Store 引发无关重渲染。

## 3. 高性能专业组件规范

| 场景 | 选型 | 性能红线 |
|---|---|---|
| JSON / SQL 代码编辑器 | CodeMirror 6 | 启用按需语法包与视图端口渲染；超过 2 MiB 的 JSON 切换至 Rust 驱动的虚拟树/分页文本视图，不在 JS 主线程全文 `JSON.stringify` |
| SSH / Redis 交互终端 | `@xterm/xterm` + `addon-fit` + `addon-webgl` + `addon-search` | 配合 Rust 侧字节微批合并写入，监听容器 `ResizeObserver` 防抖（50~100ms）后下发 `ssh_session_resize` |
| 数据库结果集 & SFTP 文件列表 | `@tanstack/react-table` + `@tanstack/react-virtual` | 必须启用行虚拟化（列数超 50 时同步启用列虚拟化）；大整数（64-bit `BIGINT`）与精确 `DECIMAL` 以字符串展示，严禁转为 JS `Number` 丢精度 |
| JSON 树形大纲 | `@tanstack/react-virtual` 驱动扁平可见节点列表 | Rust 侧维护树结构与展开状态，前端仅渲染视口内节点 |

## 4. macOS 原生桌面体验（HIG）

- **标题栏与沉浸布局**：采用 macOS `overlay` 标题栏风格（左侧为红黄绿交通灯留足安全区，避免按钮重叠），支持原生全屏与窗口拖拽区（`data-tauri-drag-region`）。
- **标准 macOS 快捷键**：
  - `Cmd + K`：打开全局命令面板（快速切工具、搜索连接、执行快捷动作）
  - `Cmd + T` / `Cmd + W`：新建 / 关闭当前标签页
  - `Cmd + 1~6`：快速切换六大工具模块
  - `Cmd + ,`：打开偏好设置
  - `Cmd + Enter`：执行当前 SQL / Redis 命令
  - `Cmd + F`：当前面板内查找
- **外观与字体**：默认跟随 macOS 系统深色/浅色主题（支持手动覆盖）；界面采用系统无衬线字体（`-apple-system, BlinkMacSystemFont`），代码/终端/JSON/表格数值统一使用等宽字体（如 `JetBrains Mono` / `SF Mono` / `Menlo`），支持中文清晰排版。
- **危险环境视觉强提示**：连接到 `PROD` 环境的 SSH / DB / Redis 标签页与操作栏须带有醒目红色徽章与顶部细色条，降低误操作风险。
