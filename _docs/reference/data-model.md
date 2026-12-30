---
last_updated: 2026-12-27
status: active
owner: '@team'
---

# 领域模型与状态机参考

> 本文件记录 `crates/wa-core` 定义的核心领域对象、枚举、Trait 契约以及会话/传输状态机，前后端 DTO 与 SQLite 持久化模型均以此为准。

## 1. 模块与连接核心枚举

### 工具模块标识（`ModuleId`）

| 枚举值 | 说明 |
|---|---|
| `JSON` | JSON 格式化与大文件阅读工具 |
| `SSH` | SSH 交互终端与端口转发管理 |
| `SFTP` | SFTP 远程文件管理器 |
| `DATABASE` | 关系型数据库客户端（MySQL / PostgreSQL） |
| `REDIS` | Redis 可视化客户端 |
| `DEVTOOLS` | 高频开发小工具箱 |

### 连接类型（`ConnectionKind`）与环境标签（`EnvironmentTag`）

- **`ConnectionKind`**：`SSH`、`MYSQL`、`POSTGRESQL`、`REDIS`（M2 预留 `SQLITE`、`CLICKHOUSE`、`MONGODB`）
- **`EnvironmentTag`**：
  - `DEV`（绿色，开发/本地环境）
  - `STAGING`（琥珀色，测试/预发环境）
  - `PROD`（红色，生产环境；默认触发危险操作护栏与顶部强视觉提醒）

### 凭据引用（`SecretRef`）

`SecretRef` 仅表示逻辑定位键（如 `connection:01J9...:db_password`），结构体内**严禁**携带明文密码。所有在内存中短暂持有的密文必须使用 `secrecy::SecretString` 封装。

## 2. 核心领域对象

| 模型 | 关键字段 | 说明 |
|---|---|---|
| `ConnectionProfile` | `id`、`groupId`、`kind`、`name`、`environmentTag`、`readOnly`、`host`、`port`、`username`、`sshTunnelConnectionId`、`options`、`secretRefs` | 统一连接配置模型；各协议差异参数放入强类型枚举 `ConnectionOptions`（`SshOptions` / `MysqlOptions` / `PostgresOptions` / `RedisOptions`） |
| `WorkspaceLayout` | `activeModule`、`sidebarWidth`、`tabs: Vec<TabState>`、`activeTabId`、`splitConfig` | 记录当前桌面工作台标签页与分屏状态；仅保存可恢复的静态上下文（如 `connectionId`、文件路径、草稿文本引用），不存活跃句柄 |
| `DbColumnMeta` & `DbCellValue` | 列名、数据库原生类型名、是否可空；单元格强类型值（`Null` / `Bool` / `Int64Str` / `DecimalStr` / `Float64` / `Text` / `Json` / `BytesPreview`） | 显式区分 64 位整数/高精度小数与 IEEE-754 浮点，彻底避免 JavaScript `Number` 精度丢失 |
| `SafetyCheckResult` | `decision`（`ALLOW` / `BLOCK_READONLY` / `REQUIRE_CONFIRM`）、`riskLevel`、`statementSummary`、`reason`、`confirmToken` | SQL 与 Redis 安全护栏评估结果 |

## 3. 核心 Trait 契约（`wa-core`）

- **`SecretStore`**：`set_secret(key, SecretString)`、`get_secret(key) -> Option<SecretString>`、`delete_secret(key)`、`has_secret(key) -> bool`
- **`TunnelProvider`**：`open_tunnel(ssh_connection_id, target_host, target_port, cancel) -> Result<TunnelLease>`（`TunnelLease` 暴露 `local_addr: SocketAddr`，Drop 或显式 `close()` 时回收端口转发）
- **`DbDriver`**：统一数据库驱动接口（`connect`、`ping`、`list_metadata`、`execute_query`、`cancel_query`、`close`），M1c 由 `MysqlDriver` 与 `PostgresDriver` 实现，M2 可无缝接入新引擎

## 4. 会话与传输状态机

### 远程连接会话状态（`SessionState`，适用于 SSH / SFTP / DB / Redis）

```mermaid
stateDiagram-v2
    [*] --> IDLE
    IDLE --> CONNECTING : 打开会话 / 测试连接
    CONNECTING --> VERIFYING_HOST_KEY : SSH 未知或变更指纹
    VERIFYING_HOST_KEY --> CONNECTING : 用户确认信任
    VERIFYING_HOST_KEY --> DISCONNECTED : 用户拒绝
    CONNECTING --> CONNECTED : 握手与认证成功
    CONNECTING --> ERROR : 认证失败 / 网络超时
    CONNECTED --> RECONNECTING : 心跳超时 / 底层断流
    RECONNECTING --> CONNECTED : 重连成功
    RECONNECTING --> ERROR : 重试耗尽
    CONNECTED --> DISCONNECTED : 用户关闭标签 / 应用退出
    ERROR --> CONNECTING : 用户手动重连
    DISCONNECTED --> [*]
```

### SFTP 传输任务状态（`TransferState`）

| 状态 | 含义 | 允许跃迁 |
|---|---|---|
| `QUEUED` | 已入队等待并发槽位 | → `RUNNING`、`CANCELED` |
| `RUNNING` | 正在分块读写并推送进度 | → `PAUSED`、`COMPLETED`、`FAILED`、`CANCELED` |
| `PAUSED` | 用户手动暂停，保留已写偏移（如支持续传） | → `QUEUED`、`CANCELED` |
| `COMPLETED` | 完整传输且 `.weavow.part` 已原子重命名 | 终态 |
| `FAILED` | 网络/权限/磁盘错误终止（记录 `errorCode`） | → `QUEUED`（用户重试） |
| `CANCELED` | 用户取消，清理临时句柄与未完成分片 | 终态 |
