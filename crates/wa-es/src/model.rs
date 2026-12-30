//! `wa-es` 跨 IPC 领域 DTO（严格零 `tauri` 依赖）。

use serde::{Deserialize, Serialize};
use wa_core::EnvironmentTag;

/// 已建立的 Elasticsearch / OpenSearch 会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsSessionInfo {
    /// ES 会话 ID。
    pub session_id: String,
    /// 关联连接配置 ID。
    pub connection_id: String,
    /// 连接显示名称。
    pub connection_name: String,
    /// 远端主机地址（脱敏展示）。
    pub host: String,
    /// 远端端口。
    pub port: u16,
    /// 实际访问协议（`http` / `https`）。
    pub scheme: String,
    /// 环境标签（`DEV` / `STAGING` / `PROD`）。
    pub environment_tag: EnvironmentTag,
    /// 是否启用只读保护。
    pub read_only: bool,
    /// 是否经 SSH 隧道连接。
    pub via_ssh_tunnel: bool,
    /// 集群名称。
    pub cluster_name: String,
    /// 服务端版本号。
    pub server_version: String,
    /// Lucene 内核版本。
    pub lucene_version: String,
    /// 发行版标识（如 `elasticsearch` / `opensearch`）。
    pub distribution: String,
}

/// 节点健康与资源占用摘要（来自 `_cat/nodes`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsNodeInfo {
    /// 节点名称。
    pub name: String,
    /// 节点 IP。
    pub ip: String,
    /// 节点角色（如 `cdfhilmrstw`）。
    pub node_role: String,
    /// 是否为主节点（`*`）。
    pub is_master: bool,
    /// 堆内存使用率（%）。
    pub heap_percent: String,
    /// 物理内存使用率（%）。
    pub ram_percent: String,
    /// CPU 占用率（%）。
    pub cpu: String,
    /// 1 分钟负载。
    pub load_1m: String,
}

/// 集群健康概览快照（聚合 `_cluster/health`、`_cluster/stats` 与 `_cat/nodes`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsClusterOverview {
    /// 集群名称。
    pub cluster_name: String,
    /// 健康状态（`green` / `yellow` / `red`）。
    pub status: String,
    /// 总节点数。
    pub number_of_nodes: u64,
    /// 数据节点数。
    pub number_of_data_nodes: u64,
    /// 活跃主分片数。
    pub active_primary_shards: u64,
    /// 活跃总分片数。
    pub active_shards: u64,
    /// 迁移中分片数。
    pub relocating_shards: u64,
    /// 初始化中分片数。
    pub initializing_shards: u64,
    /// 未分配分片数。
    pub unassigned_shards: u64,
    /// 索引总数。
    pub indices_count: u64,
    /// 文档总数。
    pub docs_count: u64,
    /// 磁盘占用总字节数。
    pub store_size_bytes: u64,
    /// 节点列表。
    pub nodes: Vec<EsNodeInfo>,
}

/// 单个索引摘要（来自 `_cat/indices` + `_cat/aliases`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsIndexSummary {
    /// 索引名称。
    pub index: String,
    /// 健康状态（`green` / `yellow` / `red`）。
    pub health: String,
    /// 开闭状态（`open` / `close`）。
    pub status: String,
    /// 索引 UUID。
    pub uuid: String,
    /// 主分片数。
    pub pri: u64,
    /// 副本分片数。
    pub rep: u64,
    /// 文档数量。
    pub docs_count: u64,
    /// 已标记删除文档数。
    pub docs_deleted: u64,
    /// 索引总存储字节数。
    pub store_size_bytes: u64,
    /// 关联别名列表。
    pub aliases: Vec<String>,
    /// 是否为 `.` 开头的系统内部索引。
    pub is_system: bool,
}

/// 从 `_mapping` 提取的字段路径与数据类型（驱动数据浏览条件构建器）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsFieldMeta {
    /// 扁平字段路径（如 `user.name`、`order_id`、`title.keyword`）。
    pub path: String,
    /// ES 字段类型（如 `keyword`、`text`、`long`、`date`、`boolean`）。
    pub field_type: String,
}

/// 单个索引的完整元信息详情（Mapping / Settings / Aliases / 扁平字段表）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsIndexDetail {
    /// 索引名。
    pub index: String,
    /// 格式化后的 `_mapping` JSON。
    pub mapping_json: String,
    /// 格式化后的 `_settings` JSON。
    pub settings_json: String,
    /// 格式化后的 `_alias` JSON。
    pub aliases_json: String,
    /// 提取出的可检索字段清单。
    pub fields: Vec<EsFieldMeta>,
}

/// 索引生命周期快捷操作枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EsIndexAction {
    /// 打开已关闭索引（`POST /{index}/_open`）。
    Open,
    /// 关闭索引（`POST /{index}/_close`）。
    Close,
    /// 刷新索引使新文档可检索（`POST /{index}/_refresh`）。
    Refresh,
    /// 刷盘提交事务日志（`POST /{index}/_flush`）。
    Flush,
    /// 删除整个索引（`DELETE /{index}`）。
    Delete,
}

/// 通用 REST / DSL 请求响应回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EsRestResponse {
    /// HTTP 状态码（如 `200`、`201`、`400`、`404`）。
    pub status: u16,
    /// 状态码是否属于 `2xx`。
    pub ok: bool,
    /// 请求 HTTP 方法。
    pub method: String,
    /// 规范化请求路径。
    pub path: String,
    /// 响应 `Content-Type`。
    pub content_type: String,
    /// 格式化后的响应正文（JSON 自动美化，`_cat` 保留纯文本）。
    pub body: String,
    /// 响应正文是否为合法 JSON。
    pub is_json: bool,
    /// 请求耗时（毫秒）。
    pub duration_ms: u64,
    /// 响应原始字节数。
    pub size_bytes: usize,
}
