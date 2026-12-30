---
last_updated: 2026-12-29
status: active
owner: '@team'
---

# Tauri IPC 命令与流式契约参考

> 对应 [SPEC-001](../spec/SPEC-001-app-shell-and-modular-foundation.md) 及后续各工具模块 SPEC。前端仅允许通过 `src/lib/ipc/` 封装层调用本表声明的 Commands、Channels 与 Events。

## 通用契约约定

- **序列化风格**：请求/响应 JSON 全部采用 `camelCase`，枚举值采用 `SCREAMING_SNAKE_CASE`。
- **统一错误体（`IpcError`）**：Command 失败时返回：
  ```json
  {
    "code": "WA_...",
    "category": "VALIDATION_ERROR | AUTH_OR_SECRET_ERROR | CONNECTION_ERROR | PROTOCOL_OR_QUERY_ERROR | FS_OR_STORAGE_ERROR | SAFETY_BLOCKED | CANCELED_OR_TIMEOUT | INTERNAL_ERROR",
    "retryable": false,
    "message": "面向用户的脱敏中文说明",
    "details": {}
  }
  ```
- **凭据单向写入红线**：任何查询类 Command **严禁**返回明文密码、私钥口令或 Token，仅返回 `hasSecret: boolean` 与逻辑 `secretRef`。

---

## 1. 应用壳、设置与诊断（`app_*` / `workspace_*`）— M0（SPEC-001）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `app_bootstrap` | `{}` | `BootstrapSnapshot` | 一次性返回应用版本、macOS 信息、用户设置、脱敏连接树与上次工作区布局 |
| `app_settings_get` | `{}` | `AppSettings` | 读取全部全局设置项 |
| `app_settings_update` | `{ patch: Partial<AppSettings> }` | `AppSettings` | 校验并持久化局部设置变更 |
| `app_diagnostics_export` | `{ targetPath: string }` | `{ filePath, sizeBytes }` | 打包脱敏后的应用版本、系统摘要与近期滚动日志，用于故障排查 |
| `app_log_frontend_error` | `{ level, module, message, stack? }` | `{}` | 前端 ErrorBoundary 异常上报至统一 Rust 日志文件 |
| `workspace_layout_save` | `{ layout: WorkspaceLayout }` | `{}` | 持久化当前打开的静态标签、激活模块、侧边栏宽度与分屏布局 |
| `workspace_snippet_list` | `{ module?: ModuleId, query?: string }` | `SavedSnippet[]` | 查询已保存的 SQL / SSH / Redis / JSONPath 常用片段 |
| `workspace_snippet_save` | `{ snippet: SaveSnippetInput }` | `SavedSnippet` | 新增或更新常用片段 |
| `workspace_snippet_delete` | `{ snippetId: string }` | `{}` | 删除指定片段 |

## 2. 连接分组、配置与凭据管理（`connection_*` / `secret_*`）— M0（SPEC-001）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `connection_group_list` | `{ kind?: ConnectionKind }` | `ConnectionGroup[]` | 查询连接分组树 |
| `connection_group_save` | `{ group: SaveGroupInput }` | `ConnectionGroup` | 创建或重命名/移动连接分组 |
| `connection_group_delete` | `{ groupId: string }` | `{}` | 删除分组（子连接移至默认未分组） |
| `connection_list` | `{ kind?: ConnectionKind, groupId?: string, keyword?: string }` | `ConnectionSummary[]` | 查询脱敏连接列表（含 `environmentTag` 与 `hasSecret`） |
| `connection_get` | `{ connectionId: string }` | `ConnectionDetail` | 查询单个连接非敏感配置（不含明文密码） |
| `connection_save` | `{ profile: SaveConnectionInput, secrets?: SecretUpdateMap }` | `ConnectionDetail` | 原子保存元数据到 SQLite，同时将非空 `secrets` 写入 macOS Keychain |
| `connection_delete` | `{ connectionId: string }` | `{}` | 删除 SQLite 元数据并同步清理关联的 macOS Keychain 凭据项 |
| `connection_test` | `{ profile: SaveConnectionInput, secrets?: SecretUpdateMap }` | `ConnectionTestResult` | 测试目标连接连通性与延迟（支持临时凭据或已存 `connectionId` 凭据） |
| `connection_export_sanitized` | `{ targetPath: string, connectionIds?: string[] }` | `{ count, filePath }` | 导出不含任何密码/私钥的脱敏连接配置 JSON |
| `secret_delete` | `{ secretRef: string }` | `{}` | 显式清除指定 Keychain 凭据项 |

## 3. JSON 格式化与阅读工具（`json_*`）— M1a（SPEC-002，已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `json_document_open_text` | `{ content: string, tabId: string }` | `JsonDocumentMeta` | 解析/索引文本 JSON，返回 `documentId`、统计摘要与精准行列语法错误定位 |
| `json_document_open_file` | `{ filePath: string, tabId: string }` | `JsonDocumentMeta` | 校验大小上限后读取并索引本地大 JSON 文件（不把全文直接塞回前端） |
| `json_document_close` | `{ documentId: string }` | `{}` | 释放 Rust 侧文档索引内存 |
| `json_tab_close` | `{ tabId: string }` | `{}` | 关闭 JSON 标签页时自动释放该标签关联的 Rust 文档内存 |
| `json_format` | `{ documentId, mode: "PRETTY" \| "MINIFY" \| "ESCAPE" \| "UNESCAPE", indent?, sortKeys?, lineOffset?, lineLimit? }` | `JsonTextChunk` | 格式化/键排序/压缩/转义（支持按行窗口分页返回大结果） |
| `json_transform_raw` | `{ rawText, mode, indent?, sortKeys? }` | `string` | 对任意原始文本执行转义、去转义或快速格式化 |
| `json_tree_slice` | `{ documentId, expandedPaths, offset, limit }` | `JsonTreeSlice` | 虚拟树视口切片查询（O(可见节点)） |
| `json_expandable_paths` | `{ documentId, maxCount? }` | `string[]` | 获取安全上限内全部可展开容器路径，供一键展开使用 |
| `json_query` | `{ documentId, mode: "TEXT" \| "JSONPATH", expression, limit? }` | `JsonQueryResult` | 关键词全文搜索或 JSONPath 求值，返回匹配节点路径与祖先展开链路 |
| `json_diff` | `{ leftDocumentId?, leftText?, rightDocumentId?, rightText?, ignoreKeyOrder? }` | `JsonDiffSummary` | 结构化 JSON Diff（支持文档 ID 或原始文本任意组合） |

## 4. 高频开发小工具箱（`devtools_*`）— M1a（SPEC-002，已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `devtools_timestamp_convert` | `{ input, timezone?, unit? }` | `TimestampResult` | 秒/毫秒/微秒时间戳与多时区 ISO/本地时间互转 |
| `devtools_codec_transform` | `{ kind: "BASE64" \| "BASE64_URL" \| "URL" \| "UNICODE" \| "HEX", mode: "ENCODE" \| "DECODE", input }` | `CodecResult` | 100% 本地编解码转换与字节统计 |
| `devtools_jwt_inspect` | `{ token, verifySecret? }` | `JwtInspectResult` | 本地解析 Header/Payload/过期状态，可选 HS256/384/512 恒定时间验签 |
| `devtools_regex_test` | `{ pattern, flags?, text, replacement? }` | `RegexTestResult` | 线性时间安全正则测试、命名/序号捕获组提取与替换预览 |
| `devtools_hash_and_id` | `{ mode: "HASH" \| "HMAC" \| "UUID_V4" \| "UUID_V7" \| "ULID", algorithm?, input?, key?, count? }` | `HashOrIdResult` | MD5/SHA1/SHA256/384/512 摘要与 HMAC，以及批量 UUID/ULID 生成 |
| `devtools_text_diff` | `{ left, right, ignoreWhitespace?, ignoreCase? }` | `TextDiffResult` | 通用双栏行级文本 Diff（带旧/新行号与增删统计） |

## 5. SSH 终端与 SFTP 文件管理（`ssh_*` / `sftp_*`）— M1b（SPEC-003，已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `ssh_session_open` | `{ connectionId, cols, rows, oneTimeSecret?, onOutput: Channel<SshOutputChunk> }` | `SshSessionInfo` | 建立 SSH 连接（支持 ProxyJump 与严格 Host Key 校验）并启动 12ms/16KiB 微批 PTY 流 |
| `ssh_host_key_trust` | `{ host, port, algorithm, fingerprintSha256, persist: boolean }` | `{}` | 用户确认首次/变更的 Host Key 指纹（`persist=true` 写入 SQLite `known_hosts`） |
| `ssh_known_hosts_list` / `ssh_known_hosts_delete` | `{}` / `{ id }` | `KnownHostRecord[]` / `{}` | 查询与删除已持久化信任的主机指纹 |
| `ssh_session_write` | `{ sessionId, dataBase64 }` | `{}` | 向远端 PTY 写入用户输入 |
| `ssh_session_resize` | `{ sessionId, cols, rows }` | `{}` | 通知远端 PTY 窗口尺寸变更 |
| `ssh_session_close` | `{ sessionId }` | `{}` | 关闭指定 SSH 会话与关联端口转发 |
| `ssh_forward_start` / `ssh_forward_stop` / `ssh_forward_list` | `{ sessionId, rule }` / `{ forwardId }` / `{ sessionId }` | `PortForwardInfo` / `{}` / `PortForwardInfo[]` | 启停与查看本地回环端口转发规则（仅监听 `127.0.0.1`） |
| `sftp_open` / `sftp_open_from_ssh` / `sftp_close` | `{ connectionId, oneTimeSecret? }` / `{ sshSessionId }` / `{ sftpSessionId }` | `SftpSessionInfo` / `{}` | 打开独立、复用活跃 SSH 连接免二次登录的联动 SFTP 或关闭 SFTP |
| `sftp_list_dir` | `{ sftpSessionId, remotePath }` | `SftpDirListing` | 列出规范化路径下的远端目录项（含权限、大小、修改时间、符号链接目标） |
| `sftp_transfer_start` | `{ sftpSessionId, direction, localPath, remotePath, onProgress: Channel<TransferProgress> }` | `string` (`taskId`) | 启动并发限流分块上传或下载任务（下载写 `.weavow.part` 原子重命名） |
| `sftp_transfer_control` | `{ taskId, action: "PAUSE" \| "RESUME" \| "CANCEL" }` | `{}` | 暂停、继续或取消传输任务 |
| `sftp_fs_mutate` | `{ sftpSessionId, mutation: { op: "MKDIR" \| "RENAME" \| "DELETE" \| "CHMOD", ... } }` | `{}` | 远端文件系统变更操作 |
| `sftp_file_read_text` / `sftp_file_write_text` | `{ sftpSessionId, remotePath, content? }` | `SftpTextFile` / `{}` | 远端小文本文件快捷阅读与保存（≤ 2 MiB 安全上限） |

## 6. 数据库客户端（`db_*`，MySQL / PostgreSQL）— M1c（SPEC-004，已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `db_session_open` / `db_session_close` | `{ connectionId, oneTimeSecret? }` / `{ sessionId }` | `DbSessionInfo` / `{}` | 建立（含可选 SSH 隧道与 TLS）或关闭数据库连接会话 |
| `db_metadata_list` | `{ sessionId, scope: "DATABASES" \| "SCHEMAS" \| "TABLES" \| "COLUMNS" \| "INDEXES" \| "TABLE_DDL", target? }` | `DbMetadataNode[]` | 按需懒加载库/Schema/表/列/索引元数据与建表 DDL |
| `db_query_execute` | `{ sessionId, database?, sql, limit?, timeoutMs?, confirmToken? }` | `DbQueryResult` | 执行 SQL（内置只读与 `PROD` 护栏，返回精确字符串单元格、列类型、耗时与影响行数） |
| `db_query_cancel` | `{ sessionId, queryId }` | `{}` | 取消运行中 SQL（PostgreSQL `CancelToken` / MySQL `KILL QUERY`） |
| `db_result_export` | `{ sessionId, queryId, format: "CSV" \| "JSON" \| "SQL_INSERT", targetPath, tableHint? }` | `DbExportResult` | 将查询结果原子导出至本地文件（`.weavow.part` 后重命名） |
| `db_history_list` | `{ connectionId?, keyword?, limit? }` | `QueryHistoryItem[]` | 查询本地脱敏 SQL 执行历史 |

## 7. Redis 可视化客户端（`redis_*`）— M1c（SPEC-004，已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `redis_session_open` / `redis_session_close` | `{ connectionId, dbIndex?, oneTimeSecret? }` / `{ sessionId }` | `RedisSessionInfo` / `{}` | 连接（含可选 SSH 隧道 / TLS / ACL）或关闭 Redis 会话 |
| `redis_select_db` | `{ sessionId, dbIndex }` | `RedisSessionInfo` | 切换当前会话逻辑库（`db0~db15`）并刷新 `DBSIZE` |
| `redis_scan_keys` | `{ sessionId, pattern?, cursor?, count?, delimiter? }` | `RedisScanPage` | 基于 `SCAN` + Pipeline 渐进扫描 Key 并分组为命名空间树 |
| `redis_key_get` | `{ sessionId, key, cursor?, count? }` | `RedisKeyValue` | 获取 Key 类型、TTL、编码与分页值内容 |
| `redis_key_mutate` | `{ sessionId, key, mutation, confirmToken? }` | `{}` | 新增/修改值、设置 TTL/PERSIST、重命名或删除 Key（含只读与 `PROD` 删除护栏） |
| `redis_command_execute` | `{ sessionId, commandLine, confirmToken? }` | `RedisCommandResult` | 在内置 CLI 中执行原生 Redis 命令（含只读与 `PROD` 高危命令护栏） |

## 8. Elasticsearch 客户端（`es_*`）— SPEC-005（已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `es_session_open` / `es_session_close` | `{ connectionId, oneTimeSecret? }` / `{ sessionId }` | `EsSessionInfo` / `{}` | 连接（含 HTTP/HTTPS、Basic/API Key/Bearer 认证与可选 SSH 隧道）或关闭 ES 会话 |
| `es_cluster_overview` | `{ sessionId }` | `EsClusterOverview` | 并行采集 `/`、`_cluster/health`、`_cluster/stats` 与 `_cat/nodes` 集群概览 |
| `es_indices_list` | `{ sessionId, includeSystem? }` | `EsIndexSummary[]` | 基于 `_cat/indices` + `_cat/aliases` 列出索引健康、状态、分片、文档数与体积 |
| `es_index_detail` | `{ sessionId, index }` | `EsIndexDetail` | 采集索引 `_mapping` / `_settings` / `_alias` 及兼容 ES 6/7/8 的平铺字段元数据 |
| `es_index_action` | `{ sessionId, index, action: "CREATE" \| "OPEN" \| "CLOSE" \| "REFRESH" \| "DELETE", bodyJson?, confirmToken? }` | `EsRestResponse` | 索引新建/打开/关闭/刷新/删除（内置只读与 `PROD` 安全护栏） |
| `es_rest_execute` | `{ sessionId, method, path, bodyJson?, timeoutMs?, confirmToken? }` | `EsRestResponse` | 执行任意 ES REST/DSL 请求，自动通过安全护栏校验并写入本地脱敏历史 |
| `es_history_list` | `{ connectionId?, keyword?, limit? }` | `QueryHistoryItem[]` | 查询本地脱敏 ES REST/DSL 执行历史 |

## 9. Kafka 可视化客户端（`kafka_*`）— SPEC-006（已实现）

| Command | 入参概要 | 返回概要 | 说明 |
|---|---|---|---|
| `kafka_session_open` / `kafka_session_close` | `{ connectionId, oneTimeSecret? }` / `{ sessionId }` | `KafkaSessionInfo` / `{}` | 连接 Kafka 集群（支持 TLS、SASL PLAIN/SCRAM 与透明 SSH 隧道）或关闭会话 |
| `kafka_cluster_overview` | `{ sessionId }` | `KafkaClusterOverview` | 获取 Cluster ID、Controller、Broker 列表与 Topic/分区健康统计 |
| `kafka_topics_list` | `{ sessionId, includeInternal? }` | `KafkaTopicSummary[]` | 列出 Topic 摘要并批量拉取估算消息总量 |
| `kafka_topic_detail` | `{ sessionId, topic }` | `KafkaTopicDetail` | 查询 Topic 分区 Leader/Replicas/ISR/水位与 `DescribeConfigs` 配置项 |
| `kafka_topic_create` / `kafka_topic_delete` | `{ sessionId, input, confirmToken? }` / `{ sessionId, topic, confirmToken? }` | `{}` | 创建或删除 Topic（路由至 Controller，内置只读与 `PROD` 护栏） |
| `kafka_messages_fetch` | `{ sessionId, request }` | `KafkaFetchResult` | 按指定或全部分区拉取消息（支持最新/最早/Offset/时间戳与关键词过滤） |
| `kafka_message_produce` | `{ sessionId, request, confirmToken? }` | `KafkaProduceResult` | 生产消息至目标 Topic（支持分区、Key、Headers，内置只读与 `PROD` 护栏） |
| `kafka_consumer_groups_list` / `kafka_consumer_group_detail` | `{ sessionId }` / `{ sessionId, groupId }` | `KafkaConsumerGroupSummary[]` / `KafkaConsumerGroupDetail` | 聚合全集群消费组列表，以及查询成员分配、已提交位移与各分区实时 Lag |

## 10. 全局 Event 广播清单

| Event 名称 | Payload 概要 | 说明 |
|---|---|---|
| `app:theme-changed` | `{ effectiveTheme: "LIGHT" \| "DARK" }` | macOS 系统深浅色切换通知 |
| `ssh:session-state` | `{ sessionId, state, reason? }` | SSH 连接状态跃迁（含断线提醒） |
| `sftp:transfer-state` | `{ taskId, state, bytesTransferred, totalBytes, errorCode? }` | 全局传输队列状态汇总 |
| `db:session-state` | `{ sessionId, state, reason? }` | 数据库连接池/隧道异常断开通知 |
| `redis:session-state` | `{ sessionId, state, reason? }` | Redis 连接状态变更通知 |
