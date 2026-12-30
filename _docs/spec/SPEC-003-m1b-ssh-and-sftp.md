---
spec_id: SPEC-003
title: M1b SSH 交互终端、端口转发隧道底座与联动 SFTP 文件管理器
last_updated: 2026-12-28
status: implemented
owner: '@team'
---

# SPEC-003：M1b SSH 交互终端、端口转发隧道底座与联动 SFTP 文件管理器

> 本文档定义 Weavow Mate M1b 里程碑的完整需求与工程技术方案：基于纯 Rust 异步协议栈 `russh` + `russh-sftp` 实现 SSH 交互终端、Host Key 指纹校验（`known_hosts`）、多跳 ProxyJump 堡垒机、本地端口转发隧道（实现 `wa-core::TunnelProvider` 为 M1c 数据库/Redis 提供隧道复用）以及支持 SSH 会话一键联动的 SFTP 文件管理器与队列传输引擎。

---

## 一、需求概述

### 1.1 背景与目标

研发与 SRE 工程师高频需要登录开发/预发/生产 Linux 服务器查看日志、执行命令、通过跳板机转发端口以及上传/下载配置文件。M1b 目标是：
- **零 C 动态库依赖**：采用纯 Rust `russh` + `russh-sftp`，确保 macOS Apple Silicon 打包干净稳定；
- **SSH ↔ SFTP 原生联动**：在已建立的 SSH 终端会话上直接复用底层认证连接开启 SFTP 子系统，免二次登录与重复输入口令；
- **安全默认开启**：严格校验远端 Host Key SHA-256 指纹（首次确认 TOFU，指纹变更阻断防 MITM），凭据由 macOS Keychain 托管，SFTP 路径防穿越且下载先写 `.weavow.part` 后原子重命名；
- **高吞吐背压可控**：SSH PTY 输出采用微批合并经 Tauri 2 `Channel` 推送至 `@xterm/xterm`，避免 `cat` 大日志拖慢界面；SFTP 并发限流并支持暂停/继续/取消。

### 1.2 核心功能点（FR）

| FR-ID | 模块 | 能力 | 规则与约束 |
|---|---|---|---|
| FR-01 | `ssh` | 多认证方式连接与 `known_hosts` 指纹校验 | 支持密码（Keychain / 临时输入）、本地私钥（支持 `~` 展开与口令）、macOS `ssh-agent`（`SSH_AUTH_SOCK`）；握手校验 SHA-256 指纹，未知主机返回 `WA_SSH_HOST_KEY_UNTRUSTED` 供弹窗确认，指纹变更返回 `WA_SSH_HOST_KEY_CHANGED` 强阻断 |
| FR-02 | `ssh` | 多跳 ProxyJump 与本地端口转发（含 `TunnelProvider`） | 支持在 `SshOptions.jumpHostConnectionId` 配置跳板机（递归防环上限 5 跳）经 `direct-tcpip` 穿透；支持在活跃会话上启停本地端口转发（仅绑定 `127.0.0.1`），并实现 `wa-core::TunnelProvider` 供 M1c 数据库/Redis 复用 |
| FR-03 | `ssh` | 交互式 PTY 终端与微批流式输出 | 前端采用 `@xterm/xterm` + `addon-fit` + `addon-search` + `addon-web-links`；Rust 侧以 12ms / 16 KiB 微批合并 PTY stdout 经 `tauri::ipc::Channel` 推送；支持 `ResizeObserver` 防抖同步远端终端行列、快捷键搜索与侧栏 SSH 常用片段一键输入 |
| FR-04 | `sftp` | 独立与 SSH 联动 SFTP 会话 | 支持直接按连接配置打开独立 SFTP，或从活跃 SSH 终端一键调用 `sftp_open_from_ssh` 复用底层已认证连接开启 SFTP 子系统 |
| FR-05 | `sftp` | 远端目录浏览与文件系统操作 | 支持路径面包屑导航、返回上级/主目录、刷新、新建目录（`MKDIR`）、重命名（`RENAME`）、删除（`DELETE`）、修改权限（`CHMOD`）与小文本文件（≤ 2 MiB）快捷在线阅读编辑保存 |
| FR-06 | `sftp` | 队列式分块上传下载与生命周期控制 | 全局并发信号量限流（默认 3 并发），128 KiB 分块流式读写，经 `Channel<TransferProgress>` 实时推送速率与进度；支持暂停（`PAUSE`）、继续（`RESUME`）与取消（`CANCEL`）；下载防路径穿越并写入 `.weavow.part` 完成后原子重命名 |

### 1.3 非功能需求

| 类型 | 要求 |
|---|---|
| 安全与隐私 | 密码/私钥口令仅存 macOS Keychain（内存 `SecretString`），终端输入输出与私钥原文严禁写入滚动日志；本地转发仅监听 `127.0.0.1` |
| 背压与稳定 | SSH stdout 经有界通道与 12ms/16KiB 微批推送；标签关闭或应用退出时 3s 内释放全部 SSH 会话、SFTP 子系统、端口转发与传输任务 |
| 架构解耦 | `crates/wa-ssh` 严禁依赖 `tauri`，输出流与传输进度通过 Trait/回调抽象由 `src-tauri` 桥接至 `tauri::ipc::Channel` |

---

## 二、技术方案

### 2.1 涉及 Crate、应用壳与前端模块

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-core` | 扩展 | 新增 `KnownHostStore` 与 `ConnectionLookup` Trait，支撑 `wa-ssh` 在无循环依赖下访问连接与指纹持久化 |
| `crates/wa-storage` | 扩展 | 新增 `known_host_repo.rs`（`KnownHostStore` 与 `ConnectionLookup` 实现及单测） |
| `crates/wa-ssh` | 实现 | `model.rs`（SSH/SFTP/端口转发/传输 DTO 与回调 Trait）、`host_key.rs`（SHA-256 指纹校验器）、`client.rs`（`russh` 多认证、ProxyJump 与本地端口转发）、`terminal.rs`（PTY 会话与 12ms/16 KiB 微批推送）、`sftp.rs`（独立/联动 SFTP 浏览、快捷编辑与队列传输管理器）、`lib.rs`（`SshEngineManager`、`TunnelProvider`、`SessionLifecycle` 与内存 Mock SSH Server 测试） |
| `src-tauri/src/commands/` | 新增 | `ssh.rs`（19 个 `ssh_*` 与 `sftp_*` Commands，桥接 `tauri::ipc::Channel`） |
| `src/lib/ipc/` | 新增 | `ssh.ts`（SSH 与 SFTP 强类型 IPC、Base64 UTF-8 编解码与 `Channel` 订阅封装） |
| `src/modules/ssh/` | 新增 | `SshWorkbench.tsx`、`HostKeyModal.tsx`、`PortForwardDrawer.tsx`、`TerminalBottomBar.tsx`、`QuickCommandsPopover.tsx`、`quickCommandUtils.ts`（`@xterm/xterm` 终端、Host Key 确认/阻断弹窗、端口转发抽屉、一键联动 SFTP、electerm 风格 Quick Commands 快捷命令面板/置顶条与 Batch Input 批量/多终端广播输入栏） |
| `src/modules/sftp/` | 新增 | `SftpWorkbench.tsx`、`RemoteTextEditorModal.tsx`（远端文件浏览、增删改权、小文本快捷编辑器、底部传输队列抽屉） |

### 2.2 关键状态与安全流转

1. **Host Key 校验**：`KnownHostVerifier` 在 `russh::client::Handler::check_server_key` 内查询已持久化或本次会话临时信任的指纹；拒绝时把具体指纹与原因存入共享原子槽供建连返回精准 `WA_SSH_HOST_KEY_UNTRUSTED` / `WA_SSH_HOST_KEY_CHANGED`（含 `details`）。
2. **SSH 复用底层句柄**：`SshConnectionHandle` 封装 `Arc<russh::client::Handle<ClientHandler>>` 与取消令牌，支持在其上同时创建 PTY Shell、`direct-tcpip` 本地端口转发以及联动 SFTP 子系统。
3. **测试策略**：在 `crates/wa-ssh` 内使用 `russh::server` 构建纯内存本机 Mock SSH Server 集成测试，覆盖 Host Key 拒绝/信任、密码认证、PTY 读写与本地端口转发 `TunnelProvider` 闭环验证，无需外网或外部 SSH 容器。

---

## 三、验收标准

### 功能验收

- [x] **FR-01 ~ FR-03（SSH 终端与隧道）**：支持密码/私钥/Agent 建连、Host Key 指纹弹窗确认与变更阻断、多跳 ProxyJump、本地端口转发启停以及 `@xterm/xterm` 实时交互与搜索。
- [x] **FR-04 ~ FR-06（SFTP 文件管理）**：支持独立打开与从活跃 SSH 会话一键联动打开 SFTP、目录浏览与增删改权、小文本快捷编辑、分块上传下载进度展示及暂停/恢复/取消控制。

### 工程验收

- [x] `crates/wa-ssh` 严禁依赖 `tauri`，生产代码零 `.unwrap()` / `.expect()`；
- [x] `wa-ssh` 与 `wa-storage` 单元测试与纯内存 `tokio::io::duplex` Mock SSH Server 集成测试全部通过（Rust 23/23，Vitest 6/6）；
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`、`pnpm typecheck`、`pnpm test`、`pnpm build` 与 macOS `.app` 打包（16.33 MiB）全部通过；
- [x] 同步更新 `_docs/prd/PRD.md` 与 `_docs/reference/ipc-commands.md`。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-28 | 初稿，定义 M1b SSH 交互终端、隧道底座与联动 SFTP 文件管理器技术方案 | @team |
| 2026-12-28 | 完成 M1b 全部 Rust 协议栈、19 个 IPC 命令、前端工作台与 macOS `.app` 打包验收，状态更新为 `implemented` | @team |
| 2026-12-28 | 优化 SSH 终端底部留白（24px 独立外层安全边距 + `lineHeight: 1.18`）并新增参考 electerm 的 Quick Commands（置顶条/标签检索/增删改/仅输入模式）与 Batch Input（单/多行、历史翻阅、多 SSH 标签同步广播） | @team |
