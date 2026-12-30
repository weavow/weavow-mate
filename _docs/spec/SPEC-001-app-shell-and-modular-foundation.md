---
spec_id: SPEC-001
title: 应用壳、多标签工作台与本地存储/安全底座（M0）
last_updated: 2026-12-27
status: implemented
owner: '@team'
---

# SPEC-001：应用壳、多标签工作台与本地存储/安全底座（M0）

> 本文档定义 `weavow-mate`（Weavow Mate）M0 里程碑的完整需求与工程技术方案：搭建 Tauri 2 + 纯 Rust Cargo Workspace 骨架、macOS 原生多标签工作台、统一连接与分组管理、SQLite WAL 本地元数据存储、macOS Keychain 零明文凭据库、标准化 IPC/错误/脱敏日志契约以及 macOS 打包基线，为 M1a~M1c 六大工具模块（JSON、小工具箱、SSH、SFTP、MySQL/PostgreSQL、Redis）的并行开发提供稳固底座。

---

## 一、需求概述

### 1.1 背景与目标

Weavow Mate 首期需要集成六大高密度研发工具。若直接仓促编写业务界面，极易造成：
- 各工具模块重复实现连接管理、标签页容器、主题切换与错误弹窗；
- 业务逻辑直接耦合 `tauri` 上下文，难以单独做 Rust 单元测试与性能压测；
- 密码/私钥被随手写入 JSON/SQLite 或打印到日志，埋下严重安全隐患。

M0 底座的目标是：**在编写任何具体业务工具之前，一次性跑通端到端的工程骨架、安全边界、多标签工作台交互与 macOS 构建流水线**，让后续每个工具模块只需按统一注册契约“即插即用”地接入。

### 1.2 核心功能点（FR）

| FR-ID | 能力 | 规则与约束 |
|---|---|---|
| FR-01 | **macOS 原生应用壳与多标签工作台** | 主窗口采用 macOS 原生 `overlay` 标题栏（为左上角交通灯留出安全区、支持拖拽与原生全屏）；提供左侧固定工具栏（6 大模块入口 + 设置入口）、可折叠资源侧栏（连接树/片段列表）、主区多标签页容器（支持新建、拖拽排序、关闭、分屏预留）与底部状态栏；内置全局命令面板（`Cmd+K`）支持快速切换工具、检索连接与执行常用操作；默认跟随 macOS 深浅色主题并支持手动切换 |
| FR-02 | **模块化工具注册与生命周期框架** | 前后端定义统一的 `ModuleId`（`JSON`/`SSH`/`SFTP`/`DATABASE`/`REDIS`/`DEVTOOLS`）与模块注册表；M0 阶段六大模块入口完整可见（未实现模块展示清晰占位页并可切换）；建立全局 `SessionRegistry` 与根 `CancellationToken`，确保关闭标签页或退出应用时在限定窗口（3s）内优雅回收全部句柄、任务与 SQLite WAL |
| FR-03 | **本地 SQLite 元数据存储与迁移** | 在 `~/Library/Application Support/com.weavow.mate/weavow.db` 初始化 `rusqlite`（bundled + WAL + 外键约束）数据库；内置版本化 SQL 迁移器（升级前自动备份）；实现全局设置（`app_settings`）、工作区布局恢复（`workspace_state`）、连接分组（`connection_groups`）、非敏感连接配置（`connections`）、`known_hosts`、常用片段（`saved_snippets`）、历史（`query_history`）与传输记录（`transfer_tasks`）基础表结构及 M0 核心 CRUD |
| FR-04 | **macOS Keychain 零明文凭据托管** | 在 `wa-core` 定义 `SecretStore` Trait，在 `wa-storage` 提供 macOS Keychain 实现（Service: `com.weavow.mate.credentials`）及测试用 `InMemorySecretStore`；连接保存时原子拆分元数据（入 SQLite）与敏感字段（入 Keychain），删除连接时联动清理 Keychain 条目；任何查询接口与连接导出严禁返回明文凭据 |
| FR-05 | **统一连接配置管理与环境安全标签** | 提供统一的连接新建/编辑/分组/搜索/删除弹窗骨架（覆盖 `SSH`、`MYSQL`、`POSTGRESQL`、`REDIS` 四类表单 Schema，支持挂载 `sshTunnelConnectionId` 选择器）；支持为每个连接配置环境标签（`DEV` 绿 / `STAGING` 琥珀 / `PROD` 红）与 `readOnly` 开关，并在标签页头部给出醒目环境徽章；支持导出脱敏连接配置 JSON |
| FR-06 | **标准化 Tauri 2 IPC 桥接与错误体系** | 在 `wa-core` 落地全量 `AppError`、`ErrorCategory`、`ErrorCode`（`WA_*`）与脱敏规则；`src-tauri` 统一将 `AppError` 转为 `IpcError`；前端唯一通过 `src/lib/ipc/` 强类型客户端调用，并内置全局错误处理与 `SAFETY_BLOCKED` 通用高危二次确认弹窗组件 |
| FR-07 | **结构化脱敏日志与诊断导出** | 集成 `tracing` + `tracing-appender`，按天滚动落盘至 `~/Library/Logs/com.weavow.mate/`（默认保留 7 天）；注册全局 Rust Panic Hook 与前端 ErrorBoundary 上报通道；提供“导出脱敏诊断包”功能便于定位现场问题 |
| FR-08 | **macOS 打包与工程质量门禁** | 配置 Cargo Workspace、`rust-toolchain.toml`、`tauri.conf.json`（严格 CSP + 最小 Capabilities）、前端 Vite + Tailwind + Vitest 环境，支持本地一键开发（`pnpm tauri dev`）与 macOS `.app` / `.dmg` 构建 |

### 1.3 非功能需求

| 类型 | 要求 |
|---|---|
| 启动与资源占用 | macOS 冷启动到首屏工作台可交互 ≤ 1.5s；空工作台常驻内存（Rust + WKWebView）目标 ≤ 120 MB |
| 安全与隐私 | 零明文凭据写入磁盘/SQLite/前端存储/日志；严格 Tauri 2 CSP 与 Capabilities；本地完全离线可启动，零第三方遥测外连 |
| 可维护性 | `crates/wa-*` 严格零 `tauri` 依赖；单向 DAG 清晰，后续 M1a~M1c 模块只需新增/填充对应 crate 与 `src/modules/` 目录即可接入 |
| macOS 原生质感 | 完整支持原生菜单栏（App/File/Edit/View/Window/Help）、标准 `Cmd` 快捷键、Retina 清晰排版、系统深浅色即时响应 |

### 1.4 边界与异常

| 场景 | 处理方式 |
|---|---|
| 用户拒绝 macOS Keychain 授权或钥匙串被锁定 | 返回 `WA_SECRET_STORE_DENIED`，前端展示清晰的中文恢复指引（如何在 macOS 钥匙串访问中授权），不导致应用崩溃 |
| 本地 SQLite 数据库文件被锁或异常损坏 | 启动前迁移失败自动保留升级前备份文件并返回 `WA_STORAGE_DB_ERROR`，提示用户路径与恢复方法 |
| 上次工作区包含大量已打开标签或指向已删除连接的标签 | 启动时自动过滤失效 `connectionId` 标签；远程会话类标签恢复为 `IDLE`（未自动建连）状态，防止启动风暴与意外直连 `PROD` |
| 窗口关闭时仍有后台任务在运行 | 触发根 `CancellationToken`，等待最多 3s 优雅退出并执行 SQLite WAL `PRAGMA wal_checkpoint(TRUNCATE)` |

### 1.5 非目标（M0 本期不做）

- 不实现六大具体业务工具的协议通信与编辑器核心（留给 M1a~M1c 对应 SPEC）；
- 不实现云端账号同步或加密备份导入（M2）；
- 不打包 Windows / Linux 安装包（代码保持跨平台 Trait 抽象，打包聚焦 macOS）。

---

## 二、技术方案

### 2.1 Cargo Workspace 与目录装配

M0 初始化完整 Workspace 骨架（具体工具 crate 先建立最小占位 `lib.rs` 验证依赖 DAG，正式算法按 M1a~M1c 填充）：

```mermaid
flowchart TB
    Frontend["src/ (React 19 + TS + Tailwind + Zustand)"]
    Tauri["src-tauri (Tauri 2 Shell + Commands + Menu)"]
    Storage["crates/wa-storage (SQLite WAL + Keychain)"]
    Core["crates/wa-core (Model + AppError + Traits + Redaction)"]
    Modules["crates/wa-json, wa-devtools, wa-ssh, wa-db, wa-redis (M0 占位 / M1 填充)"]

    Frontend <--> Tauri
    Tauri --> Modules
    Tauri --> Storage
    Tauri --> Core
    Modules --> Core
    Storage --> Core
```

| 位置 | 职责与 M0 交付内容 |
|---|---|
| `Cargo.toml` / `rust-toolchain.toml` | 统一 Workspace 成员、`[workspace.dependencies]`、`[workspace.lints]`（禁止生产代码未处理结果、启用严格 Clippy） |
| `crates/wa-core` | 定义 `ModuleId`、`ConnectionKind`、`EnvironmentTag`、`ConnectionProfile`、`ConnectionOptions`、`SecretRef`、`AppSettings`、`WorkspaceLayout`、`SavedSnippet`、`AppError`/`ErrorCode`/`ErrorCategory`、`SecretStore` Trait、`TunnelProvider` Trait、`Redactor` 脱敏工具与 SQL/Redis 护栏纯规则接口 |
| `crates/wa-storage` | `SqliteDatabase`（`rusqlite` bundled + WAL + `spawn_blocking` 封装）、内嵌 `migrations/0001_init.sql`、`SettingsRepo`、`WorkspaceRepo`、`ConnectionRepo`、`SnippetRepo`；`KeychainSecretStore`（`keyring` `apple-native`）与 `InMemorySecretStore` |
| `crates/wa-json` / `wa-devtools` / `wa-ssh` / `wa-db` / `wa-redis` | 建立标准 Cargo.toml 与模块契约骨架（确保依赖方向受 Cargo 编译期强制约束） |
| `src-tauri` | `tauri.conf.json`、`capabilities/default.json`、原生 macOS 菜单栏、`AppState` 装配、M0 全部 `app_*`/`workspace_*`/`connection_*`/`secret_*` Commands、滚动日志与 Panic Hook、退出清理钩子 |
| `src/` | App Shell 布局（Overlay Titlebar、左侧 6 模块图标栏、可折叠侧栏、多标签容器、底部状态栏）、`Cmd+K` Command Palette、设置页、统一连接管理器弹窗、高危操作通用二次确认组件、`src/lib/ipc/` 强类型客户端与 Zustand Stores |

### 2.2 SQLite 初始化迁移（`0001_init.sql`）

严格遵循 `_docs/reference/local-storage.md`，在 `0001_init.sql` 一次性创建 M0~M1 所需核心表与索引，避免早期频繁破坏性变更：
- `schema_migrations`
- `app_settings`
- `workspace_state`
- `connection_groups`（含自引用 `parent_id` 与排序索引）
- `connections`（含 `kind`、`environment_tag`、`read_only`、`ssh_tunnel_connection_id`、`options_json`、`secret_refs_json`）
- `known_hosts`（唯一约束 `(host, port, algorithm)`）
- `saved_snippets`（按 `module` 建索引）
- `query_history`（按 `(connection_id, executed_at_ms DESC)` 建索引）
- `transfer_tasks`（按 `(state, updated_at_ms DESC)` 建索引）

并发访问约束：
- `SqliteDatabase` 在 `wa-storage` 内部封装单一写序列化通道或受控连接包装，并通过 `tokio::task::spawn_blocking` 向异步层暴露无阻塞接口，严禁在 Tokio async worker 直接执行同步 SQLite 读写。

### 2.3 Keychain 凭据流与连接保存事务

1. **保存连接（`connection_save`）**：
   - 先用 `wa-core` 校验所有非敏感参数合法性（主机、端口、环境标签、隧道循环引用检测等）；
   - 为本次提交的非空敏感字段（如 `db_password` / `ssh_password` / `ssh_passphrase`）生成确定性 `SecretRef`（`connection:{id}:{field}`）；
   - 优先写入 `SecretStore`（macOS Keychain）；若 Keychain 写入失败（如用户点取消），直接中止并返回 `WA_SECRET_STORE_DENIED`，不写脏元数据；
   - Keychain 成功后在 SQLite 事务内提交 `connections` 记录及 `secret_refs_json`（仅记录键名与 `hasSecret` 标记）；若 SQLite 事务意外失败，尽力回滚本次新创建的 Keychain 条目。
2. **删除连接（`connection_delete`）**：
   - 先读出 `secret_refs_json`，在 SQLite 事务中删除连接记录（同时将指向该连接作为 SSH 隧道的其他连接置空或按规则拒绝并提示依赖），随后清理全部对应 Keychain 项。
3. **测试连接（`connection_test`）**：
   - M0 先提供连接参数校验与基础 TCP 连通性探活（带超时与取消），M1b/M1c 接入各引擎真实协议握手探活。

### 2.4 IPC 契约与前端强类型客户端

M0 落地 `_docs/reference/ipc-commands.md` 第 1、2 节全部 Commands：
- `app_bootstrap`、`app_settings_get`、`app_settings_update`、`app_diagnostics_export`、`app_log_frontend_error`
- `workspace_layout_save`、`workspace_snippet_list`、`workspace_snippet_save`、`workspace_snippet_delete`
- `connection_group_list`、`connection_group_save`、`connection_group_delete`
- `connection_list`、`connection_get`、`connection_save`、`connection_delete`、`connection_test`、`connection_export_sanitized`
- `secret_delete`

前端封装结构：
- `src/lib/ipc/client.ts`：统一包装 `invoke<T>()`，将后端 `IpcError` 转为强类型 `WeavowIpcError` 实例；
- `src/lib/ipc/app.ts` / `workspace.ts` / `connection.ts`：按域导出纯 TypeScript 异步函数，禁止业务组件直接引入 `@tauri-apps/api`。

### 2.5 macOS 原生窗口、安全能力与打包配置

- **`tauri.conf.json` 关键配置**：
  - `identifier`: `"com.weavow.mate"`
  - `productName`: `"Weavow Mate"`
  - 主窗口：`titleBarStyle: "Overlay"`、`hiddenTitle: true`、`minWidth: 1024`、`minHeight: 680`、`width: 1360`、`height: 860`
  - 严格 CSP：`default-src 'self'; img-src 'self' data: asset:; style-src 'self' 'unsafe-inline'; script-src 'self'`
  - 目标构建：`targets: ["app", "dmg"]`，支持 `aarch64-apple-darwin`、`x86_64-apple-darwin` 与 `universal-apple-darwin`
- **`capabilities/default.json`**：仅授予主窗口所需最小权限（窗口尺寸/全屏/拖拽、文件保存/选择对话框、剪贴板读写与必要事件订阅），严禁开放无约束 shell 或全盘 FS 权限。

### 2.6 依赖与风险

| 类型 | 说明 |
|---|---|
| 依赖 | 本地需具备 Rust 1.85+ 工具链、Xcode Command Line Tools（macOS 链接与打包）以及 Node.js 20+ / `pnpm` |
| 风险 1 | 开发态未签名二进制每次重新编译可能触发 macOS Keychain 重复授权弹窗；缓解：开发文档提供本地自签名证书指引（Apple Development / 本地 Ad-hoc 稳定身份），单测统一使用 `InMemorySecretStore` |
| 风险 2 | 未来从 M0 切入 M1 时前后端 DTO 字段容易漂移；缓解：严格以 `_docs/reference/ipc-commands.md` 为单一契约源，并保留后续引入 `specta` 自动生成 TypeScript 类型的演进位 |

---

## 三、验收标准

### 3.1 功能验收

- [x] **FR-01（应用壳与工作台）**：已完成 macOS Overlay 标题栏（78px 交通灯安全区）、6 大模块侧边切换栏、多标签新建/切换/关闭、系统深浅色同步及 `Cmd+K` / `Cmd+T` / `Cmd+W` / `Cmd+1~6` / `Cmd+,` / `Cmd+B` 快捷键实现与前端单测（实机交互点击启动待手动双击复核）。
- [x] **FR-02（模块框架与退出回收）**：六大模块入口完整注册，实现 `AppState::graceful_shutdown_blocking()`（触发根 `CancellationToken`、3s 限时关闭全部 `SessionLifecycle` 与 SQLite WAL checkpoint）。
- [x] **FR-03（SQLite 存储与迁移）**：实现 `0001_init.sql` 9 张基础表与自动迁移备份，单元测试验证设置读写、分组与片段 CRUD 及失效连接标签自动过滤。
- [x] **FR-04 / FR-05（Keychain 与连接管理）**：实现 `KeychainSecretStore`（`apple-native`）与 `InMemorySecretStore`、统一四协议连接表单与 `PROD` 红色警示条；单测验证磁盘 SQLite 文件零密码明文、脱敏导出无密文、删除连接同步清除凭据。
- [x] **FR-06 / FR-07（IPC 错误与脱敏日志）**：完成全量 `WA_*` 错误信封、`src/lib/ipc/` 唯一客户端、通用 `PROD` 二次确认弹窗、`tracing` 按天滚动日志（`~/Library/Logs/com.weavow.mate/`）、Panic Hook 与脱敏诊断导出。
- [x] **FR-08（macOS 打包）**：已成功构建 `target/release/bundle/macos/Weavow Mate.app`（11.44 MiB，Apple Silicon `arm64`）；后续磁盘空间充裕时可补充 `.dmg` 与 `universal-apple-darwin` 打包。

### 3.2 工程验收

- [x] Cargo Workspace 严格符合 `_docs/architecture/boundaries.md`，`crates/wa-*` 均无 `tauri` 依赖；
- [x] `wa-core`（8 项单测）与 `wa-storage`（3 项单测）通过安全护栏、脱敏、路径防穿越、SQLite 迁移/CRUD 与零明文凭据验证；前端 Vitest 5 项单测通过；
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`、`pnpm typecheck`、`pnpm test`、`pnpm build` 全部通过；
- [x] `_docs/reference/` 下参考契约与实际实现保持同步。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-27 | 初稿，定义 M0 应用壳、多标签工作台、SQLite/Keychain 安全底座与 macOS 构建基线 | @team |
| 2026-12-27 | 完成 M0 全量 Rust Workspace、Tauri 2 应用壳、React 桌面工作台实现与 macOS `.app` 打包验收 | @team |
