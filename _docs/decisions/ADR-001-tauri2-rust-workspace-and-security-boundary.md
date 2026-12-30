---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# ADR-001: 采用 Tauri 2 + 纯 Rust 模块化 Workspace 与 macOS Keychain 安全隔离架构

## 状态

已采纳（2026-12-27）

## 背景

`weavow-mate` 定位为面向研发与运维工程师的 macOS 优先一体化桌面工具集，首期即需在一个应用内高质量集成 **JSON 格式化阅读、SSH 终端、SFTP 文件管理、MySQL/PostgreSQL 数据库客户端、Redis 可视化客户端及高频开发小工具箱**。

这类工具同时具备以下高挑战特征：
1. **复杂专业 UI 密度高**：需要成熟的代码编辑器（JSON/SQL 高亮、折叠、自动补全）、完整兼容 vim/tmux/htop 的 VT100/ANSI 终端仿真器，以及能流畅渲染万行结果集与超长目录的虚拟表格；
2. **重协议与高性能计算需求**：大 JSON 索引/Diff、并发 SSH 跳板机与端口转发、大文件分块 SFTP、动态数据库查询取消与连接池管理；
3. **高敏感度安全要求**：直接接触生产服务器私钥、数据库/Redis 密码与生产数据，绝不能明文落盘或在误操作时缺乏护栏；
4. **macOS 优先且保留跨平台演进能力**：首期需交付轻量、原生手感好的 macOS Universal Binary，未来可扩展至 Windows / Linux。

因此在正式编写代码前，需拍板四项核心基础决策。

## 方案对比

### 1. 桌面 UI 框架

| 方案 | 优点 | 缺点 |
|---|---|---|
| **Tauri 2（Rust 核心 + React/TS 前端，推荐）** | 直接复用业界最成熟的 `@xterm/xterm`、CodeMirror 6、TanStack Table/Virtual；复用 macOS 原生 WKWebView，包体小（~20MB）、内存远低于 Electron；Tauri 2 原生提供定向 `Channel` 流与细粒度 Capabilities | 需同时维护 Rust 与 TypeScript 两套工具链；大数据需设计合理的 IPC 分页/切片与背压策略 |
| 纯 Rust GPUI（Zed 框架） | 极致 GPU 原生渲染性能、macOS 一等公民、无 WebView | API 仍处于快速演进期，SSH 终端仿真、SQL 编辑器、虚拟数据网格组件缺乏现成稳定生态，首期交付 6 大模块工期风险极高 |
| 纯 Rust iced / egui | 纯 Rust 单二进制、零前端依赖 | 中文输入法（IME）、复杂代码编辑器、VT100 终端与 macOS 原生精致工作台打磨成本高 |
| Electron（Node.js + Chromium） | Web 生态成熟 | 包体庞大（150MB+）、常驻内存高、原生性能与底层协议能力弱于 Rust |

### 2. Rust 核心组织方式

| 方案 | 优点 | 缺点 |
|---|---|---|
| **Cargo Workspace 多 Crate，领域引擎零 `tauri` 依赖（推荐）** | `wa-core`/`wa-storage`/`wa-json`/`wa-ssh`/`wa-db`/`wa-redis`/`wa-devtools` 均为纯 Rust 库，编译增量快、边界强制不可越界、可完全脱离 GUI 运行单元测试与基准测试 | 初期需规划清晰 Trait 抽象（如 `TunnelProvider`、`SecretStore`、`ProgressSink`） |
| 全部代码写在 `src-tauri` 单 Crate 内 | 目录简单 | 随 6 大工具膨胀极易形成网状依赖、编译变慢，且业务逻辑与 Tauri 上下文耦合难测 |

### 3. SSH/SFTP 与 TLS 协议栈选型

| 方案 | 优点 | 缺点 |
|---|---|---|
| **纯 Rust 协议栈（`russh` + `russh-sftp` + `rustls` + `mysql_async` + `tokio-postgres` + `redis`）** | 零 `OpenSSL` / `libssh2` 系统 C 动态库依赖，macOS Apple Silicon + Intel Universal Binary 打包极稳，全异步原生契合 Tokio | 部分极老旧 SSH 服务器的废弃加密算法需显式评估兼容范围 |
| C 绑定封装（`ssh2` / `openssl` / `libpq`） | 历史协议兼容久 | macOS 交叉编译 Universal Binary 易踩 C 工具链与动态库链接坑；多为阻塞 API，需额外线程池包装 |

### 4. 本地元数据与敏感凭据存储

| 方案 | 优点 | 缺点 |
|---|---|---|
| **SQLite（bundled WAL）存非敏感元数据 + macOS Keychain 存全部凭据（推荐）** | 零明文密钥落盘，直接依托 macOS 系统安全机制；SQLite 负责结构化分组、历史、片段与工作区恢复，迁移可靠 | 首次访问 Keychain 需处理 macOS 授权提示与开发签名一致性；需抽象 `SecretStore` 便于单测和未来跨平台 |
| 全部存入单一本地加密 JSON/SQLite 文件 | 跨平台实现统一 | 每次启动需用户输入主密码解锁（影响工具高频启动体验），或自管本地密钥易引入安全短板 |

## 决策

1. **采用 Tauri 2（Rust 后端核心 + React 19 / TypeScript / Tailwind CSS / CodeMirror 6 / `@xterm/xterm` / TanStack Virtual）**作为桌面端技术底座。
2. **采用 Cargo Workspace 多 Crate 分层架构**：`crates/wa-core`（模型/错误/Trait）→ `crates/wa-storage`（SQLite + Keychain）→ 五大引擎 Crate（`wa-json`、`wa-ssh`、`wa-db`、`wa-redis`、`wa-devtools`）→ `src-tauri` 薄 IPC 适配壳；**严格禁止 `crates/wa-*` 依赖 `tauri`**。
3. **统一采用纯 Rust 异步网络与 TLS 栈**（`russh`、`russh-sftp`、`mysql_async`、`tokio-postgres`、`redis`、`rustls`）与 `rusqlite`（`bundled`），确保 macOS 打包干净可靠，并通过 `TunnelProvider` 复用 `wa-ssh` 能力为数据库与 Redis 提供 SSH 隧道穿透。
4. **严格分离元数据与敏感凭据**：SQLite 仅存配置与 `SecretRef`，全部密码与私钥口令由 macOS Keychain 托管，并建立全链路日志脱敏与 `PROD` 环境执行护栏。

## 后果

- **正面**：在最短研发周期内兼顾 Rust 原生级性能/内存优势与 Web 生态顶级的编辑器/终端/表格交互体验；模块边界清晰，支持按里程碑并行迭代六大工具模块；打包干净、安全性达到开发者日常直连生产环境的标准。
- **负面**：需维护 Rust DTO 与前端 TypeScript IPC 类型同步（严格对照 `_docs/reference/ipc-commands.md`，后续可引入 `specta`/`ts-rs` 自动化生成）；大文件/高频终端输出需严格落实分页、切片与微批背压规范。
- **后续**：在 M0 阶段落地 `SPEC-001`（应用壳、多标签工作台、SQLite 迁移、Keychain 封装与 IPC 错误契约），并尽早验证 macOS Universal Binary 构建与开发态 Keychain 签名体验。
