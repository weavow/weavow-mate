---
spec_id: SPEC-004
title: M1c 数据库客户端（MySQL / PostgreSQL）与 Redis 可视化客户端
last_updated: 2026-12-28
status: implemented
owner: '@team'
---

# SPEC-004：M1c 数据库客户端（MySQL / PostgreSQL）与 Redis 可视化客户端

> 本文档定义 Weavow Mate M1c 里程碑的完整需求与工程技术方案：复用 M1b 已落地的 `wa-core::TunnelProvider` SSH 隧道底座与 M0 的 `PROD` 生产安全护栏，构建纯 Rust 异步 MySQL/MariaDB & PostgreSQL 数据库客户端（`wa-db`）和 Redis 可视化客户端与内置 CLI（`wa-redis`），完成六大核心工具模块首期全量闭环。

---

## 一、需求概述

### 1.1 背景与目标

研发与运维工程师高频需要在本地安全查看开发/预发/生产环境的 MySQL、PostgreSQL 和 Redis 数据，且内网实例通常需要经过跳板机 SSH 隧道穿透访问。M1c 目标是：
- **纯 Rust 零 C 依赖协议栈**：选用 `mysql_async`（`rustls-ring`）、`tokio-postgres` + `tokio-postgres-rustls`（`ring`）与 `redis`（`tokio-rustls-comp`），无系统 OpenSSL / libpq / libmysqlclient 动态库依赖；
- **原生复用 SSH 隧道**：数据库连接与 Redis 连接配置 `sshTunnelConnectionId` 后透明调用 `TunnelProvider::open_tunnel`，会话关闭时自动释放本地回环隧道租约；
- **高精度与大数据不卡顿**：SQL 结果集全部以精确字符串/显式 `NULL` 返回（`BIGINT`/`DECIMAL`/`JSONB` 零精度丢失），前端使用 CodeMirror 6 SQL 编辑器与 `@tanstack/react-virtual` 虚拟表格；Redis 默认使用 `SCAN`/`HSCAN`/`SSCAN`/`ZSCAN` 渐进扫描规避阻塞；
- **默认安全护栏**：严格接入 `wa-core` 的 `evaluate_sql_safety` 与 `evaluate_redis_safety`；只读连接直接拒绝写语句；`PROD` 环境下的 `DROP`/`TRUNCATE`/`ALTER`/无 `WHERE` 的 `DELETE`/`UPDATE` 以及 Redis `FLUSHALL`/`FLUSHDB`/`KEYS`/`CONFIG`/`EVAL`/`SHUTDOWN` 等高危命令强制签发一次性 `confirmToken` 经 `SafetyConfirmModal` 二次确认放行。

### 1.2 核心功能点（FR）

| FR-ID | 模块 | 能力 | 规则与约束 |
|---|---|---|---|
| FR-01 | `database` | MySQL / MariaDB & PostgreSQL 连接与 SSH 隧道 | 支持密码（macOS Keychain / 临时口令）、TLS（Disabled/Required/VerifyFull/InsecureSkipVerify + 自定义 CA PEM）以及经 `TunnelProvider` 穿透访问内网实例 |
| FR-02 | `database` | 懒加载对象元数据树与 DDL 预览 | 支持按需展开库（Databases）、Schema（PG）、表/视图（Tables）、列（Columns）与索引（Indexes），并支持查看建表 DDL 与快捷查询前 100 行 |
| FR-03 | `database` | SQL 编辑器、安全护栏、主动取消与虚拟结果表 | 前端集成 CodeMirror 6（方言高亮、表/列补全、`⌘+Enter` 执行）与 `@tanstack/react-virtual` 虚拟结果网格；支持行上限截断提示、查询超时、`KILL QUERY` / `CancelToken` 主动取消、只读阻断与 `PROD` 二次确认 |
| FR-04 | `database` | 结果集导出与本地脱敏 SQL 历史 | 支持将最近查询结果导出为 CSV / JSON / SQL `INSERT`（`.part` 原子写盘）；每次执行自动写入本地 SQLite `query_history`（经 `redact_sensitive_text` 脱敏）供检索与回填 |
| FR-05 | `redis` | Redis 连接、DB 切换与 `SCAN` 命名空间树 | 支持单机/TLS/ACL 用户名密码与 SSH 隧道穿透，支持逻辑库 `db0~db15` 切换；基于 `SCAN` + Pipeline 批量获取类型与 TTL 构建可折叠命名空间树（默认分隔符 `:` 可配置） |
| FR-06 | `redis` | 多数据结构可视化编辑、TTL 管理与内置 CLI | 支持 String（带 JSON 自动美化与一键跳转 JSON 模块预览）、Hash、List、Set、ZSet 的分页查看与增删改；支持 TTL 修改/持久化、重命名与删除；内置 Redis CLI（命令历史 + `PROD`/只读护栏） |

### 1.3 非功能需求

| 类型 | 要求 |
|---|---|
| 架构解耦 | `crates/wa-db` 与 `crates/wa-redis` 严禁依赖 `tauri` 与 `wa-storage`，仅通过 `wa-core` Trait（`ConnectionLookup`、`SecretStore`、`TunnelProvider`、`QueryHistoryStore`）协作 |
| 精度与性能 | 64-bit `BIGINT` 与高精度 `DECIMAL`/`NUMERIC` 禁止经 JS `Number` 转换；结果表格虚拟化滚动；关闭标签或退出应用时 3s 内释放所有连接池、后台驱动任务与 SSH 隧道租约 |
| 安全与隐私 | 密码仅存 Keychain（`SecretString`），SQL 历史写入前统一经 `Redactor` 脱敏，错误消息严禁回显连接密码 |

---

## 二、技术方案

### 2.1 涉及 Crate、应用壳与前端模块

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-core` | 扩展 | 新增 `QueryHistoryItem`、`RecordQueryHistoryInput` 模型与 `QueryHistoryStore` Trait |
| `crates/wa-storage` | 扩展 | 新增 `history_repo.rs` 实现 `QueryHistoryStore`（复用既有 `query_history` 表，脱敏写入与分页查询） |
| `crates/wa-db` | 实现 | `model.rs`、`tls.rs`、`mysql.rs`、`postgres.rs`、`export.rs`、`lib.rs`（`DbEngineManager` + 安全护栏令牌 + `SessionLifecycle`） |
| `crates/wa-redis` | 实现 | `model.rs`、`parser.rs`（CLI 分词与命名空间树构建）、`client.rs`、`lib.rs`（`RedisEngineManager` + 安全护栏令牌 + `SessionLifecycle`） |
| `src-tauri/src/commands/` | 新增 | `db.rs`（7 个 `db_*` Commands）与 `redis.rs`（7 个 `redis_*` Commands），并在 `state.rs` / `lib.rs` 完成装配注册 |
| `src/lib/ipc/` | 新增 | `db.ts` 与 `redis.ts` 强类型 IPC 封装 |
| `src/modules/database/` | 新增 | `DatabaseWorkbench.tsx`、`MetadataTreePane.tsx`、`SqlCodeEditor.tsx`、`ResultVirtualGrid.tsx` |
| `src/modules/redis/` | 新增 | `RedisWorkbench.tsx`、`KeyNamespaceTree.tsx`、`RedisValueEditor.tsx`、`RedisCliPane.tsx` |

---

## 三、验收标准

### 功能验收

- [x] **FR-01 ~ FR-04（数据库客户端）**：MySQL 与 PostgreSQL 建连/隧道、元数据树与 DDL、CodeMirror SQL 编辑与执行/取消、虚拟结果表、CSV/JSON/SQL 导出、脱敏历史与只读/`PROD` 二次确认护栏完整可用。
- [x] **FR-05 ~ FR-06（Redis 可视化）**：建连/隧道/DB 切换、`SCAN` 命名空间树、5 大数据结构可视化查看编辑、TTL/重命名/删除、JSON 值联动预览与内置 CLI 护栏完整可用。

### 工程验收

- [x] `crates/wa-db` 与 `crates/wa-redis` 严禁依赖 `tauri`，生产代码零 `.unwrap()` / `.expect()`；
- [x] `wa-storage`、`wa-db`、`wa-redis` 单元测试与前端 Vitest 测试全部通过（全仓 Rust 32/32，Vitest 11/11）；
- [x] `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`、`pnpm typecheck`、`pnpm test`、`pnpm build` 与 macOS `.app` 打包（20.81 MiB）全部通过；
- [x] 同步更新 `_docs/prd/PRD.md` 与 `_docs/reference/ipc-commands.md`。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-28 | 初稿，定义 M1c 数据库客户端（MySQL/PostgreSQL）与 Redis 可视化客户端技术方案 | @team |
| 2026-12-28 | 完成 M1c 全部 Rust 协议引擎、14 个 IPC 命令、前端工作台与 macOS `.app` 打包验收，状态更新为 `implemented` | @team |
