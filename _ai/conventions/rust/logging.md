---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 日志、诊断与脱敏规范

## 日志框架与输出路径

- Rust 侧统一使用 `tracing` + `tracing-subscriber` + `tracing-appender`；严禁在业务代码中使用 `println!`、`eprintln!` 或 `dbg!`。
- **落盘位置（macOS 标准路径）**：`~/Library/Logs/com.weavow.mate/weavow-mate.YYYY-MM-DD.log`（按天滚动，默认保留最近 7 天，单文件与总占用受限）。
- **开发模式**：同时输出彩色可读日志到终端 stderr 与 JSON/结构化日志到文件；可通过 `WEAVOW_LOG_LEVEL` 或应用设置动态调整日志级别。
- **前端错误捕获**：前端全局 ErrorBoundary 与未捕获 Promise 异常通过专用 IPC 上报摘要至 Rust 日志系统，便于单一日志目录统一排查。

## 级别使用规范

| 级别 | 使用场景 |
|---|---|
| `TRACE` | 协议帧细节、单次虚拟滚动切片查询（仅排查特定问题时手动开启） |
| `DEBUG` | IPC Command 耗时、SQLite 迁移细节、SSH 握手协商参数、连接池复用 |
| `INFO` | 应用启停、工具模块激活、连接建立/关闭、SFTP 传输开始与完成、SQL/Redis 执行摘要（不含数据正文） |
| `WARN` | 网络瞬断重连、Host Key 变更告警、查询超时取消、危险 SQL 护栏拦截、Keychain 项缺失 |
| `ERROR` | SQLite 读写失败、协议解码异常、未预期 Panic、内部状态不一致 |

## 推荐结构化关联字段

通过 `tracing::instrument(skip(...), fields(...))` 或结构化宏绑定统一字段：

- `module`：`shell` / `storage` / `json` / `ssh` / `sftp` / `db` / `redis` / `devtools`
- `connection_id`：连接配置 ID（非主机凭据）
- `session_id`：活跃会话/终端/查询会话 ID
- `task_id`：SFTP 传输任务或长耗时作业 ID
- `duration_ms`：操作耗时（毫秒）
- `error_code`：`WA_*` 稳定错误码

> 使用 `#[tracing::instrument]` 时，**必须显式 `skip(...)`** 跳过所有包含凭据、原始 JSON 文档正文、SQL 参数或终端输入字节流的参数！

## 敏感信息脱敏红线

以下内容**严禁**出现在任何级别的日志、诊断导出包、错误提示或崩溃报告中：
- 数据库密码、Redis AUTH 密码、SSH 密码、SSH 私钥原文及口令（Passphrase）、包含密码的完整 DSN/Connection URI；
- macOS Keychain 返回的任何明文 Secret；
- SSH 交互终端的原始按键输入与输出流（可能包含用户在远端输入的 `sudo` 密码或密钥）；
- 用户正在查看/编辑的 JSON 原文、JWT 签名原文、数据库查询结果行正文或 Redis Value 明文；
- 仅可记录脱敏摘要（如字节长度、耗时、行数、错误码、掩码后的主机/端口与 `SecretRef` 键名）。
