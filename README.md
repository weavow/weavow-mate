<div align="center">

<img src="src-tauri/icons/128x128@2x.png" width="88" height="88" alt="Weavow Mate Logo" />

# Weavow Mate

**面向研发与运维工程师的轻量级、Local-First 一站式开发者桌面工具集**

基于 **Rust + Tauri 2 + React 19** 构建 · macOS 优先 · 纯 Rust 协议栈 · 零明文凭据落盘

[![Rust](https://img.shields.io/badge/Rust-1.85%2B-orange?logo=rust)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri-2.x-24C8DB?logo=tauri)](https://v2.tauri.app/)
[![React](https://img.shields.io/badge/React-19-61DAFB?logo=react)](https://react.dev/)
[![macOS](https://img.shields.io/badge/macOS-13%2B-000000?logo=apple)](https://www.apple.com/macos/)
[![License](https://img.shields.io/badge/License-Apache%202.0-blue.svg)](./LICENSE)

</div>

---

## 为什么选择 Weavow Mate？

日常开发与运维往往需要同时打开在线 JSON 网页、独立 SSH/SFTP 客户端、数据库 GUI、Redis / ES / Kafka 客户端以及各种编解码网站——不仅窗口割裂、内存高企，还存在把业务敏感数据粘贴到第三方网站的安全风险。

**Weavow Mate** 将高频开发与运维工具收口进单一轻量原生桌面工作台：

- **原生轻量、纯 Rust 协议栈**：采用 Tauri 2（macOS 原生 WKWebView）而非 Electron，完整 `.app` 包体仅约 **25 MB**；SSH/SFTP（`russh`）、MySQL/PostgreSQL、Redis、Elasticsearch、Kafka（`kafka-protocol`）均使用纯 Rust 异步驱动与 `rustls`，零 OpenSSL / `libssh2` / `librdkafka` C 动态库依赖。
- **跨工具原生联动**：活跃 SSH 会话可一键展开同会话 SFTP（免二次认证）；MySQL、PostgreSQL、Redis、Elasticsearch 与 Kafka 均可透明复用 SSH 端口转发隧道直连内网服务。
- **Local-First & 默认安全**：
  - 所有本地小工具（JSON / 编解码 / JWT / 正则 / Diff）**100% 离线本机计算**，无云端账号、无遥测上报。
  - 所有密码、SSH 私钥口令与访问 Token 均托管于 **macOS Keychain**（`com.weavow.mate.credentials`），本地 SQLite（WAL）仅保存非敏感元数据与引用键。
  - 内置 `DEV` / `STAGING` / `PROD` 环境标签与 **`PROD` 安全护栏**，自动拦截并二次确认高危操作（无 `WHERE` 的 `DELETE`/`UPDATE`、`DROP`/`TRUNCATE`、`FLUSHALL`/`FLUSHDB`、ES/Kafka 破坏性操作等）。
  - 结构化滚动日志与诊断包导出均强制二次脱敏。

---

## 核心功能模块

| 模块 | 核心引擎 | 主要能力 |
|---|---|---|
| **JSON 格式化与阅读** | `wa-json` | 格式化/压缩/转义/去转义、精准行列语法报错、2MB+ 大文件（最高 200MB）Rust 增量索引虚拟树、JSONPath 检索、结构/文本双栏 Diff |
| **SSH 交互终端** | `wa-ssh` | `russh` + `@xterm/xterm` 多标签终端、密码 / 私钥 / `ssh-agent` 认证、Host Key TOFU 指纹校验与变更阻断、ProxyJump 多跳堡垒机、本地端口转发、快捷命令片段与批量输入 |
| **SFTP 文件管理** | `wa-ssh` | 独立连接或从活跃 SSH 会话一键联动、远程目录树与文件列表、分块并发上传/下载队列（支持进度与取消）、权限/重命名管理与小文本远程快捷编辑 |
| **数据库客户端** | `wa-db` | 支持 **MySQL / MariaDB** 与 **PostgreSQL**；SSH 隧道穿透、库/表/索引/DDL 元数据树、CodeMirror 6 SQL 编辑器、虚拟滚动结果表、查询取消（`KILL QUERY` / `CancelToken`）、CSV / JSON / SQL 导出与只读/`PROD` 护栏 |
| **Redis 客户端** | `wa-redis` | 单机 / TLS / Sentinel / Cluster + SSH 隧道、基于 `SCAN` 的命名空间树浏览、String / Hash / List / Set / ZSet 可视化编辑、TTL 管理、内置 CLI 与危险命令护栏 |
| **Elasticsearch 客户端** | `wa-es` | HTTP/HTTPS、无认证 / Basic / API Key / Bearer + SSH 隧道；集群概览与节点健康、索引（Mapping / Settings / Alias）管理、多条件可视化数据浏览（表格 / JSON 双视图）、REST / DSL 开发者控制台 |
| **Kafka 客户端** | `wa-kafka` | 纯 Rust `kafka-protocol`；PLAINTEXT / TLS / SASL（`PLAIN`、`SCRAM-SHA-256`、`SCRAM-SHA-512`）与多 Broker 自动 SSH 隧道转发；集群概览、Topics 分区水位与配置管理、消息浏览与发送、消费组 Lag 实时监控 |
| **高频开发小工具箱** | `wa-devtools` | 100% 本地离线计算：时间戳 ↔ 日期多时区互转、Base64 / URL / Unicode 编解码、JWT 解析与验签、线性安全正则测试、UUID / ULID / Hash / HMAC 生成、双栏文本 Diff |

---

## 常用快捷键（macOS）

> 应用仅注册 `Cmd` 组合键，严禁拦截 `Ctrl` 组合键，确保终端内 `vi` / `tmux` / `bash` 快捷键原生无冲突。

| 快捷键 | 功能 |
|---|---|
| `Cmd + K` | 打开 / 关闭全局命令面板 |
| `Cmd + T` / `Cmd + W` | 新建 / 关闭当前工作区标签页 |
| `Cmd + B` | 折叠 / 展开左侧连接与导航栏 |
| `Cmd + ,` | 打开全局设置 |
| `Cmd + 1` ~ `Cmd + 8` | 快速切换八大工具模块 |

---

## 系统架构

核心领域引擎位于 Cargo Workspace `crates/wa-*`，**严格零 `tauri` 依赖**，可独立编译、单测与复用；`src-tauri` 仅作为薄 IPC 适配与原生桌面壳层。

```mermaid
flowchart TB
    subgraph UI["桌面壳与工作台前端 (Level 0)"]
        Web["React 19 + TypeScript (src/)<br/>Zustand · CodeMirror 6 · xterm.js · TanStack Virtual"]
        Shell["Tauri 2 Native Shell (src-tauri/)<br/>原生菜单 · Capabilities · IPC & Streaming Channels"]
        Web <--> Shell
    end

    subgraph Engines["纯 Rust 领域引擎 (Level 1 · 零 tauri 依赖)"]
        direction LR
        Json["wa-json"]
        Dev["wa-devtools"]
        Ssh["wa-ssh<br/>SSH / SFTP / Tunnel"]
        Db["wa-db<br/>MySQL / PG"]
        Redis["wa-redis"]
        Es["wa-es"]
        Kafka["wa-kafka"]
    end

    Storage["wa-storage (Level 2)<br/>SQLite WAL + macOS Keychain (SecretStore)"]
    Core["wa-core (Level 3)<br/>领域模型 · AppError · 脱敏 · Trait 契约 · 安全护栏"]

    Shell --> Engines
    Shell --> Storage
    Engines --> Core
    Storage --> Core
```

### 目录结构

```text
weavow-mate/
├── src/                    # React 19 + TypeScript + Tailwind CSS 前端工作台
│   ├── app/                # 窗口框架、侧边栏、命令面板、设置弹窗、错误边界
│   ├── components/         # 通用组件（连接弹窗、环境标识、PROD 二次确认弹窗等）
│   ├── lib/ipc/            # 强类型 Tauri IPC 客户端封装
│   ├── modules/            # 八大工具模块视图（json / ssh / sftp / database / redis / es / kafka / devtools）
│   └── stores/             # Zustand 工作台状态管理
├── src-tauri/              # Tauri 2 应用壳、原生菜单、脱敏滚动日志、IPC Commands
├── crates/
│   ├── wa-core/            # 领域模型、统一错误码（WA_*）、脱敏、核心 Trait 与安全规则
│   ├── wa-storage/         # SQLite WAL 持久化、版本化迁移、macOS Keychain 封装
│   ├── wa-json/            # 大文件 JSON 索引、格式化、JSONPath 与结构 Diff 引擎
│   ├── wa-devtools/        # 时间戳、编解码、JWT、正则、Hash/UUID 与文本 Diff 引擎
│   ├── wa-ssh/             # 纯 Rust SSH 终端、ProxyJump、端口转发隧道与 SFTP 引擎
│   ├── wa-db/              # MySQL / PostgreSQL 异步查询引擎、导出器与护栏
│   ├── wa-redis/           # Redis 客户端、SCAN 树与内置 CLI 引擎
│   ├── wa-es/              # Elasticsearch HTTP/TLS 客户端与安全护栏
│   └── wa-kafka/           # 纯 Rust Kafka 二进制协议客户端（含 SASL/TLS/SSH 隧道）
└── _docs/                  # 产品基线（PRD）、架构设计、ADR 与各模块技术规范（SPEC）
```

---

## 快速开始

### 环境要求

- **操作系统**：macOS 13.0+（Apple Silicon / Intel）
- **Rust**：`1.85+`（通过 [rustup](https://rustup.rs/) 安装，已提供 `rust-toolchain.toml`）
- **Node.js**：`20+`（推荐 `22+`）与 **pnpm**
- **Xcode Command Line Tools**：`xcode-select --install`

### 本地开发

```bash
# 1. 克隆仓库
git clone https://github.com/weavow/weavow-mate.git
cd weavow-mate

# 2. 安装前端依赖
pnpm install

# 3. 启动 Tauri 桌面开发模式（自动拉起 Vite 热更新与 Rust 后端）
pnpm tauri dev
```

### 打包发布

```bash
# 仅打包 macOS .app（产物位于 target/release/bundle/macos/Weavow Mate.app）
pnpm tauri build --bundles app

# 同时打包 .app 与 .dmg 安装镜像
pnpm tauri build
```

### 代码检查与测试

```bash
# 前端类型检查、单元测试与生产构建
pnpm typecheck
pnpm test
pnpm build

# Rust 格式检查、全仓 Clippy（零警告策略）与全量单元测试
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

---

## 本地数据目录与环境变量

Weavow Mate 遵循 Apple macOS 文件系统规范（Bundle ID：`com.weavow.mate`）：

| 用途 | 默认路径 / 服务名 |
|---|---|
| 元数据数据库（SQLite WAL） | `~/Library/Application Support/com.weavow.mate/weavow.db` |
| 临时缓存目录 | `~/Library/Caches/com.weavow.mate/` |
| 按天滚动脱敏日志 | `~/Library/Logs/com.weavow.mate/weavow-mate.YYYY-MM-DD.log` |
| 敏感凭据托管 | macOS Keychain（Service：`com.weavow.mate.credentials`） |

开发或自动化测试时可通过环境变量覆盖默认行为：

| 环境变量 | 说明 |
|---|---|
| `WEAVOW_LOG_LEVEL` | 覆盖日志级别（`trace` / `debug` / `info` / `warn` / `error`） |
| `WEAVOW_DATA_DIR` | 覆盖本地 SQLite 数据目录（便于多实例或测试隔离） |
| `WEAVOW_LOG_DIR` | 覆盖本地滚动日志目录 |
| `WEAVOW_DISABLE_KEYCHAIN` | 仅限开发/无头 CI 测试使用内存凭据库（生产构建忽略） |

---

## 路线图（Roadmap）

- [x] **M0**：Tauri 2 + Cargo Workspace 底座、多标签工作台、`Cmd+K` 命令面板、SQLite WAL、macOS Keychain 与脱敏日志
- [x] **M1a**：JSON 格式化与大文件虚拟阅读 + 高频开发小工具箱
- [x] **M1b**：SSH 交互终端、Host Key 校验、ProxyJump、端口转发隧道与联动 SFTP 文件管理
- [x] **M1c**：MySQL / PostgreSQL 数据库客户端与 Redis 可视化客户端 + `PROD` 安全护栏
- [x] **扩展模块**：Elasticsearch 可视化客户端（类 es-client）与纯 Rust Kafka 客户端
- [ ] **M2（规划中）**：Windows / Linux 跨平台打包与系统凭据适配（Credential Manager / Secret Service）、更多数据源驱动（SQLite / ClickHouse / MongoDB）、加密配置导入导出与多窗口分离

---

## 文档导航

更详细的架构决策与各模块规范请参阅 `_docs/` 目录：

- [产品与技术基线（PRD）](./_docs/prd/PRD.md)
- [系统架构概览](./_docs/architecture/overview.md) & [模块边界与依赖规则](./_docs/architecture/boundaries.md)
- [技术选型说明](./_docs/architecture/tech-stack.md) & [ADR-001 架构决策](./_docs/decisions/ADR-001-tauri2-rust-workspace-and-security-boundary.md)
- [本地存储与 Keychain 参考](./_docs/reference/local-storage.md) & [配置项与限额参考](./_docs/reference/config-keys.md)
- [IPC 命令与流式契约参考](./_docs/reference/ipc-commands.md)

---

## 参与贡献

欢迎提交 Issue、Feature Request 与 Pull Request！

1. Fork 本仓库并从 `main` 创建特性分支（如 `feat/xxx` 或 `fix/xxx`）。
2. 遵循项目工程规范：生产 Rust 代码禁用 `.unwrap()` / `.expect()`，领域 crate 不引入 `tauri` 依赖，严禁明文凭据落盘。
3. 提交前确保全部检查与测试通过：
   ```bash
   pnpm typecheck && pnpm test && cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
   ```
4. 提交信息遵循 Conventional Commits 格式（如 `feat(kafka): support topic partition resize`、`fix(ssh): handle keepalive timeout`）。

---

## 开源协议

本项目基于 [Apache License 2.0](./LICENSE) 开源。
