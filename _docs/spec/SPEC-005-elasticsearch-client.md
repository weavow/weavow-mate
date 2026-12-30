---
spec_id: SPEC-005
title: Elasticsearch 可视化客户端与 REST / DSL 控制台（类 es-client）
last_updated: 2026-12-29
status: implemented
owner: '@team'
---

# SPEC-005：Elasticsearch 可视化客户端与 REST / DSL 控制台（类 es-client）

> 本文档定义 Weavow Mate 新增的 **Elasticsearch 工具模块**（对标 Chrome 高频插件 `es-client`，并融合桌面端原生安全能力）：基于纯 Rust 异步 HTTP/TLS 客户端 `reqwest`（`rustls-no-provider` + `ring`）实现独立引擎 `crates/wa-es`，支持集群概览、索引（Index / Topic）管理、可视化数据浏览（表格/JSON 双视图 + 字段条件查询构建）、REST/DSL 开发者控制台、透明复用 SSH 隧道、macOS Keychain 零明文凭据托管与只读/`PROD` 生产安全护栏。

---

## 一、需求概述

### 1.1 核心功能点（FR）

| FR-ID | 能力域 | 功能详情 |
|---|---|---|
| FR-01 | 连接与隧道 | 支持 HTTP / HTTPS（含 `INSECURE_SKIP_VERIFY` 跳过自签名证书与自定义 CA PEM）、无认证 / Basic Auth / API Key / Bearer Token（凭据仅存 macOS Keychain），并透明复用 `TunnelProvider` 经 SSH 隧道访问内网 ES / OpenSearch 集群 |
| FR-02 | 集群概览（Overview） | 展示集群名、ES 版本、健康状态灯（`green`/`yellow`/`red`）、节点数、分片统计（主分片/活跃/未分配）、文档总量与存储占用，以及节点列表（`_cat/nodes`） |
| FR-03 | 索引管理（Indices） | 基于 `_cat/indices` 展示全部索引健康度、开闭状态、分片/副本数、文档数与体积；默认隐藏 `.` 系统索引（可切换）；支持搜索排序、查看 `_mapping` / `_settings` / `_alias`、新建索引、打开/关闭/刷新索引与删除索引 |
| FR-04 | 数据浏览（Data Browser） | 对标 `es-client` 核心数据浏览体验：按索引自动读取 `_mapping` 字段列表构建可视化多条件查询（`must`/`should`/`must_not` + `match`/`term`/`match_phrase`/`wildcard`/`prefix`/`exists`/`range`）、排序与分页；支持 **表格视图** 与 **JSON 视图** 切换、单行文档详情预览、一键跳转至 JSON 工具阅读及一键带入 REST 控制台 |
| FR-05 | REST / DSL 控制台 | 对标 `es-client` 高级查询与 Kibana DevTools：支持 `GET`/`POST`/`PUT`/`DELETE`/`HEAD`、路径输入与常用模板快捷填入、JSON DSL 编辑（`⌘+Enter` 执行、一键格式化）、响应状态码/耗时/体积展示、结果一键跳转 JSON 工具与本地 SQLite 脱敏执行历史 |
| FR-06 | 安全护栏与只读保护 | 接入 `wa-core::evaluate_es_safety`：只读模式自动阻断除 `_search`/`_msearch`/`_count`/`_analyze`/`_explain`/`_validate` 外的写请求；`PROD` 环境下的 `DELETE`、`_delete_by_query`、`_close`、`_bulk`、`_forcemerge` 与索引/集群 `_settings` 修改强制触发 `SafetyConfirmModal` 一次性令牌二次确认 |

---

## 二、架构与模块变更

| 位置 | 变更类型 | 说明 |
|---|---|---|
| `crates/wa-core` | 扩展 | 新增 `ModuleId::Elasticsearch`、`ConnectionKind::Elasticsearch`（默认端口 9200）、`GroupKind::Elasticsearch`、`EsAuthMethod`、`ElasticsearchOptions`、`WaEs*` 错误码及 `evaluate_es_safety` 规则与单测 |
| `crates/wa-es` | 新增（Level 1） | 纯 Rust 异步引擎（严禁依赖 `tauri`）：`model.rs`、`client.rs`、`lib.rs`（`EsEngineManager`、SSH 隧道复用、`confirmToken` 护栏、`SessionLifecycle` 与单测） |
| `src-tauri` | 扩展 | 新增 `commands/es.rs`（8 个 `es_*` Commands），装配 `es_engine` 至 `AppState` 与退出清理链 |
| `src/` | 扩展 | 新增导航模块（`⌘6`，工具箱顺延为 `⌘7`）、连接弹窗 `ES` 表单、`src/lib/ipc/es.ts` 及 `src/modules/es/`（`EsWorkbench`、`EsOverviewPane`、`EsIndicesPane`、`EsDataBrowserPane`、`EsRestConsolePane`） |

---

## 三、验收标准

- [x] 支持连接 HTTP/HTTPS 与 SSH 隧道穿透的 Elasticsearch / OpenSearch 集群；
- [x] 集群概览、索引列表/Mapping/Settings/增删开闭、数据浏览（可视化条件 + 表格/JSON 视图）与 REST/DSL 控制台及历史记录全链路可用；
- [x] `crates/wa-es` 零 `tauri` 依赖、零 `.unwrap()` / `.expect()`；
- [x] `cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test`（36 项通过）、`pnpm typecheck`、`pnpm test`（14 项通过）、`pnpm build` 与 macOS `.app` 打包全部通过。

## 变更记录

| 日期 | 变更内容 | 作者 |
|---|---|---|
| 2026-12-29 | 初稿，定义类 `es-client` 的 Elasticsearch 可视化客户端与 REST/DSL 控制台技术方案 | @team |
| 2026-12-29 | 完成 `crates/wa-es`、8 个 `es_*` IPC 命令、前端工作台与全量测试/macOS `.app` 打包验收，状态更新为 `implemented` | @team |
