---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 技术选型说明

## 核心技术栈

### 1. 桌面壳与 Rust 核心

| 类别 | 选型 | 版本约束 | 选型理由 |
|---|---|---|---|
| 桌面应用框架 | **Tauri 2** | `2.x` | 复用 macOS 原生 WKWebView，安装包小（约 15~25 MB）、静默内存远低于 Electron，原生支持 `Channel` 流式传输与细粒度 Capabilities |
| 核心语言与构建 | **Rust**（Cargo Workspace） | MSRV `1.85+` | 内存安全、无 GC 停顿、并发与二进制性能优异；多 crate 隔离让核心引擎完全独立于 UI |
| 异步运行时 | `tokio` + `tokio-util` | `1.x` | Rust 异步生态事实标准，提供 `CancellationToken`、有界通道与 `spawn_blocking` 线程池 |
| 序列化与错误处理 | `serde` / `serde_json` + `thiserror` | 稳定最新版 | 强类型 IPC DTO 编解码与结构化领域错误模型 |
| 凭据安全 | `keyring`（`apple-native`）+ `secrecy` + `zeroize` | 稳定最新版 | 原生接入 macOS Keychain，内存中敏感字符串自动擦除且防 `Debug` 泄漏 |
| 本地元数据存储 | `rusqlite`（`bundled` 特性） | `0.32+` | 内置静态编译 SQLite3，零 macOS 系统库版本差异，WAL 模式高性能持久化工作区/连接/历史 |
| SSH / SFTP 引擎 | `russh` + `russh-keys` + `russh-sftp` | 稳定最新版 | **纯 Rust 实现**，无 `libssh2` / `OpenSSL` C 交叉编译坑，原生异步支持 ProxyJump、端口转发与 SFTP |
| MySQL / MariaDB 驱动 | `mysql_async`（`rustls`） | 稳定最新版 | 纯 Rust 异步驱动，支持动态 `Row`/`Value` 检查、多结果集、连接 ID 取消（`KILL QUERY`）与 TLS |
| PostgreSQL 驱动 | `tokio-postgres` + `deadpool-postgres` + `tokio-postgres-rustls` | 稳定最新版 | 工业级异步 PG 驱动，原生提供 `CancelToken`、动态列 OID 映射与服务端 Notice 捕获 |
| Redis 驱动 | `redis`（`tokio-comp` + `tls-rustls` + `cluster-async`） | 稳定最新版 | 官方生态主力 crate，支持 RESP2/RESP3、TLS、单机/Sentinel/Cluster 与流式 `SCAN` |
| JSON 与小工具引擎 | `serde_json` + `serde_json_path` + `similar` + `regex` + `base64` + `sha2` + `uuid` + `chrono` | 稳定最新版 | 零外网依赖纯本地计算，覆盖大 JSON 索引/JSONPath/Diff 与全部高频研发小工具 |
| 日志与诊断 | `tracing` + `tracing-subscriber` + `tracing-appender` | `0.1.x` | 异步上下文友好的结构化日志与 macOS 按天滚动落盘 |

### 2. 前端桌面工作台

| 类别 | 选型 | 版本约束 | 选型理由 |
|---|---|---|---|
| UI 框架与语言 | **React 19 + TypeScript + Vite** | TS `5.x`（`strict`） | 研发效率高、组件生态成熟、热更新快 |
| 样式与基础组件 | **Tailwind CSS + Radix UI（shadcn/ui）** | 最新稳定版 | 可访问性完备、轻量可定制、易于打磨 macOS 原生质感与深浅色主题 |
| 状态管理 | **Zustand** | `5.x` | 轻量无样板代码，适合管理多标签工作台、分屏布局与设置状态 |
| 代码编辑器（JSON / SQL） | **CodeMirror 6** | `6.x` | 较 Monaco 更轻量、启动快、内存占用低，模块化扩展 JSON 折叠/SQL 补全与自定义 Lint 灵活 |
| 终端仿真（SSH / Redis CLI） | **`@xterm/xterm`** + `fit`/`webgl`/`search`/`web-links` | `5.x` | 业界最成熟的 VT100/ANSI 终端渲染引擎，完整兼容 vim/tmux/htop 与真彩色输出 |
| 大数据表格与虚拟列表 | **`@tanstack/react-table` + `@tanstack/react-virtual`** | 最新稳定版 | 轻松支撑万行 SQL 结果集、大 SFTP 目录与百万节点虚拟 JSON 树流畅滚动 |
| 包管理器与测试 | `pnpm` + `Vitest` + React Testing Library | 最新稳定版 | 锁文件确定性高、单测快速 |

## 不引入的组件（显式约束）

- **不引入 Electron / Chromium 捆绑运行时**：避免动辄 150MB+ 包体与多进程高内存占用。
- **避免强依赖系统 OpenSSL / `libssh2` 动态库**：统一选用 `rustls` 与纯 Rust 协议栈，消除 macOS `arm64` / `x86_64` Universal Binary 打包时的 C 链接与库路径隐患。
- **不引入外部重型本地数据库服务**：元数据一律使用内嵌 `rusqlite`（bundled），保证开箱即用、单文件易备份。
- **首期不引入云端同步后端与第三方遥测 SDK**：坚持 Local-First 与开发者隐私零上传原则。

## 依赖升级与安全审计原则

1. Workspace 根目录 `Cargo.toml` 统一管理 `[workspace.dependencies]` 版本，避免不同 crate 混用多套 `tokio` / `serde` / `rustls`；
2. 严禁在生产构建中使用未固定 revision 的 git 依赖；
3. 每次发版前运行 `cargo audit`、`cargo deny check`（如有配置）与 `pnpm audit`，优先消除网络协议与 TLS 相关高危漏洞。
