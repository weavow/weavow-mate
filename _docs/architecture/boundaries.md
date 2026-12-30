---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 模块边界与依赖规则

## 前后端与进程边界

| 层次 | 拥有权（做什么） | 严禁越界（不做什么） |
|---|---|---|
| 前端工作台（`src/`，WKWebView） | 工作台多标签/分屏布局、表单校验与交互反馈、CodeMirror 6 编辑器、xterm.js 终端渲染、虚拟化结果表格、快捷键分发与主题切换 | 不在 JS 线程全量解析超大 JSON、不直接管理网络 Socket / SSH / 数据库连接、不在 `localStorage` 存敏感凭据、不在组件内直接调用 `@tauri-apps/api` |
| Tauri 应用壳（`src-tauri`） | 窗口与 macOS 原生菜单生命周期、`AppState` 装配、IPC Command/Channel 参数转换与鉴权/限额、退出时回收全部会话与隧道 | 不编写 SQL 语法分析、SSH 协议状态机、大 JSON 索引算法等核心业务逻辑 |
| 纯 Rust 引擎层（`crates/wa-*`） | 协议通信、连接池、会话与传输状态机、大 JSON 索引与 Diff、SQL/Redis 安全护栏、本地 SQLite 与 Keychain 读写 | **严禁依赖 `tauri` crate**、不感知前端视图组件结构、禁止绕过 `SecretStore` 明文落盘凭据 |

## 仓库内部依赖层级（严格 DAG）

依赖方向按 Level 约束：**上层（Level 数字更小）可依赖下层（Level 数字更大）；严禁反向依赖、循环依赖与非授权跨模块互引**。

| Level | 模块路径 | 职责 | 允许依赖 |
|---|---|---|---|
| Level 0 | `src/`、`src-tauri` | 桌面 UI 视图层与 Tauri 2 应用壳适配层 | `src/` 仅经 `src/lib/ipc/` 调 `src-tauri`；`src-tauri` 可依赖 Level 1/2/3 全部 crate |
| Level 1 | `crates/wa-json`、`crates/wa-ssh`、`crates/wa-db`、`crates/wa-redis`、`crates/wa-devtools` | 六大工具域纯 Rust 引擎（`wa-ssh` 同时承载 SSH 与 SFTP） | `wa-core`；`wa-db` 与 `wa-redis` 仅允许依赖 `wa-core` 定义的 `TunnelProvider` Trait（由 `wa-ssh` 实现，在 `src-tauri` 注入） |
| Level 2 | `crates/wa-storage` | SQLite 元数据仓储、迁移引擎与 macOS Keychain `SecretStore` 实现 | 仅依赖 `wa-core` |
| Level 3 | `crates/wa-core` | 纯领域模型、强类型 ID、`AppError`、Trait 定义（`SecretStore`/`TunnelProvider`/`ProgressSink`）、脱敏与安全护栏纯规则 | 仅依赖通用基础库（`serde`/`thiserror`/`chrono`/`secrecy` 等），**零内部依赖、零 IO、零 Tauri** |

## 关键跨模块协作边界

1. **SSH ↔ SFTP 联动**：
   - `wa-ssh` 统一维护 `SshConnectionPool` 与底层 `russh` 会话句柄；同一远端主机支持在已建立的 SSH 连接上复用通道开启多个 PTY Shell 与 SFTP 子系统会话，避免重复握手与重复输入二次认证（MFA/Passphrase）。
2. **SSH 隧道 ↔ Database / Redis**：
   - `wa-core` 定义窄接口 `TunnelProvider`（输入目标 `host:port` 与 `ssh_connection_id`，返回绑定在 `127.0.0.1:<ephemeral_port>` 的 `TunnelLease` RAII 句柄，Drop 时自动释放转发）；
   - `wa-db` 与 `wa-redis` 仅依赖 `Arc<dyn TunnelProvider>`，不直接耦合 `wa-ssh` 内部实现，既能无缝支持经跳板机连 MySQL/PostgreSQL/Redis，又能保持单测高度隔离。
3. **凭据读取边界**：
   - 所有引擎通过 `Arc<dyn SecretStore>` 在建立连接瞬间按 `SecretRef` 临时读取凭据（封装为 `SecretString`），建连后尽快释放内存，不跨会话长期缓存明文密码，也不回传至前端。
4. **流式进度与终端输出解耦**：
   - `wa-core` 定义轻量的事件接收 Trait（如 `TerminalOutputSink`、`TransferProgressSink`），由 `src-tauri` 实现并桥接到 `tauri::ipc::Channel`；如此 `wa-ssh` / `wa-db` 无需依赖 `tauri` 即可实时推送终端字节流与传输进度。
