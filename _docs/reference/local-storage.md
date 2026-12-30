---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 本地存储、SQLite Schema 与 macOS Keychain 参考

> 本文件是 `crates/wa-storage` 的权威数据存储规范，记录 macOS 标准目录布局、SQLite 表结构、迁移约定与 macOS Keychain 凭据映射。

## 1. macOS 本地目录布局

遵循 Apple macOS 文件系统规范，应用 Bundle ID 为 `com.weavow.mate`：

| 用途 | macOS 路径 | 说明 |
|---|---|---|
| 核心元数据目录 | `~/Library/Application Support/com.weavow.mate/` | 存放 `weavow.db`（WAL 模式：`weavow.db-wal` / `weavow.db-shm`），**严禁存放明文密码或私钥** |
| 临时缓存目录 | `~/Library/Caches/com.weavow.mate/` | 存放 SFTP 临时分片、大文件索引临时缓存，随时可安全清空 |
| 滚动日志目录 | `~/Library/Logs/com.weavow.mate/` | `tracing-appender` 按天滚动的脱敏运行日志（默认保留 7 天） |
| 敏感凭据托管 | **macOS Keychain**（Service: `com.weavow.mate.credentials`） | 托管全部密码、SSH 私钥口令与 Token |

> 开发或自动化测试时，可通过环境变量 `WEAVOW_DATA_DIR` 覆盖元数据目录，避免污染本机日常使用数据。

## 2. SQLite 配置与迁移策略

- **驱动与模式**：`rusqlite`（`bundled` SQLite3），启动时强制执行：
  - `PRAGMA journal_mode = WAL;`
  - `PRAGMA foreign_keys = ON;`
  - `PRAGMA busy_timeout = 5000;`
  - `PRAGMA synchronous = NORMAL;`
- **版本化内嵌迁移**：SQL 迁移脚本内嵌在 `crates/wa-storage/migrations/`（`0001_init.sql`、`0002_...`），由 `schema_migrations` 表追踪已应用版本；单次迁移在事务内原子执行，升级前自动为 `weavow.db` 生成备份副本（如 `weavow.db.bak.v{n}`）。

## 3. 核心表结构规划（M0 起步，后续按模块演进）

| 表名 | 职责 | 关键字段 |
|---|---|---|
| `schema_migrations` | 迁移版本记录 | `version` (PK, INTEGER)、`name` (TEXT)、`applied_at_ms` (INTEGER) |
| `app_settings` | 全局键值对设置 | `key` (PK, TEXT)、`value_json` (TEXT)、`updated_at_ms` (INTEGER) |
| `workspace_state` | 窗口与工作台恢复快照 | `id` (PK, TEXT，默认 `default`)、`active_module` (TEXT)、`layout_json` (TEXT)、`updated_at_ms` (INTEGER) |
| `connection_groups` | 连接分组树 | `id` (PK, TEXT ULID)、`kind` (`SSH` / `MYSQL` / `POSTGRESQL` / `REDIS` / `ALL`)、`parent_id` (NULLABLE FK)、`name` (TEXT)、`sort_order` (INTEGER)、`created_at_ms`、`updated_at_ms` |
| `connections` | 非敏感连接配置真相 | `id` (PK, TEXT ULID)、`group_id` (NULLABLE FK)、`kind` (`SSH` / `MYSQL` / `POSTGRESQL` / `REDIS`)、`name` (TEXT)、`environment_tag` (`DEV` / `STAGING` / `PROD`)、`read_only` (INTEGER 0/1)、`host` (TEXT)、`port` (INTEGER)、`username` (TEXT)、`ssh_tunnel_connection_id` (NULLABLE FK 指向 `SSH` 类型连接)、`options_json` (TEXT，仅存非敏感扩展配置如 TLS 模式、默认库、ProxyJump 链、超时等)、`secret_refs_json` (TEXT，逻辑 Keychain 引用映射，**严禁存密文**)、`last_connected_at_ms`、`created_at_ms`、`updated_at_ms` |
| `known_hosts` | 应用受管 SSH Host Key 指纹 | `id` (PK, TEXT)、`host` (TEXT)、`port` (INTEGER)、`algorithm` (TEXT)、`fingerprint_sha256` (TEXT)、`first_seen_at_ms`、`last_verified_at_ms`；唯一索引 `(host, port, algorithm)` |
| `saved_snippets` | 常用 SQL / SSH / Redis / JSONPath 片段 | `id` (PK, TEXT ULID)、`module` (TEXT)、`title` (TEXT)、`content` (TEXT)、`tags_json` (TEXT)、`created_at_ms`、`updated_at_ms` |
| `query_history` | 脱敏执行历史（SQL / Redis 命令） | `id` (PK, TEXT ULID)、`connection_id` (TEXT)、`module` (`DATABASE` / `REDIS`)、`database_name` (TEXT)、`statement` (TEXT，不含绑定密码与结果正文)、`status` (`SUCCESS` / `FAILED` / `CANCELED` / `BLOCKED`)、`duration_ms` (INTEGER)、`row_count` (INTEGER)、`executed_at_ms` (INTEGER)；定期按保留条数上限裁剪 |
| `transfer_tasks` | SFTP 传输历史与可恢复任务元数据 | `id` (PK, TEXT ULID)、`connection_id` (TEXT)、`direction` (`UPLOAD` / `DOWNLOAD`)、`local_path` (TEXT)、`remote_path` (TEXT)、`total_bytes` (INTEGER)、`transferred_bytes` (INTEGER)、`state` (TEXT)、`error_code` (TEXT)、`created_at_ms`、`updated_at_ms` |

## 4. macOS Keychain 凭据规范

所有敏感字段统一通过 `wa_core::SecretStore` 读写，底层在 macOS 上对接 Security.framework Keychain：

- **Service Name**：固定为 `com.weavow.mate.credentials`
- **Account Key 命名规范**：`{resource_type}:{resource_id}:{secret_field}`

| 场景 | Account Key 示例 | 存储内容 |
|---|---|---|
| SSH 登录密码 | `connection:01J9...:ssh_password` | 用户登录密码 |
| SSH 私钥口令 | `connection:01J9...:ssh_passphrase` | 加密私钥文件解锁口令 |
| SSH 内联导入私钥 | `connection:01J9...:ssh_private_key` | 仅当用户选择内联托管而非本地 `~/.ssh/` 路径引用时使用 |
| 数据库密码 | `connection:01J9...:db_password` | MySQL / PostgreSQL 密码 |
| Redis 认证密码 | `connection:01J9...:redis_password` | Redis AUTH / ACL 密码 |
| 自定义客户端 TLS 私钥口令 | `connection:01J9...:tls_key_passphrase` | mTLS 客户端密钥口令 |

### 凭据生命周期不变量

1. 删除 `connections` 记录时，必须同步遍历 `secret_refs_json` 并删除对应的 Keychain 条目（幂等忽略已不存在的条目）；
2. 导出连接配置默认执行 `connection_export_sanitized`，自动剔除全部 Keychain 内容；
3. 单元测试严禁访问真实 macOS Keychain，统一注入 `InMemorySecretStore`。
