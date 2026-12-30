---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 术语表（统一语言）

> 所有代码命名、IPC 契约、SQLite 表名、UI 文案与文档统一采用本表定义，避免同义词混用。

| 术语 | 英文 / 代码标识 | 定义 |
|---|---|---|
| 应用壳 | App Shell / `src-tauri` | 基于 Tauri 2 的原生 macOS 窗口宿主、菜单栏、IPC 适配与全局资源生命周期管理层 |
| 工作台 | Workbench / `WorkspaceLayout` | 承载侧边栏工具切换、多标签页、分屏视图与 `Cmd+K` 命令面板的统一主界面 |
| 工具模块 | Tool Module / `ModuleId` | 应用内集成的六大功能域之一：`JSON`、`SSH`、`SFTP`、`DATABASE`、`REDIS`、`DEVTOOLS` |
| 连接配置 | `ConnectionProfile` / `connectionId` | 持久化于本地 SQLite 的非敏感远程连接元数据（不含密码明文） |
| 凭据引用 | `SecretRef` | 指向 macOS Keychain 中敏感凭据项的逻辑键名（格式 `{resource_type}:{resource_id}:{secret_field}`） |
| 凭据库 | `SecretStore` | `wa-core` 定义的敏感信息读写抽象，macOS 下由系统 Keychain 实现，单测下由内存实现 |
| 环境标签 | `EnvironmentTag` | 连接的环境归属标识：`DEV`（开发）、`STAGING`（测试/预发）、`PROD`（生产） |
| 安全执行护栏 | Safety Guard / `SAFETY_BLOCKED` | 对 `PROD` 连接或高危语句（无 `WHERE` 删改、`DROP`、`FLUSHALL` 等）进行前置静态拦截并要求二次确认的机制 |
| SSH 隧道 | SSH Tunnel / `TunnelProvider` | 由 `wa-ssh` 在本地 `127.0.0.1` 临时端口拉起的 `direct-tcpip` 转发通道，供 `wa-db` / `wa-redis` 穿透跳板机访问内网数据库或 Redis |
| 跳板机多跳 | ProxyJump | SSH 先连接堡垒机（Bastion），再经其转发连接内网目标主机的多跳链路能力 |
| 联动 SFTP | Linked SFTP | 在已建立的 SSH 终端会话上直接复用底层认证连接开启 SFTP 子系统，免二次登录与 MFA |
| 主机指纹校验 | Host Key Verification (`known_hosts`) | SSH 握手时比对服务端公钥 SHA-256 指纹的安全机制，用于防范中间人攻击（MITM） |
| JSON 增量索引 | JSON Tree Index | `wa-json` 在 Rust 侧为大 JSON 构建的轻量字节偏移树索引，用于驱动前端虚拟滚动与快速检索而不卡顿 WebView |
| 定向流通道 | Tauri `Channel` | Tauri 2 提供的单向高频流通道，用于承载 SSH 终端字节流与 SFTP 传输进度，避免全局 Event 广播开销 |
| 脱敏诊断包 | Sanitized Diagnostics Bundle | 供排障导出、已严格剔除密码/私钥/用户数据正文的本地运行日志与环境摘要包 |
