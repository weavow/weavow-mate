---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 统一错误码与分类参考

> 所有跨越 Rust → Tauri IPC 的错误均归入本表稳定错误码（`WA_*`），由 `crates/wa-core` 统一定义，禁止各模块私自拼接无规范错误码。处理规范见 `_ai/conventions/rust/error-handling.md`。

## 1. 参数与输入校验错误（`VALIDATION_ERROR`，不可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_VALIDATION_INVALID_INPUT` | 通用参数非法 | 端口超出 `1..=65535`、必填连接名或主机为空、枚举值非法 |
| `WA_JSON_SYNTAX_ERROR` | JSON 语法解析失败 | 文本存在语法错误（`details` 附精准 `line`、`column`、`byteOffset`） |
| `WA_JSON_PATH_INVALID` | JSONPath 表达式非法 | 语法错误的查询路径 |
| `WA_JSON_FILE_TOO_LARGE` | JSON 文件超过打开上限 | 文件超过 `json.maxOpenFileBytes` 限制 |
| `WA_DEVTOOLS_INVALID_REGEX` | 正则表达式语法非法 | 无效正则语法或不支持的标志位 |
| `WA_DEVTOOLS_DECODE_FAILED` | 编解码/JWT 格式非法 | 非法 Base64、非法 Hex、非三段式 JWT |

## 2. 认证与凭据错误（`AUTH_OR_SECRET_ERROR`，不可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_SECRET_STORE_DENIED` | 系统钥匙串拒绝访问 | 用户取消 macOS Keychain 授权弹窗或钥匙串已锁定 |
| `WA_SECRET_NOT_FOUND` | 关联凭据缺失 | SQLite 中存在 `SecretRef` 但 Keychain 项已被外部删除 |
| `WA_SSH_AUTH_FAILED` | SSH 认证失败 | 密码错误、私钥不匹配、私钥口令错误或 `ssh-agent` 无可用密钥 |
| `WA_SSH_HOST_KEY_UNTRUSTED` | 首次连接未知主机指纹 | 需弹窗展示 SHA-256 指纹待用户确认信任 |
| `WA_SSH_HOST_KEY_CHANGED` | 远端主机指纹发生变化 | 高危告警：可能存在重装主机或中间人攻击，默认阻断连接 |
| `WA_DB_AUTH_FAILED` | 数据库认证失败 | MySQL / PostgreSQL 用户名、密码或认证插件被拒 |
| `WA_REDIS_AUTH_FAILED` | Redis 认证失败 | AUTH / ACL 凭据错误或无权限 |

## 3. 连接与网络错误（`CONNECTION_ERROR`，可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_NET_CONNECT_FAILED` | 网络建连失败 | DNS 解析失败、端口拒绝连接（ECONNREFUSED）或网络不可达 |
| `WA_NET_TLS_HANDSHAKE_FAILED` | TLS 握手或证书校验失败 | 自签证书未信任、域名不匹配或协议版本不兼容 |
| `WA_SSH_TUNNEL_FAILED` | SSH 隧道建立或维持失败 | 跳板机不可达、远端禁止 `AllowTcpForwarding` 或隧道意外断开 |
| `WA_SESSION_NOT_FOUND` | 会话不存在或已关闭 | 对已关闭或失效的 `sessionId` 发起操作 |
| `WA_SESSION_DISCONNECTED` | 会话意外断开 | 远端主动断开或保活心跳连续失败 |

## 4. 协议与查询执行错误（`PROTOCOL_OR_QUERY_ERROR`，不可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_DB_QUERY_FAILED` | SQL 执行报错 | 语法错误、表/列不存在、约束冲突、无 SQL 权限（`details` 附引擎原生错误码） |
| `WA_DB_UNSUPPORTED_TYPE` | 未支持的特殊列类型 | 遇到未知扩展类型时的明确降级提示 |
| `WA_REDIS_COMMAND_FAILED` | Redis 服务端返回错误 | `WRONGTYPE`、语法错误、只读副本拒绝写入等 |
| `WA_SFTP_REMOTE_ERROR` | SFTP 远端操作失败 | 远端权限不足、路径不存在、非空目录删除失败 |

## 5. 本地存储与文件系统错误（`FS_OR_STORAGE_ERROR`，不可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_STORAGE_DB_ERROR` | 本地 SQLite 读写或迁移失败 | 数据库锁冲突超时、磁盘只读或 Schema 异常 |
| `WA_STORAGE_NOT_FOUND` | 目标本地记录不存在 | 指定的 `connectionId`、`groupId` 或 `snippetId` 不存在 |
| `WA_FS_IO_ERROR` | 本地文件读写失败 | 无本地读写权限、文件被删除或磁盘空间不足 |
| `WA_SFTP_PATH_TRAVERSAL` | 拦截非法路径穿越 | 远端文件名含 `..` 或绝对路径试图逃逸目标下载目录 |

## 6. 安全护栏拦截（`SAFETY_BLOCKED`，需显式确认或解除只读）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_DB_READONLY_BLOCKED` | 数据库只读连接拦截写操作 | 开启 `readOnly` 的连接尝试执行 DML/DDL |
| `WA_DB_SAFETY_BLOCKED` | 数据库高危语句护栏拦截 | `PROD` 连接检测到 `DROP`/`TRUNCATE`/`ALTER` 或无 `WHERE` 的 `DELETE`/`UPDATE`（返回确认上下文与一次性 `confirmToken`） |
| `WA_REDIS_READONLY_BLOCKED` | Redis 只读连接拦截写命令 | 开启 `readOnly` 的连接尝试修改/删除 Key |
| `WA_REDIS_SAFETY_BLOCKED` | Redis 高危命令护栏拦截 | 检测到 `FLUSHALL`/`FLUSHDB`/`SHUTDOWN`/`CONFIG`/`KEYS *` 等高危操作 |

## 7. 取消与超时（`CANCELED_OR_TIMEOUT`，可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_OPERATION_CANCELED` | 操作被用户主动取消 | 取消 SQL 查询、中止 SFTP 传输、关闭标签中断建连 |
| `WA_OPERATION_TIMEOUT` | 操作执行超时 | 连接超时、SQL 执行超时、正则回溯超时 |

## 8. 内部异常（`INTERNAL_ERROR`，不可重试）

| 错误码 | 含义 | 典型场景 |
|---|---|---|
| `WA_INTERNAL_UNEXPECTED` | 未预期内部错误 | 内部状态机违背不变量 |
| `WA_INTERNAL_TASK_PANICKED` | 后台任务异常 Panic 捕获 | 单个异步/阻塞任务 Panic，已隔离防整个应用崩溃 |
