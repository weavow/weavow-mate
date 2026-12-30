---
spec_id: SPEC-006
title: Kafka 可视化客户端（集群、Topics、消息浏览/生产与消费组 Lag 监控）
last_updated: 2026-12-29
status: implemented
owner: '@team'
---

# SPEC-006：Kafka 可视化客户端（集群、Topics、消息浏览/生产与消费组监控）

> 本文档定义 Weavow Mate 新增的 **Kafka 工具模块**：基于纯 Rust `kafka-protocol`（Apache Kafka 官方二进制协议 Schema 代码生成，零 `librdkafka` / C 编译器依赖）与 `tokio-rustls`（复用 `rustls` + `ring`）构建独立引擎 `crates/wa-kafka`，支持多 Broker 直连或经 `TunnelProvider` 透明穿透 SSH 隧道（含 Broker 广告地址自动本地转发），覆盖集群概览、Topic 管理、消息浏览与 JSON 联动、消息生产、消费组 Lag 监控及 `PROD` 安全护栏。

---

## 一、需求概述

### 1.1 核心功能点（FR）

| FR-ID | 能力域 | 功能详情 |
|---|---|---|
| FR-01 | 连接、认证与 SSH 隧道 | 支持单/多 Bootstrap Brokers（默认端口 `9092`）、`PLAINTEXT` / `TLS`（含跳过自签名证书与自定义 CA PEM）、`SASL/PLAIN` / `SASL/SCRAM-SHA-256` / `SASL/SCRAM-SHA-512`（密码仅存 macOS Keychain），并透明复用 `TunnelProvider` 经 SSH 隧道自动转发 Bootstrap 与集群内各 Broker 地址 |
| FR-02 | 集群概览（Overview） | 基于 `ApiVersions` + `Metadata` 展示 Cluster ID、Controller 节点、Broker 列表（ID/主机/端口/Rack/Controller 标记）、Topic 总数、分区总数、副本不足（Under-Replicated）与离线分区数 |
| FR-03 | Topic 管理（Topics） | 列出全部 Topic（默认隐藏 `__consumer_offsets` 等内部 Topic，可切换），展示分区数、副本因子与消息总量估算（`∑(high - low)`）；右侧查看分区 Leader/Replicas/ISR/Low/High 水位及 `DescribeConfigs` 配置项；支持新建 Topic 与删除 Topic |
| FR-04 | 消息浏览（Messages） | 支持按 Topic 与指定分区或「全部分区」查询消息，起始位点支持「最新 N 条」「最早」「指定 Offset」「指定时间戳」；支持关键词过滤、自动解压（None/Gzip/Snappy/LZ4/Zstd）、表格/JSON 双视图、Headers 与二进制 Base64 预览、自动定时轮询，以及一键跳转「JSON 工具」阅读 |
| FR-05 | 消息发送（Producer） | 支持向指定 Topic（指定分区或按 Key 哈希/轮询分区）发送消息，支持 Key、JSON 格式化 Value（`⌘+Enter` 发送）、自定义多组 Headers，并返回写入分区、Offset 与耗时 |
| FR-06 | 消费组与 Lag 监控（Consumer Groups） | 聚合全集群 `ListGroups` 列表，点击消费组通过 `FindCoordinator` + `DescribeGroups` + `OffsetFetch` + `ListOffsets` 实时展示成员列表、分配主题及各分区 Current Offset / Log End Offset / Lag 与总积压量 |
| FR-07 | 安全护栏与只读保护 | 接入 `wa-core::evaluate_kafka_safety`：只读模式自动阻断创建/删除 Topic 与生产消息；`PROD` 环境下的 Topic 创建/删除与消息生产强制触发 `SafetyConfirmModal` 一次性令牌二次确认 |

---

## 二、架构与模块变更

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-core` | 扩展 | 新增 `ModuleId::Kafka`、`ConnectionKind::Kafka`（默认端口 9092）、`GroupKind::Kafka`、`KafkaSaslMechanism`、`KafkaOptions`、`WaKafka*` 错误码及 `evaluate_kafka_safety` 护栏与单测 |
| `crates/wa-kafka` | 新增（Level 1） | 纯 Rust Kafka 异步引擎（严禁依赖 `tauri`）：`model.rs`、`wire.rs`（TCP/TLS 帧传输、`ApiVersions` 协商、SASL PLAIN/SCRAM）、`client.rs`（多 Broker + SSH 隧道路由与全量 RPC）、`lib.rs`（`KafkaEngineManager`、`SessionLifecycle` 与单测） |
| `src-tauri` | 扩展 | 新增 `commands/kafka.rs`（11 个 `kafka_*` Commands），装配 `kafka_engine` 至 `AppState` 与退出清理链 |
| `src/` | 扩展 | 新增导航模块（`⌘7`，工具箱顺延为 `⌘8`）、连接弹窗 `Kafka` 表单、`src/lib/ipc/kafka.ts` 及 `src/modules/kafka/` 工作台 |

---

## 三、验收标准

- [x] 支持连接 `PLAINTEXT` / `TLS` / `SASL` 与经 SSH 隧道穿透的 Kafka 集群；
- [x] 集群概览、Topic 列表/分区水位/配置/增删、消息多模式浏览与 JSON 联动、消息生产、消费组 Lag 监控全链路可用；
- [x] `crates/wa-kafka` 零 `tauri` 依赖、零 `.unwrap()` / `.expect()`；
- [x] `cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`（41 项通过）、`pnpm typecheck`、`pnpm test`（17 项通过）、`pnpm build` 与 macOS `.app` 打包全部通过。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-29 | 初稿，定义纯 Rust Kafka 可视化客户端技术方案 | @team |
| 2026-12-29 | 完成 `crates/wa-kafka`、11 个 `kafka_*` IPC 命令、前端工作台与全量测试/macOS `.app` 打包验收，状态更新为 `implemented` | @team |
