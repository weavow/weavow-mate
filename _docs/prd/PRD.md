---
last_updated: 2026-12-29
status: active
owner: '@team'
---

# Weavow Mate 产品与技术基线（PRD）

## 产品定位

**Weavow Mate**（`weavow-mate`）是一款面向软件开发、测试与运维工程师的 **macOS 优先、基于 Rust + Tauri 2 打造的一站式开发者桌面工具集**。

在日常工程工作中，开发者往往需要同时打开浏览器在线 JSON 工具、独立 SSH 客户端、SFTP 工具、数据库 GUI、Redis 客户端以及多个编解码网页，既割裂上下文、占用大量内存，又面临把业务敏感 JSON/JWT/SQL 粘贴到第三方网站的安全风险。Weavow Mate 将这些高频工具整合进单一轻量、本地优先、高安全性的 macOS 原生工作台中，实现“**开箱即用、隐私零外泄、模块互联、大负载不卡顿**”。

## 目标用户与核心价值

- **后端 / 全栈研发工程师**：高频查看接口 JSON、调试 MySQL/PostgreSQL 与 Redis 数据、偶尔连测试/预发服务器看日志与编解码排查。
- **SRE / 运维与基础设施工程师**：多环境 SSH 跳板机管理、SFTP 传文件、生产库只读排查与安全护栏防误操作。
- **核心差异化价值**：
  1. **原生性能与低占用**：Rust 核心引擎 + Tauri 2 原生 WebView，安装包与内存显著优于 Electron 类工具；
  2. **跨工具原生联动**：SSH 会话一键展开同会话 SFTP（免二次登录）；MySQL/PostgreSQL/Redis 透明复用 SSH 隧道穿透内网；
  3. **默认安全**：100% 本地离线计算 + macOS Keychain 零明文凭据 + `PROD` 环境危险操作护栏。

## 首期八大核心模块范围

| 模块 ID | 模块名称 | 核心功能范围 |
|---|---|---|
| `json` | **JSON 格式化与阅读工具** | 格式化/压缩/转义/去转义、语法校验与精准行列错误提示、树形折叠大纲、关键词搜索与 JSONPath 查询、左右双栏结构/文本 Diff、20MB+ 大 JSON 文件虚拟浏览（Rust 增量索引） |
| `ssh` | **SSH 终端管理** | 多标签交互式终端（`xterm.js` + `russh`）、会话分组与搜索、密码/私钥/macOS `ssh-agent` 认证、Host Key 指纹校验、跳板机（ProxyJump）多跳连接、本地/远程端口转发、快捷命令片段与批量输入 |
| `sftp` | **SFTP 文件管理** | 支持独立连接或从活跃 SSH 会话一键联动打开；远程目录树与文件列表、上传/下载任务队列（支持并发限流、暂停/恢复/取消与实时速率进度）、权限/重命名/新建目录、小文本远程快捷查看与编辑 |
| `database` | **数据库客户端（MySQL / PostgreSQL）** | 首期支持 **MySQL / MariaDB** 与 **PostgreSQL**；连接分组与环境标签（`DEV`/`STAGING`/`PROD`）、SSH 隧道穿透、库/表/索引/DDL 元数据树、多标签 SQL 编辑器（高亮/基础补全/格式化/执行历史）、分页虚拟结果表格（精确展示 `BIGINT`/`DECIMAL`/`JSONB`/`NULL`）、查询取消、CSV/JSON/SQL 导出、只读模式与 `PROD` 危险语句护栏 |
| `redis` | **Redis 可视化客户端** | 支持单机/TLS/SSH 隧道（及按需 Sentinel/Cluster）；基于 `SCAN` 的命名空间树浏览、String/Hash/List/Set/ZSet 可视化查看与编辑、TTL 管理与 JSON 值联动预览、内置命令终端、危险命令（`FLUSHALL`/`FLUSHDB`/`KEYS *`）护栏 |
| `elasticsearch` | **Elasticsearch 客户端（类 es-client）** | 支持 HTTP/HTTPS、无认证/Basic/API Key/Bearer Token 与透明 SSH 隧道穿透；集群概览与节点健康、索引管理（`_cat/indices`、`_mapping`/`_settings`/`_alias`、增删开闭刷新）、可视化多条件数据浏览（表格/JSON 双视图与字段联想）、REST/DSL 开发者控制台、本地脱敏执行历史与只读/`PROD` 安全护栏 |
| `kafka` | **Kafka 可视化客户端** | 基于纯 Rust `kafka-protocol`（零 `librdkafka` 依赖）；支持 PLAINTEXT/TLS/SASL（PLAIN、SCRAM-SHA-256/512）与经 SSH 隧道自动转发内网 Broker；集群概览与 Broker 列表、Topics 分区水位/配置与增删、多模式消息浏览与 JSON 工具联动、消息发送、消费组 Lag 实时监控与 `PROD` 安全护栏 |
| `devtools` | **高频开发小工具箱** | 100% 本地离线计算：时间戳 ↔ 日期多时区互转、Base64 / URL / Unicode 编解码、JWT 结构解析与校验、正则表达式实时测试与捕获组高亮、UUID/ULID/随机串与 MD5/SHA-256/HMAC 生成、通用双栏文本 Diff |

## 阶段路线图（Roadmap）

首期完整目标覆盖应用底座与上述六大工具模块，工程落地按可独立验收的递进里程碑推进：

| 阶段 | 范围 | 核心交付物与验收基线 |
|---|---|---|
| **M0 底座与安全基线（当前首期起点）** | 应用壳、多标签工作台、`Cmd+K` 命令面板、本地 SQLite + macOS Keychain、统一 IPC/错误/日志脱敏、macOS 构建骨架 | 对应 [SPEC-001](../spec/SPEC-001-app-shell-and-modular-foundation.md)，跑通 Rust Workspace + Tauri 2 + React 闭环与 macOS `.app` 打包 |
| **M1a 本地纯计算工具** | **JSON 格式化与阅读工具** + **高频开发小工具箱** | 零外部服务器依赖率先交付日常最高频能力，验证 Rust 大文件索引与虚拟树性能 |
| **M1b 远程运维工具** | **SSH 终端管理** + **SFTP 文件管理** + `TunnelProvider` 隧道底座 | 跑通 `russh` 终端微批流式渲染、Host Key 校验、ProxyJump、SSH→SFTP 联动与分块传输队列 |
| **M1c 数据存储客户端** | **数据库客户端（MySQL / PostgreSQL）** + **Redis 可视化客户端** | 复用 M1b 隧道底座，交付 SQL 编辑器、结果集虚拟表、查询取消、Redis 树编辑与 `PROD` 安全护栏 |
| **M2 跨平台与能力增强** | Windows / Linux 打包与系统凭据适配；扩展 SQLite / ClickHouse / MongoDB 驱动；可选加密配置导入导出、多窗口分离与插件扩展机制 | 复用 `DbDriver` / `SecretStore` 既有抽象平滑扩展 |

## 核心边界（做什么 / 不做什么）

- **做**：开发者个人/团队日常本机高频工具集成、本地持久化与 macOS Keychain 托管、SSH 隧道与远程交互、面向单机/中小团队的数据查询与运维辅助。
- **不做（首期非目标）**：
  - 不搭建云端账号体系、团队实时协同编辑或 SaaS 托管后端；
  - 不做重型 BI 报表、数据仓库 ETL、图形化 ER 建模器或替代全功能 IDE（如 IntelliJ/VS Code）；
  - 不内嵌外部在线 API 代理或将用户输入上传至云端 AI/第三方服务；
  - 不在首期开发 Windows / Linux 安装包（代码保持跨平台抽象，打包与体验先聚焦 macOS）。

## 功能文档索引

| fea_id / spec_id | 模块 / 功能名称 | 状态 | 说明 |
|---|---|---|---|
| [SPEC-001](../spec/SPEC-001-app-shell-and-modular-foundation.md) | 应用壳、多标签工作台与本地存储/安全底座 | implemented | M0 底座：Cargo Workspace、Tauri 2 壳、多标签壳、SQLite WAL、macOS Keychain 与统一 IPC/错误/日志契约 |
| [SPEC-002](../spec/SPEC-002-m1a-json-and-devtools.md) | JSON 格式化与大文件阅读工具 + 高频开发小工具箱 | implemented | M1a：Rust 虚拟树索引、JSONPath、结构 Diff、时间戳、编解码、JWT 验签、线性正则、Hash/UUID 与文本 Diff |
| [SPEC-003](../spec/SPEC-003-m1b-ssh-and-sftp.md) | SSH 交互终端、端口转发隧道底座与联动 SFTP 文件管理器 | implemented | M1b：纯 Rust `russh`/`russh-sftp`、`@xterm/xterm`、Host Key TOFU、ProxyJump、`TunnelProvider`、Quick Commands / Batch Input 与分块队列传输 |
| [SPEC-004](../spec/SPEC-004-m1c-database-and-redis.md) | 数据库客户端（MySQL / PostgreSQL）与 Redis 可视化客户端 | implemented | M1c：纯 Rust `mysql_async` / `tokio-postgres` / `redis`、SSH 隧道复用、CodeMirror 6 SQL 编辑器、虚拟结果表、SCAN 命名空间树、5 大数据结构编辑、内置 CLI 与 `PROD` 护栏 |
| [SPEC-005](../spec/SPEC-005-elasticsearch-client.md) | Elasticsearch 可视化客户端与 REST / DSL 控制台（类 es-client） | implemented | 纯 Rust `reqwest`（`rustls` + `ring`）`crates/wa-es`、透明 SSH 隧道复用、集群概览、索引管理、可视化多条件数据浏览（表格/JSON 双视图）、REST/DSL 控制台与 `PROD` 护栏 |
| [SPEC-006](../spec/SPEC-006-kafka-client.md) | Kafka 可视化客户端（集群、Topics、消息浏览/生产与消费组 Lag 监控） | implemented | 纯 Rust `kafka-protocol` + `tokio-rustls` `crates/wa-kafka`、SASL（PLAIN/SCRAM-SHA-256/512）、多 Broker SSH 隧道转发、Topics/消息/生产/消费组 Lag 监控与 `PROD` 护栏 |

## 技术文档索引

- [系统架构概览](../architecture/overview.md)
- [模块边界与依赖规则](../architecture/boundaries.md)
- [核心数据与控制流转图](../architecture/data-flow.md)
- [技术选型说明](../architecture/tech-stack.md)
- [ADR-001：Tauri 2 + 纯 Rust Workspace 与安全隔离架构](../decisions/ADR-001-tauri2-rust-workspace-and-security-boundary.md)
- [IPC 命令与流式契约参考](../reference/ipc-commands.md)
- [本地存储、SQLite Schema 与 Keychain 参考](../reference/local-storage.md)
