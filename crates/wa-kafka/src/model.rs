//! `wa-kafka` 跨 IPC 领域 DTO（严格零 `tauri` 依赖）。

use serde::{Deserialize, Serialize};
use wa_core::EnvironmentTag;

/// 活跃 Kafka 会话信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaSessionInfo {
    /// 会话唯一 ID。
    pub session_id: String,
    /// 关联的连接配置 ID。
    pub connection_id: String,
    /// 集群 ID（Kafka `MetadataResponse.cluster_id`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_id: Option<String>,
    /// Controller Broker ID。
    pub controller_id: i32,
    /// 在线 Broker 数量。
    pub broker_count: usize,
    /// Topic 总数（含内部 Topic）。
    pub topic_count: usize,
    /// 展示用脱敏 Bootstrap 地址列表。
    pub bootstrap_display: String,
    /// 是否经 SSH 隧道连接。
    pub via_ssh_tunnel: bool,
    /// 环境标签（`DEV` / `STAGING` / `PROD`）。
    pub environment_tag: EnvironmentTag,
    /// 是否只读模式。
    pub read_only: bool,
}

/// 单个 Kafka Broker 节点元数据。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaBrokerInfo {
    /// Broker 节点 ID。
    pub node_id: i32,
    /// 节点广告主机名或 IP。
    pub host: String,
    /// 节点端口。
    pub port: i32,
    /// 机架标识（若配置）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rack: Option<String>,
    /// 是否为当前集群 Controller。
    pub is_controller: bool,
}

/// Kafka 集群总览统计。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaClusterOverview {
    /// 集群 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cluster_id: Option<String>,
    /// Controller 节点 ID。
    pub controller_id: i32,
    /// Broker 列表。
    pub brokers: Vec<KafkaBrokerInfo>,
    /// 非内部业务 Topic 数量。
    pub topic_count: usize,
    /// 内部 Topic 数量（如 `__consumer_offsets`）。
    pub internal_topic_count: usize,
    /// 全集群分区总数。
    pub total_partitions: usize,
    /// 副本不同步分区数（`ISR < Replicas`）。
    pub under_replicated_partitions: usize,
    /// 离线分区数（`leader < 0`）。
    pub offline_partitions: usize,
    /// 协商支持的 Kafka API 数量。
    pub api_version_count: usize,
}

/// Topic 摘要条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaTopicSummary {
    /// Topic 名称。
    pub name: String,
    /// 是否为 Kafka 内部 Topic。
    pub is_internal: bool,
    /// 分区数量。
    pub partition_count: usize,
    /// 副本因子（取首个分区副本数）。
    pub replication_factor: usize,
    /// 副本不足的分区数。
    pub under_replicated_partitions: usize,
    /// 估算总消息数（`∑ max(0, high - low)`；若未拉取水位则为 None）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_messages: Option<i64>,
}

/// 单个分区详细信息（元数据 + 水位）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaPartitionInfo {
    /// 分区编号。
    pub partition: i32,
    /// Leader Broker ID（`-1` 表示无 Leader）。
    pub leader: i32,
    /// 副本 Broker ID 列表。
    pub replicas: Vec<i32>,
    /// ISR（同步副本）列表。
    pub isr: Vec<i32>,
    /// 离线副本列表。
    pub offline_replicas: Vec<i32>,
    /// 最早可用偏移量（Low Watermark）。
    pub low_watermark: i64,
    /// 最新高水位偏移量（High Watermark）。
    pub high_watermark: i64,
    /// 该分区消息数估算（`max(0, high - low)`）。
    pub message_count: i64,
}

/// Topic 配置项（来自 `DescribeConfigs`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaConfigEntry {
    /// 配置键（如 `retention.ms`、`cleanup.policy`）。
    pub name: String,
    /// 配置值（敏感项自动脱敏）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// 是否为默认值。
    pub is_default: bool,
    /// 是否敏感配置。
    pub is_sensitive: bool,
    /// 是否只读。
    pub is_read_only: bool,
    /// 配置来源描述。
    pub source: String,
}

/// 单个 Topic 详情（分区水位 + 配置项）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaTopicDetail {
    /// Topic 名称。
    pub name: String,
    /// 是否内部 Topic。
    pub is_internal: bool,
    /// 各分区元数据与水位。
    pub partitions: Vec<KafkaPartitionInfo>,
    /// Topic 级别配置项。
    pub configs: Vec<KafkaConfigEntry>,
    /// 全部估算消息总数。
    pub total_messages: i64,
}

/// 创建 Topic 请求参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaCreateTopicInput {
    /// Topic 名称。
    pub name: String,
    /// 分区数（≥ 1）。
    pub num_partitions: i32,
    /// 副本因子（≥ 1）。
    pub replication_factor: i16,
    /// 可选附加配置键值对（如 `retention.ms`）。
    #[serde(default)]
    pub configs: Vec<KafkaMessageHeader>,
}

/// 消息起始拉取模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KafkaStartOffsetMode {
    /// 拉取最新 N 条消息（从 High Watermark 往前倒推）。
    #[default]
    Latest,
    /// 从最早水位（Low Watermark）开始拉取。
    Earliest,
    /// 从指定偏移量开始拉取。
    Offset,
    /// 从指定毫秒时间戳之后开始拉取。
    Timestamp,
}

/// 消息 Header 或键值对条目。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaMessageHeader {
    /// 键名。
    pub key: String,
    /// 值内容（空字符串或缺失表示 null/空值）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// 单条解码后的 Kafka 消息记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaMessageRecord {
    /// 所属 Topic。
    pub topic: String,
    /// 分区编号。
    pub partition: i32,
    /// 消息 Offset。
    pub offset: i64,
    /// 消息时间戳（Unix 毫秒，-1 表示无时间戳）。
    pub timestamp_ms: i64,
    /// 消息 Key（UTF-8 文本；非 UTF-8 自动 Base64 编码并带前缀提示）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// 消息 Value（UTF-8 文本；非 UTF-8 自动 Base64 编码）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// 标记 Value 是否为二进制（Base64 展示）。
    pub value_is_binary: bool,
    /// 原始 Value 字节大小。
    pub value_size_bytes: usize,
    /// 消息 Headers 列表。
    pub headers: Vec<KafkaMessageHeader>,
}

/// 拉取消息请求参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaFetchRequest {
    /// 目标 Topic。
    pub topic: String,
    /// 指定分区；`None` 表示聚合扫描全部分区。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partition: Option<i32>,
    /// 起始位点模式。
    #[serde(default)]
    pub mode: KafkaStartOffsetMode,
    /// `mode == Offset` 时指定的起始 Offset。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<i64>,
    /// `mode == Timestamp` 时指定的 Unix 毫秒时间戳。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp_ms: Option<i64>,
    /// 最大返回消息条数（默认 50，上限 500）。
    #[serde(default = "default_fetch_limit")]
    pub limit: u32,
    /// 可选客户端关键词过滤（匹配 Key / Value / Headers）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

const fn default_fetch_limit() -> u32 {
    50
}

/// 拉取消息结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaFetchResult {
    /// 目标 Topic。
    pub topic: String,
    /// 拉取到的消息列表。
    pub messages: Vec<KafkaMessageRecord>,
    /// 本次扫描的分区数量。
    pub scanned_partitions: usize,
    /// 总耗时（毫秒）。
    pub elapsed_ms: u64,
    /// 是否达到返回上限截断。
    pub truncated: bool,
}

/// 发送消息请求参数。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaProduceRequest {
    /// 目标 Topic。
    pub topic: String,
    /// 可选指定分区；留空时按 Key 哈希或轮询分配分区。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub partition: Option<i32>,
    /// 可选消息 Key。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// 消息正文 Value。
    pub value: String,
    /// 可选自定义 Headers。
    #[serde(default)]
    pub headers: Vec<KafkaMessageHeader>,
}

/// 发送消息回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaProduceResult {
    /// 目标 Topic。
    pub topic: String,
    /// 实际写入的分区编号。
    pub partition: i32,
    /// 分配的消息 Offset。
    pub offset: i64,
    /// 写入时间戳（毫秒）。
    pub timestamp_ms: i64,
    /// 往返耗时（毫秒）。
    pub elapsed_ms: u64,
}

/// 消费组列表摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaConsumerGroupSummary {
    /// 消费组 ID。
    pub group_id: String,
    /// 消费组状态（如 `Stable`、`Empty`、`PreparingRebalance`、`Dead`）。
    pub state: String,
    /// 协议类型（如 `consumer`）。
    pub protocol_type: String,
    /// 所在 Coordinator Broker ID。
    pub coordinator_id: i32,
}

/// 消费组成员信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaConsumerMemberInfo {
    /// 成员 ID。
    pub member_id: String,
    /// 客户端 ID。
    pub client_id: String,
    /// 客户端主机地址。
    pub client_host: String,
    /// 该成员分配到的 Topic 列表（解析自 MemberAssignment）。
    pub assigned_topics: Vec<String>,
}

/// 消费组在单个 Topic 分区上的 Offset 与积压（Lag）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaGroupTopicOffset {
    /// Topic 名称。
    pub topic: String,
    /// 分区编号。
    pub partition: i32,
    /// 消费组已提交 Offset。
    pub current_offset: i64,
    /// 分区最新水位（Log End Offset）。
    pub log_end_offset: i64,
    /// 积压量（`max(0, log_end_offset - current_offset)`）。
    pub lag: i64,
}

/// 消费组完整详情（成员 + 分区 Lag）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaConsumerGroupDetail {
    /// 消费组 ID。
    pub group_id: String,
    /// 状态。
    pub state: String,
    /// 协议类型。
    pub protocol_type: String,
    /// 分配策略（如 `range`、`cooperative-sticky`）。
    pub protocol: String,
    /// Coordinator Broker ID。
    pub coordinator_id: i32,
    /// 当前活跃成员列表。
    pub members: Vec<KafkaConsumerMemberInfo>,
    /// 各 Topic/分区消费位移与积压量。
    pub offsets: Vec<KafkaGroupTopicOffset>,
    /// 总消息积压量（`∑ lag`）。
    pub total_lag: i64,
}
