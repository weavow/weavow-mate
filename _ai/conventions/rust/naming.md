---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 命名与 IPC 标识规范

## Rust 代码命名

严格遵守 Rust API Guidelines 与 Clippy 默认约束：

- **Crate 名**：统一 `wa-` 前缀 + 小写连字符（`wa-core`、`wa-storage`、`wa-json`、`wa-ssh`、`wa-db`、`wa-redis`、`wa-devtools`）；代码中引用为下划线（`wa_core`）。
- **模块与文件名**：全小写 `snake_case`，按职责拆分（如 `tunnel_manager.rs`、`postgres_driver.rs`、`tree_index.rs`），单元测试同文件内联 `#[cfg(test)] mod tests` 或放入 `tests/` 目录。
- **类型、Trait 与枚举**：`UpperCamelCase`（如 `ConnectionProfile`、`SecretRef`、`DbDriver`、`SessionState`）；禁止使用 `I` 前缀命名 Trait（用 `SecretStore`、`TunnelProvider` 而非 `ISecretStore`）。
- **函数与方法**：`snake_case`；异步方法无需 `async_` 前缀；返回 `Option` / `Result` 的获取方法遵循 `get_*` / `find_*` / `load_*` 语义区分。
- **常量与静态量**：`SCREAMING_SNAKE_CASE`（如 `DEFAULT_SQL_ROW_LIMIT`、`KEYCHAIN_SERVICE_NAME`）。
- **强类型 ID**：优先使用语义化 Newtype 或清晰别名（如 `ConnectionId`、`SessionId`、`TransferTaskId`），避免多个 `String` 参数传错位置。

## Tauri IPC Command 与事件命名

完整清单见 `_docs/reference/ipc-commands.md`，命名统一遵循：

1. **Command 名称**：`{domain}_{verb}_{noun}` 全小写下划线，动词语义清晰：
   - 域前缀固定：`app_`、`workspace_`、`connection_`、`secret_`、`json_`、`devtools_`、`ssh_`、`sftp_`、`db_`、`redis_`
   - 示例：`connection_list`、`connection_save`、`ssh_session_open`、`ssh_session_resize`、`sftp_transfer_start`、`db_query_execute`、`db_query_cancel`、`json_document_parse`
2. **Event 名称**（全局低频状态广播）：`{domain}:{event_name}`（如 `ssh:session-state`、`sftp:transfer-progress`、`app:theme-changed`）。
3. **Channel 流（高频/单会话专属流）**：用于 SSH 终端字节流、SQL 批量流式行、大文件 SFTP 进度，避免全局 Event 广播带来的序列化与分发开销。
4. **JSON 序列化字段风格**：所有跨越 Tauri IPC 的 DTO 统一使用 `#[serde(rename_all = "camelCase")]`，枚举标签统一 `SCREAMING_SNAKE_CASE`（如 `MY_SQL` → 显式 `#[serde(rename = "MYSQL")]`、`POSTGRESQL`、`CONNECTED`、`SAFETY_BLOCKED`），与 TypeScript 习惯及参考文档保持严格一致。

## 本地存储与 macOS 标识命名

详见 `_docs/reference/local-storage.md`：

- **Bundle Identifier**：`com.weavow.mate`
- **macOS Keychain Service**：`com.weavow.mate.credentials`
- **Keychain Account Key 格式**：`{resource_type}:{resource_id}:{secret_field}`（如 `connection:conn_01J...:password`、`connection:conn_01J...:ssh_passphrase`）
- **SQLite 表与列**：表名全小写复数 `snake_case`（如 `connection_groups`、`connections`、`query_history`），列名 `snake_case`，主键统一为 `id`（ULID/UUIDv7 文本），时间戳统一为 UTC ISO-8601 或 Unix 毫秒整型（列后缀 `_ms`）。

## TypeScript / React 命名

- **组件文件与组件名**：`PascalCase`（如 `JsonTreeView.tsx`、`SshTerminalPane.tsx`、`SqlResultGrid.tsx`）。
- **Hooks 与 Store**：`use*` 驼峰（如 `useWorkspaceStore.ts`、`useSshSession.ts`）。
- **IPC 封装函数**：与后端 Command 对应但使用前端 `camelCase`（如 `ipc/ssh.ts` 中 `openSshSession` 调用 `invoke('ssh_session_open', ...)`）。
