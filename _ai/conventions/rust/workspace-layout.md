---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# Workspace 与目录规范

## 仓库目录结构

采用 **Cargo Workspace 多 Crate + Tauri 2 + React/TypeScript** 一体化单仓布局，把“纯 Rust 引擎”与“Tauri 壳/前端 UI”清晰隔离：

```text
weavow-mate/
├── _ai/                         # AI 上下文、编码规范与 Prompt 工作流
├── _docs/                       # 架构、ADR、PRD、SPEC、参考契约
├── Cargo.toml                   # Workspace 根配置（统一 workspace.dependencies 与 lints）
├── Cargo.lock                   # 锁定依赖版本（提交入库）
├── rust-toolchain.toml          # 锁定 Rust 工具链版本与 clippy/rustfmt 组件
├── package.json                 # 前端依赖与脚本（pnpm 管理）
├── pnpm-lock.yaml
├── vite.config.ts               # Vite 构建配置
├── tsconfig.json                # TypeScript 严格模式配置
├── crates/                      # 纯 Rust 核心与业务引擎（严禁依赖 tauri）
│   ├── wa-core/                 # Level 3：纯领域模型、AppError、SecretStore Trait、脱敏工具、安全规则
│   ├── wa-storage/              # Level 2：本地 SQLite (WAL + 迁移) 与 macOS Keychain 适配实现
│   ├── wa-json/                 # Level 1：大 JSON 索引、格式化、JSONPath、Diff、压缩/转义引擎
│   ├── wa-ssh/                  # Level 1：纯 Rust SSH 会话管理、ProxyJump、端口转发隧道与 SFTP 传输引擎
│   ├── wa-db/                   # Level 1：统一 DbDriver Trait、MySQL/PostgreSQL 执行引擎、元数据探查与 SQL 护栏
│   ├── wa-redis/                # Level 1：Redis 连接管理、Key 树扫描、数据结构读写与 CLI 执行引擎
│   └── wa-devtools/             # Level 1：时间戳、Base64/URL/JWT、正则、Hash/UUID、文本 Diff 引擎
├── src-tauri/                   # Level 0：Tauri 2 桌面应用壳（薄适配层）
│   ├── Cargo.toml
│   ├── tauri.conf.json          # 窗口、打包（macOS .app/.dmg）、CSP 与元数据配置
│   ├── capabilities/            # Tauri 2 细粒度权限声明
│   ├── icons/                   # macOS .icns 与应用图标
│   └── src/
│       ├── main.rs              # 极薄入口，调用 lib::run()
│       ├── lib.rs               # 装配 AppState、tracing 日志、生命周期钩子与注册全部 Commands
│       ├── state.rs             # 全局 AppState（持各引擎管理器与共享 CancellationToken）
│       ├── commands/            # 按模块拆分的 Tauri IPC Command 适配器（无重业务逻辑）
│       └── menu.rs              # macOS 原生菜单栏、快捷键与窗口生命周期管理
└── src/                         # Level 0：React + TypeScript 桌面工作台前端
    ├── main.tsx                 # 前端入口
    ├── app/                     # App Shell：侧边栏、多标签容器、分屏、Command Palette、主题
    ├── lib/
    │   ├── ipc/                 # 唯一允许调用 @tauri-apps/api 的强类型 IPC 客户端层
    │   └── utils/               # 纯前端格式化/快捷键/剪贴板辅助函数
    ├── stores/                  # Zustand 工作台、标签、设置与会话状态 Store
    ├── components/              # 跨工具复用的基础 UI 组件（对话框、虚拟表格、代码编辑器包装等）
    └── modules/                 # 按六大工具域拆分的视图与交互组件
        ├── json/                # JSON 格式化、树形视图、Diff、JSONPath
        ├── ssh/                 # SSH 会话树与 xterm.js 终端面板
        ├── sftp/                # SFTP 双栏/树形文件管理器与传输队列
        ├── database/            # MySQL/PostgreSQL 对象树、SQL 编辑器、结果集表格
        ├── redis/               # Redis Key 树、值编辑器与 CLI
        └── devtools/            # 高频开发小工具箱
```

## 依赖方向约束

严格执行单向 DAG 依赖（详见 `_docs/architecture/boundaries.md`）：

- `src/` → 通过 `src/lib/ipc/` 调用 `src-tauri` IPC Commands / Channels
- `src-tauri` → `crates/wa-*`（全部领域引擎、存储层与核心模型）
- `crates/wa-db`、`crates/wa-redis` → `crates/wa-core`、`crates/wa-ssh`（仅依赖隧道接口 `TunnelProvider` 以支持经 SSH 跳板连接，不依赖 SSH 终端 UI 状态）
- `crates/wa-json`、`crates/wa-ssh`、`crates/wa-devtools` → `crates/wa-core`（必要时通过 Trait 交互 `wa-storage`）
- `crates/wa-storage` → `crates/wa-core`
- `crates/wa-core` → 仅依赖通用基础库（`serde`、`thiserror`、`chrono`、`uuid` 等），**严禁依赖任何其他 `wa-*` crate、`tauri` 或具体网络/数据库驱动**

## 禁止事项

- 禁止在 `src-tauri/src/commands/` 中堆砌复杂协议解析、SQL 拼接或大文件算法，必须下沉至对应 `crates/wa-*`；
- 禁止在 `crates/wa-*` 中引入 `tauri` 依赖（事件/进度推送一律通过 `wa-core` 定义的回调 Trait 或 Tokio channel 解耦）；
- 禁止新增无边界的大杂烩 `wa-common`、`wa-utils` crate，通用契约收敛于 `wa-core`；
- 禁止业务模块直接跨模块访问彼此私有数据库表或未公开内部状态。
