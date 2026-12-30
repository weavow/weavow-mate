//! Kafka 集群高级客户端：多 Broker 路由、透明 SSH 隧道转发、Topic/消息/生产/消费组 RPC 封装。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64_STD;
use base64::Engine;
use bytes::{Buf, Bytes, BytesMut};
use kafka_protocol::indexmap::IndexMap;
use kafka_protocol::messages::create_topics_request::{CreatableTopic, CreatableTopicConfig};
use kafka_protocol::messages::delete_topics_request::DeleteTopicState;
use kafka_protocol::messages::describe_configs_request::DescribeConfigsResource;
use kafka_protocol::messages::fetch_request::{FetchPartition, FetchTopic};
use kafka_protocol::messages::list_offsets_request::{ListOffsetsPartition, ListOffsetsTopic};
use kafka_protocol::messages::metadata_request::MetadataRequestTopic;
use kafka_protocol::messages::offset_fetch_request::OffsetFetchRequestGroup;
use kafka_protocol::messages::produce_request::{PartitionProduceData, TopicProduceData};
use kafka_protocol::messages::{
    BrokerId, CreateTopicsRequest, DeleteTopicsRequest, DescribeConfigsRequest,
    DescribeGroupsRequest, FetchRequest, FindCoordinatorRequest, GroupId, ListGroupsRequest,
    ListOffsetsRequest, MetadataRequest, MetadataResponse, OffsetFetchRequest, ProduceRequest,
    TopicName,
};
use kafka_protocol::protocol::StrBytes;
use kafka_protocol::records::{
    Compression, Record, RecordBatchDecoder, RecordBatchEncoder, RecordEncodeOptions,
    TimestampType, NO_PARTITION_LEADER_EPOCH, NO_PRODUCER_EPOCH, NO_PRODUCER_ID, NO_SEQUENCE,
};
use secrecy::SecretString;
use tokio::sync::Mutex as TokioMutex;
use tokio_util::sync::CancellationToken;
use tracing::warn;
use wa_core::{
    now_ms, AppError, AppResult, ErrorCode, KafkaSaslMechanism, TlsMode, TunnelLease,
    TunnelProvider,
};

use crate::model::{
    KafkaBrokerInfo, KafkaClusterOverview, KafkaConfigEntry, KafkaConsumerGroupDetail,
    KafkaConsumerGroupSummary, KafkaConsumerMemberInfo, KafkaCreateTopicInput, KafkaFetchRequest,
    KafkaFetchResult, KafkaGroupTopicOffset, KafkaMessageHeader, KafkaMessageRecord,
    KafkaPartitionInfo, KafkaProduceRequest, KafkaProduceResult, KafkaStartOffsetMode,
    KafkaTopicDetail, KafkaTopicSummary,
};
use crate::wire::{kafka_error_description, BrokerDialConfig, KafkaBrokerConn};

/// Topic 资源类型常量（Kafka `ConfigResource.Type.TOPIC = 2`）。
const RESOURCE_TYPE_TOPIC: i8 = 2;
/// ListOffsets 最早水位哨兵时间戳。
const OFFSET_TIMESTAMP_EARLIEST: i64 = -2;
/// ListOffsets 最新水位哨兵时间戳。
const OFFSET_TIMESTAMP_LATEST: i64 = -1;
/// 单分区单次 Fetch 最大字节（1 MiB）。
const FETCH_PARTITION_MAX_BYTES: i32 = 1024 * 1024;
/// 单次 Fetch 请求总最大字节（4 MiB）。
const FETCH_MAX_BYTES: i32 = 4 * 1024 * 1024;

/// 集群连接基础参数。
#[derive(Clone)]
pub struct KafkaClusterConfig {
    /// Bootstrap 节点列表（`host`, `port`）。
    pub bootstrap_servers: Vec<(String, u16)>,
    /// 可选 SSH 隧道连接 ID。
    pub ssh_tunnel_connection_id: Option<String>,
    /// TLS 模式。
    pub tls_mode: TlsMode,
    /// 可选自定义 CA 证书路径。
    pub ca_cert_path: Option<String>,
    /// SASL 机制。
    pub sasl_mechanism: KafkaSaslMechanism,
    /// SASL 用户名。
    pub username: Option<String>,
    /// SASL 密码。
    pub password: Option<SecretString>,
    /// Client ID。
    pub client_id: String,
    /// 单次 RPC 超时。
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
struct BrokerAddress {
    host: String,
    port: u16,
}

/// 活跃 Kafka 集群客户端（管理 Bootstrap 与多 Broker 连接池及 SSH 隧道租约）。
pub struct KafkaClusterClient {
    config: KafkaClusterConfig,
    tunnel_provider: Option<Arc<dyn TunnelProvider>>,
    cancel_token: CancellationToken,
    /// 已建立的 SSH 本地隧道缓存（key = `(remote_host, remote_port)`）。
    tunnels: TokioMutex<HashMap<(String, u16), TunnelLease>>,
    /// 已发现的 Broker 节点映射（`node_id -> BrokerAddress`）。
    brokers: TokioMutex<HashMap<i32, BrokerAddress>>,
    /// 当前 Controller 节点 ID。
    controller_id: TokioMutex<i32>,
    /// Bootstrap 兜底连接（也用于单 Broker NAT/Docker 回退）。
    bootstrap_conn: Arc<TokioMutex<KafkaBrokerConn>>,
    /// 按 Broker ID 缓存的专用连接。
    broker_conns: TokioMutex<HashMap<i32, Arc<TokioMutex<KafkaBrokerConn>>>>,
    /// 轮询分区计数器。
    rr_counter: AtomicUsize,
}

impl KafkaClusterClient {
    /// 连接至首个可用 Bootstrap Broker 并拉取初始集群元数据。
    pub async fn connect(
        config: KafkaClusterConfig,
        tunnel_provider: Option<Arc<dyn TunnelProvider>>,
        cancel_token: CancellationToken,
    ) -> AppResult<(Self, KafkaClusterOverview)> {
        if config.bootstrap_servers.is_empty() {
            return Err(AppError::validation("Kafka Bootstrap 地址列表不能为空"));
        }

        let mut tunnels = HashMap::new();
        let mut last_err = None;
        let mut initial_conn = None;

        for (host, port) in &config.bootstrap_servers {
            let dial = Self::build_dial_config(
                &config,
                tunnel_provider.as_deref(),
                &cancel_token,
                &mut tunnels,
                host,
                *port,
            )
            .await;

            match dial {
                Ok(dial_cfg) => match KafkaBrokerConn::connect(&dial_cfg).await {
                    Ok(conn) => {
                        initial_conn = Some(conn);
                        break;
                    }
                    Err(err) => last_err = Some(err),
                },
                Err(err) => last_err = Some(err),
            }
        }

        let conn = match initial_conn {
            Some(c) => c,
            None => {
                for (_, lease) in tunnels {
                    lease.close();
                }
                return Err(last_err.unwrap_or_else(|| {
                    AppError::new(
                        ErrorCode::WaNetConnectFailed,
                        "无法连接到任何 Kafka Bootstrap 节点",
                    )
                }));
            }
        };

        let client = Self {
            config,
            tunnel_provider,
            cancel_token,
            tunnels: TokioMutex::new(tunnels),
            brokers: TokioMutex::new(HashMap::new()),
            controller_id: TokioMutex::new(-1),
            bootstrap_conn: Arc::new(TokioMutex::new(conn)),
            broker_conns: TokioMutex::new(HashMap::new()),
            rr_counter: AtomicUsize::new(0),
        };

        let overview = client.cluster_overview().await?;
        Ok((client, overview))
    }

    /// 关闭所有 Broker 连接并释放关联 SSH 隧道。
    pub async fn shutdown(&self) {
        self.cancel_token.cancel();
        self.broker_conns.lock().await.clear();
        let leases: Vec<TunnelLease> = {
            let mut guard = self.tunnels.lock().await;
            guard.drain().map(|(_, v)| v).collect()
        };
        for lease in leases {
            lease.close();
        }
    }

    /// 获取集群总览信息（Broker、Controller、Topic/分区统计）。
    pub async fn cluster_overview(&self) -> AppResult<KafkaClusterOverview> {
        let meta = self.fetch_metadata(None).await?;
        let api_version_count = self.bootstrap_conn.lock().await.api_version_count();
        let controller_id = meta.controller_id.0;

        let mut brokers: Vec<KafkaBrokerInfo> = meta
            .brokers
            .iter()
            .map(|b| KafkaBrokerInfo {
                node_id: b.node_id.0,
                host: b.host.to_string(),
                port: b.port,
                rack: b.rack.as_ref().map(ToString::to_string),
                is_controller: b.node_id.0 == controller_id,
            })
            .collect();
        brokers.sort_by_key(|b| b.node_id);

        let mut topic_count = 0usize;
        let mut internal_topic_count = 0usize;
        let mut total_partitions = 0usize;
        let mut under_replicated_partitions = 0usize;
        let mut offline_partitions = 0usize;

        for topic in &meta.topics {
            if topic.error_code != 0 {
                continue;
            }
            if topic.is_internal {
                internal_topic_count += 1;
            } else {
                topic_count += 1;
            }
            for p in &topic.partitions {
                total_partitions += 1;
                if p.leader_id.0 < 0 {
                    offline_partitions += 1;
                }
                if p.isr_nodes.len() < p.replica_nodes.len() {
                    under_replicated_partitions += 1;
                }
            }
        }

        Ok(KafkaClusterOverview {
            cluster_id: meta.cluster_id.as_ref().map(ToString::to_string),
            controller_id,
            brokers,
            topic_count,
            internal_topic_count,
            total_partitions,
            under_replicated_partitions,
            offline_partitions,
            api_version_count,
        })
    }

    /// 列出全部 Topic 摘要并批量拉取估算消息总量。
    pub async fn list_topics(&self, include_internal: bool) -> AppResult<Vec<KafkaTopicSummary>> {
        let meta = self.fetch_metadata(None).await?;

        let mut leader_partitions: HashMap<i32, Vec<(String, i32)>> = HashMap::new();
        let mut raw_topics = Vec::new();

        for topic in meta.topics {
            if topic.error_code != 0 {
                continue;
            }
            let Some(name) = topic.name.as_ref().map(|t| t.0.to_string()) else {
                continue;
            };
            if !include_internal && (topic.is_internal || name.starts_with("__")) {
                continue;
            }
            let partition_count = topic.partitions.len();
            let replication_factor = topic
                .partitions
                .first()
                .map_or(0, |p| p.replica_nodes.len());
            let under_replicated_partitions = topic
                .partitions
                .iter()
                .filter(|p| p.isr_nodes.len() < p.replica_nodes.len())
                .count();

            for p in &topic.partitions {
                if p.leader_id.0 >= 0 {
                    leader_partitions
                        .entry(p.leader_id.0)
                        .or_default()
                        .push((name.clone(), p.partition_index));
                }
            }

            raw_topics.push(KafkaTopicSummary {
                name,
                is_internal: topic.is_internal,
                partition_count,
                replication_factor,
                under_replicated_partitions,
                total_messages: None,
            });
        }

        // 当 Topic 总数适中时（<= 200）批量计算水位差，提供直观消息量统计。
        if raw_topics.len() <= 200 && !leader_partitions.is_empty() {
            let lows = self
                .batch_list_offsets(&leader_partitions, OFFSET_TIMESTAMP_EARLIEST)
                .await;
            let highs = self
                .batch_list_offsets(&leader_partitions, OFFSET_TIMESTAMP_LATEST)
                .await;

            let mut topic_counts: HashMap<String, i64> = HashMap::new();
            for ((topic, part), high) in highs {
                if high >= 0 {
                    let low = lows
                        .get(&(topic.clone(), part))
                        .copied()
                        .unwrap_or(0)
                        .max(0);
                    let diff = (high - low).max(0);
                    *topic_counts.entry(topic).or_insert(0) += diff;
                }
            }
            for item in &mut raw_topics {
                item.total_messages = topic_counts.get(&item.name).copied();
            }
        }

        raw_topics.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(raw_topics)
    }

    /// 获取单个 Topic 详情（分区 Leader/Replicas/ISR/水位 + Topic 配置项）。
    pub async fn describe_topic(&self, topic_name: &str) -> AppResult<KafkaTopicDetail> {
        let trimmed = topic_name.trim();
        if trimmed.is_empty() {
            return Err(AppError::validation("Topic 名称不能为空"));
        }

        let meta = self.fetch_metadata(Some(vec![trimmed.to_string()])).await?;
        let topic = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().is_some_and(|n| n.0.as_str() == trimmed))
            .ok_or_else(|| AppError::not_found(format!("未找到 Topic：{trimmed}")))?;

        if topic.error_code != 0 {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "查询 Topic {trimmed} 元数据失败：{}",
                    kafka_error_description(topic.error_code)
                ),
            ));
        }

        let mut leader_partitions: HashMap<i32, Vec<(String, i32)>> = HashMap::new();
        for p in &topic.partitions {
            if p.leader_id.0 >= 0 {
                leader_partitions
                    .entry(p.leader_id.0)
                    .or_default()
                    .push((trimmed.to_string(), p.partition_index));
            }
        }

        let lows = self
            .batch_list_offsets(&leader_partitions, OFFSET_TIMESTAMP_EARLIEST)
            .await;
        let highs = self
            .batch_list_offsets(&leader_partitions, OFFSET_TIMESTAMP_LATEST)
            .await;

        let mut partitions: Vec<KafkaPartitionInfo> = topic
            .partitions
            .into_iter()
            .map(|p| {
                let low = lows
                    .get(&(trimmed.to_string(), p.partition_index))
                    .copied()
                    .unwrap_or(0)
                    .max(0);
                let high = highs
                    .get(&(trimmed.to_string(), p.partition_index))
                    .copied()
                    .unwrap_or(0)
                    .max(0);
                KafkaPartitionInfo {
                    partition: p.partition_index,
                    leader: p.leader_id.0,
                    replicas: p.replica_nodes.into_iter().map(|b| b.0).collect(),
                    isr: p.isr_nodes.into_iter().map(|b| b.0).collect(),
                    offline_replicas: p.offline_replicas.into_iter().map(|b| b.0).collect(),
                    low_watermark: low,
                    high_watermark: high,
                    message_count: (high - low).max(0),
                }
            })
            .collect();
        partitions.sort_by_key(|p| p.partition);

        let total_messages: i64 = partitions.iter().map(|p| p.message_count).sum();
        let configs = self
            .describe_topic_configs(trimmed)
            .await
            .unwrap_or_default();

        Ok(KafkaTopicDetail {
            name: trimmed.to_string(),
            is_internal: topic.is_internal,
            partitions,
            configs,
            total_messages,
        })
    }

    /// 创建新 Topic（自动路由至 Controller 节点）。
    pub async fn create_topic(&self, input: &KafkaCreateTopicInput) -> AppResult<()> {
        let name = input.name.trim();
        if name.is_empty() {
            return Err(AppError::validation("Topic 名称不能为空"));
        }
        if input.num_partitions <= 0 || input.num_partitions > 4096 {
            return Err(AppError::validation("分区数必须在 1 ~ 4096 之间"));
        }
        if input.replication_factor <= 0 || input.replication_factor > 32 {
            return Err(AppError::validation("副本因子必须在 1 ~ 32 之间"));
        }

        let mut creatable = CreatableTopic::default();
        creatable.name = TopicName(StrBytes::from_string(name.to_string()));
        creatable.num_partitions = input.num_partitions;
        creatable.replication_factor = input.replication_factor;
        creatable.configs = input
            .configs
            .iter()
            .filter(|c| !c.key.trim().is_empty())
            .map(|c| {
                let mut cfg = CreatableTopicConfig::default();
                cfg.name = StrBytes::from_string(c.key.trim().to_string());
                cfg.value = c.value.clone().map(StrBytes::from_string);
                cfg
            })
            .collect();

        let mut req = CreateTopicsRequest::default();
        req.topics = vec![creatable];
        req.timeout_ms = 10_000;
        req.validate_only = false;

        let conn_arc = self.controller_or_bootstrap_conn().await?;
        let (_, resp) = conn_arc.lock().await.send(req, 2, 5).await?;
        if let Some(res) = resp.topics.first() {
            if res.error_code != 0 {
                let msg = res
                    .error_message
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let desc = if msg.is_empty() {
                    kafka_error_description(res.error_code)
                } else {
                    format!("{} ({msg})", kafka_error_description(res.error_code))
                };
                return Err(AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!("创建 Topic {name} 失败：{desc}"),
                ));
            }
        }
        Ok(())
    }

    /// 删除指定 Topic（自动路由至 Controller 节点）。
    pub async fn delete_topic(&self, topic_name: &str) -> AppResult<()> {
        let name = topic_name.trim();
        if name.is_empty() {
            return Err(AppError::validation("Topic 名称不能为空"));
        }

        let conn_arc = self.controller_or_bootstrap_conn().await?;
        let mut conn = conn_arc.lock().await;
        let use_v6 = conn.negotiate_version(20, 1, 5).is_none();

        let mut req = DeleteTopicsRequest::default();
        req.timeout_ms = 10_000;
        if use_v6 {
            let mut state = DeleteTopicState::default();
            state.name = Some(TopicName(StrBytes::from_string(name.to_string())));
            req.topics = vec![state];
        } else {
            req.topic_names = vec![TopicName(StrBytes::from_string(name.to_string()))];
        }

        let (_, resp) = if use_v6 {
            conn.send(req, 6, 6).await?
        } else {
            conn.send(req, 1, 5).await?
        };

        if let Some(res) = resp.responses.first() {
            if res.error_code != 0 {
                let msg = res
                    .error_message
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .to_string();
                let desc = if msg.is_empty() {
                    kafka_error_description(res.error_code)
                } else {
                    format!("{} ({msg})", kafka_error_description(res.error_code))
                };
                return Err(AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!("删除 Topic {name} 失败：{desc}"),
                ));
            }
        }
        Ok(())
    }

    /// 按分区或全部分区拉取消息，支持最新/最早/指定 Offset/时间戳与关键词过滤。
    pub async fn fetch_messages(&self, req: &KafkaFetchRequest) -> AppResult<KafkaFetchResult> {
        let topic_name = req.topic.trim();
        if topic_name.is_empty() {
            return Err(AppError::validation("请选择要浏览的 Topic"));
        }

        let start = Instant::now();
        let limit = req.limit.clamp(1, 500) as usize;
        let meta = self
            .fetch_metadata(Some(vec![topic_name.to_string()]))
            .await?;

        let topic = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().is_some_and(|n| n.0.as_str() == topic_name))
            .ok_or_else(|| AppError::not_found(format!("未找到 Topic：{topic_name}")))?;

        if topic.error_code != 0 {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "无法获取 Topic {topic_name} 分区元数据：{}",
                    kafka_error_description(topic.error_code)
                ),
            ));
        }

        let mut target_partitions: Vec<(i32, i32)> = topic
            .partitions
            .into_iter()
            .filter(|p| p.leader_id.0 >= 0)
            .filter(|p| {
                req.partition
                    .is_none_or(|wanted| wanted == p.partition_index)
            })
            .map(|p| (p.partition_index, p.leader_id.0))
            .collect();
        target_partitions.sort_by_key(|(part, _)| *part);

        if target_partitions.is_empty() {
            return Ok(KafkaFetchResult {
                topic: topic_name.to_string(),
                messages: Vec::new(),
                scanned_partitions: 0,
                elapsed_ms: start.elapsed().as_millis() as u64,
                truncated: false,
            });
        }

        let mut by_leader: HashMap<i32, Vec<(String, i32)>> = HashMap::new();
        for &(part, leader) in &target_partitions {
            by_leader
                .entry(leader)
                .or_default()
                .push((topic_name.to_string(), part));
        }

        let lows = self
            .batch_list_offsets(&by_leader, OFFSET_TIMESTAMP_EARLIEST)
            .await;
        let highs = self
            .batch_list_offsets(&by_leader, OFFSET_TIMESTAMP_LATEST)
            .await;
        let ts_offsets = if req.mode == KafkaStartOffsetMode::Timestamp {
            let ts = req.timestamp_ms.unwrap_or_else(now_ms);
            self.batch_list_offsets(&by_leader, ts).await
        } else {
            HashMap::new()
        };

        // 为每个分区确定拉取起点 Offset 与截止 High Watermark。
        let mut leader_fetch_plan: HashMap<i32, Vec<(i32, i64, i64)>> = HashMap::new();
        let per_partition_window = if req.keyword.as_deref().is_some_and(|k| !k.trim().is_empty()) {
            (limit as i64).saturating_mul(4).min(1000)
        } else {
            limit as i64
        };

        for &(part, leader) in &target_partitions {
            let key = (topic_name.to_string(), part);
            let low = lows.get(&key).copied().unwrap_or(0).max(0);
            let high = highs.get(&key).copied().unwrap_or(0).max(0);
            if high <= low {
                continue;
            }
            let start_offset = match req.mode {
                KafkaStartOffsetMode::Latest => (high - per_partition_window).max(low),
                KafkaStartOffsetMode::Earliest => low,
                KafkaStartOffsetMode::Offset => req.offset.unwrap_or(low).clamp(low, high),
                KafkaStartOffsetMode::Timestamp => match ts_offsets.get(&key).copied() {
                    Some(off) if off >= 0 => off.clamp(low, high),
                    _ => continue,
                },
            };
            if start_offset >= high {
                continue;
            }
            leader_fetch_plan
                .entry(leader)
                .or_default()
                .push((part, start_offset, high));
        }

        let keyword_lower = req
            .keyword
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_ascii_lowercase);

        let mut all_records = Vec::new();

        for (leader_id, partitions) in leader_fetch_plan {
            let conn_arc = self.broker_conn(leader_id).await?;
            let fetch_parts: Vec<FetchPartition> = partitions
                .iter()
                .map(|&(part, start_offset, _)| {
                    let mut fp = FetchPartition::default();
                    fp.partition = part;
                    fp.current_leader_epoch = -1;
                    fp.fetch_offset = start_offset;
                    fp.last_fetched_epoch = -1;
                    fp.log_start_offset = -1;
                    fp.partition_max_bytes = FETCH_PARTITION_MAX_BYTES;
                    fp
                })
                .collect();

            let mut ft = FetchTopic::default();
            ft.topic = TopicName(StrBytes::from_string(topic_name.to_string()));
            ft.partitions = fetch_parts;

            let mut fetch_req = FetchRequest::default();
            fetch_req.replica_id = BrokerId(-1);
            fetch_req.max_wait_ms = 500;
            fetch_req.min_bytes = 1;
            fetch_req.max_bytes = FETCH_MAX_BYTES;
            fetch_req.isolation_level = 0;
            fetch_req.session_id = 0;
            fetch_req.session_epoch = -1;
            fetch_req.topics = vec![ft];

            let (_, fetch_resp) = conn_arc.lock().await.send(fetch_req, 4, 11).await?;

            let start_map: HashMap<i32, i64> = partitions.iter().map(|&(p, s, _)| (p, s)).collect();

            for topic_resp in fetch_resp.responses {
                for part_resp in topic_resp.partitions {
                    if part_resp.error_code != 0 {
                        warn!(
                            module = "kafka",
                            topic = topic_name,
                            partition = part_resp.partition_index,
                            error = %kafka_error_description(part_resp.error_code),
                            "单分区拉取消息返回非零错误码"
                        );
                        continue;
                    }
                    let min_offset = start_map
                        .get(&part_resp.partition_index)
                        .copied()
                        .unwrap_or(0);
                    let Some(mut raw_records) = part_resp.records else {
                        continue;
                    };
                    if raw_records.is_empty() {
                        continue;
                    }
                    let batches = decode_record_batches_lenient(&mut raw_records);
                    for record in batches {
                        if record.control || record.offset < min_offset {
                            continue;
                        }
                        let msg =
                            convert_protocol_record(topic_name, part_resp.partition_index, record);
                        if let Some(ref kw) = keyword_lower {
                            if !record_matches_keyword(&msg, kw) {
                                continue;
                            }
                        }
                        all_records.push(msg);
                    }
                }
            }
        }

        match req.mode {
            KafkaStartOffsetMode::Latest => {
                // 最新模式按时间戳降序、Offset 降序展示，便于第一时间看到最新消息。
                all_records.sort_by(|a, b| {
                    b.timestamp_ms
                        .cmp(&a.timestamp_ms)
                        .then_with(|| b.offset.cmp(&a.offset))
                        .then_with(|| a.partition.cmp(&b.partition))
                });
            }
            KafkaStartOffsetMode::Earliest
            | KafkaStartOffsetMode::Offset
            | KafkaStartOffsetMode::Timestamp => {
                all_records.sort_by(|a, b| {
                    a.timestamp_ms
                        .cmp(&b.timestamp_ms)
                        .then_with(|| a.offset.cmp(&b.offset))
                        .then_with(|| a.partition.cmp(&b.partition))
                });
            }
        }

        let truncated = all_records.len() > limit;
        if truncated {
            all_records.truncate(limit);
        }

        Ok(KafkaFetchResult {
            topic: topic_name.to_string(),
            messages: all_records,
            scanned_partitions: target_partitions.len(),
            elapsed_ms: start.elapsed().as_millis() as u64,
            truncated,
        })
    }

    /// 向指定 Topic 生产一条消息（支持显式分区、Key 哈希分区或轮询分区，以及自定义 Headers）。
    pub async fn produce_message(
        &self,
        req: &KafkaProduceRequest,
    ) -> AppResult<KafkaProduceResult> {
        let topic_name = req.topic.trim();
        if topic_name.is_empty() {
            return Err(AppError::validation("请选择目标 Topic"));
        }

        let start = Instant::now();
        let meta = self
            .fetch_metadata(Some(vec![topic_name.to_string()]))
            .await?;
        let topic = meta
            .topics
            .into_iter()
            .find(|t| t.name.as_ref().is_some_and(|n| n.0.as_str() == topic_name))
            .ok_or_else(|| AppError::not_found(format!("未找到 Topic：{topic_name}")))?;

        if topic.error_code != 0 {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "无法获取 Topic {topic_name} 分区元数据：{}",
                    kafka_error_description(topic.error_code)
                ),
            ));
        }

        let mut valid_parts: Vec<(i32, i32)> = topic
            .partitions
            .into_iter()
            .filter(|p| p.leader_id.0 >= 0)
            .map(|p| (p.partition_index, p.leader_id.0))
            .collect();
        valid_parts.sort_by_key(|(idx, _)| *idx);

        if valid_parts.is_empty() {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!("Topic {topic_name} 当前无可用在线分区 Leader"),
            ));
        }

        let (target_partition, leader_id) = if let Some(explicit) = req.partition {
            valid_parts
                .iter()
                .copied()
                .find(|(idx, _)| *idx == explicit)
                .ok_or_else(|| {
                    AppError::validation(format!("Topic {topic_name} 不存在可用分区 #{explicit}"))
                })?
        } else if let Some(key) = req.key.as_deref().filter(|k| !k.is_empty()) {
            let slot = fnv1a_hash(key.as_bytes()) % valid_parts.len();
            valid_parts[slot]
        } else {
            let slot = self.rr_counter.fetch_add(1, Ordering::Relaxed) % valid_parts.len();
            valid_parts[slot]
        };

        let timestamp = now_ms();
        let encoded_batch =
            encode_single_record_batch(req.key.as_deref(), &req.value, &req.headers, timestamp)?;

        let mut part_data = PartitionProduceData::default();
        part_data.index = target_partition;
        part_data.records = Some(encoded_batch);

        let mut topic_data = TopicProduceData::default();
        topic_data.name = TopicName(StrBytes::from_string(topic_name.to_string()));
        topic_data.partition_data = vec![part_data];

        let mut produce_req = ProduceRequest::default();
        produce_req.acks = -1;
        produce_req.timeout_ms = 10_000;
        produce_req.topic_data = vec![topic_data];

        let conn_arc = self.broker_conn(leader_id).await?;
        let (_, resp) = conn_arc.lock().await.send(produce_req, 3, 8).await?;

        let part_resp = resp
            .responses
            .into_iter()
            .flat_map(|t| t.partition_responses)
            .find(|p| p.index == target_partition)
            .ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    "Kafka Broker 未返回目标分区的写入回执",
                )
            })?;

        if part_resp.error_code != 0 {
            let detail = part_resp
                .error_message
                .as_deref()
                .map(|m| format!("{} ({m})", kafka_error_description(part_resp.error_code)))
                .unwrap_or_else(|| kafka_error_description(part_resp.error_code));
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!("发送消息至 {topic_name}[{target_partition}] 失败：{detail}"),
            ));
        }

        let effective_ts = if part_resp.log_append_time_ms > 0 {
            part_resp.log_append_time_ms
        } else {
            timestamp
        };

        Ok(KafkaProduceResult {
            topic: topic_name.to_string(),
            partition: target_partition,
            offset: part_resp.base_offset,
            timestamp_ms: effective_ts,
            elapsed_ms: start.elapsed().as_millis() as u64,
        })
    }

    /// 聚合全集群全部 Broker 的消费组列表。
    pub async fn list_consumer_groups(&self) -> AppResult<Vec<KafkaConsumerGroupSummary>> {
        let meta = self.fetch_metadata(None).await?;
        let broker_ids: Vec<i32> = meta.brokers.iter().map(|b| b.node_id.0).collect();

        let mut dedup: BTreeMap<String, KafkaConsumerGroupSummary> = BTreeMap::new();
        for node_id in broker_ids {
            let Ok(conn_arc) = self.broker_conn(node_id).await else {
                continue;
            };
            let req = ListGroupsRequest::default();
            let res = conn_arc.lock().await.send(req, 0, 4).await;
            if let Ok((_, resp)) = res {
                if resp.error_code != 0 {
                    continue;
                }
                for group in resp.groups {
                    let group_id = group.group_id.0.to_string();
                    let state = if group.group_state.is_empty() {
                        "Unknown".to_string()
                    } else {
                        group.group_state.to_string()
                    };
                    dedup.insert(
                        group_id.clone(),
                        KafkaConsumerGroupSummary {
                            group_id,
                            state,
                            protocol_type: group.protocol_type.to_string(),
                            coordinator_id: node_id,
                        },
                    );
                }
            }
        }

        Ok(dedup.into_values().collect())
    }

    /// 查询单个消费组的活跃成员、消费位移（OffsetFetch）与各分区实时积压量（Lag）。
    pub async fn describe_consumer_group(
        &self,
        group_id: &str,
    ) -> AppResult<KafkaConsumerGroupDetail> {
        let gid = group_id.trim();
        if gid.is_empty() {
            return Err(AppError::validation("消费组 ID 不能为空"));
        }

        let coordinator_id = self.find_group_coordinator(gid).await?;
        let coord_conn = self.broker_conn(coordinator_id).await?;

        // 1. DescribeGroups
        let mut desc_req = DescribeGroupsRequest::default();
        desc_req.groups = vec![GroupId(StrBytes::from_string(gid.to_string()))];
        let (_, desc_resp) = coord_conn.lock().await.send(desc_req, 0, 5).await?;
        let described = desc_resp
            .groups
            .into_iter()
            .next()
            .ok_or_else(|| AppError::not_found(format!("未找到消费组：{gid}")))?;
        if described.error_code != 0 {
            return Err(AppError::new(
                ErrorCode::WaKafkaProtocolError,
                format!(
                    "查询消费组 {gid} 详情失败：{}",
                    kafka_error_description(described.error_code)
                ),
            ));
        }

        let members: Vec<KafkaConsumerMemberInfo> = described
            .members
            .into_iter()
            .map(|m| KafkaConsumerMemberInfo {
                member_id: m.member_id.to_string(),
                client_id: m.client_id.to_string(),
                client_host: m.client_host.to_string(),
                assigned_topics: parse_member_assignment_topics(&m.member_assignment),
            })
            .collect();

        // 2. OffsetFetch（优先 v2..=7 `topics: None` 获取全部已提交分区；仅支持 v8+ 时走 `groups` 字段）
        let committed_entries = {
            let mut conn = coord_conn.lock().await;
            let use_v8 = conn.negotiate_version(9, 2, 7).is_none();
            let mut of_req = OffsetFetchRequest::default();
            if use_v8 {
                let mut grp = OffsetFetchRequestGroup::default();
                grp.group_id = GroupId(StrBytes::from_string(gid.to_string()));
                grp.topics = None;
                of_req.groups = vec![grp];
            } else {
                of_req.group_id = GroupId(StrBytes::from_string(gid.to_string()));
                of_req.topics = None;
            }

            let (_, of_resp) = if use_v8 {
                conn.send(of_req, 8, 9).await?
            } else {
                conn.send(of_req, 2, 7).await?
            };

            let mut entries: Vec<(String, i32, i64)> = Vec::new();
            if use_v8 {
                for g in of_resp.groups {
                    for t in g.topics {
                        let tname = t.name.0.to_string();
                        for p in t.partitions {
                            if p.error_code == 0 {
                                entries.push((
                                    tname.clone(),
                                    p.partition_index,
                                    p.committed_offset,
                                ));
                            }
                        }
                    }
                }
            } else {
                for t in of_resp.topics {
                    let tname = t.name.0.to_string();
                    for p in t.partitions {
                        if p.error_code == 0 {
                            entries.push((tname.clone(), p.partition_index, p.committed_offset));
                        }
                    }
                }
            }
            entries
        };

        // 3. 依据关联 Topic 的 Metadata + ListOffsets(Latest) 计算各分区 Log End Offset 与 Lag。
        let unique_topics: Vec<String> = committed_entries
            .iter()
            .map(|(t, _, _)| t.clone())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();

        let highs = if !unique_topics.is_empty() {
            if let Ok(meta) = self.fetch_metadata(Some(unique_topics)).await {
                let mut by_leader: HashMap<i32, Vec<(String, i32)>> = HashMap::new();
                for t in meta.topics {
                    if let Some(name) = t.name.as_ref().map(|n| n.0.to_string()) {
                        for p in t.partitions {
                            if p.leader_id.0 >= 0 {
                                by_leader
                                    .entry(p.leader_id.0)
                                    .or_default()
                                    .push((name.clone(), p.partition_index));
                            }
                        }
                    }
                }
                self.batch_list_offsets(&by_leader, OFFSET_TIMESTAMP_LATEST)
                    .await
            } else {
                HashMap::new()
            }
        } else {
            HashMap::new()
        };

        let mut offsets: Vec<KafkaGroupTopicOffset> = committed_entries
            .into_iter()
            .map(|(topic, partition, current_offset)| {
                let end_offset = highs
                    .get(&(topic.clone(), partition))
                    .copied()
                    .unwrap_or(current_offset)
                    .max(0);
                let lag = if current_offset < 0 {
                    end_offset
                } else {
                    (end_offset - current_offset).max(0)
                };
                KafkaGroupTopicOffset {
                    topic,
                    partition,
                    current_offset,
                    log_end_offset: end_offset,
                    lag,
                }
            })
            .collect();
        offsets.sort_by(|a, b| {
            a.topic
                .cmp(&b.topic)
                .then_with(|| a.partition.cmp(&b.partition))
        });

        let total_lag: i64 = offsets.iter().map(|o| o.lag).sum();

        Ok(KafkaConsumerGroupDetail {
            group_id: described.group_id.0.to_string(),
            state: described.group_state.to_string(),
            protocol_type: described.protocol_type.to_string(),
            protocol: described.protocol_data.to_string(),
            coordinator_id,
            members,
            offsets,
            total_lag,
        })
    }

    async fn find_group_coordinator(&self, group_id: &str) -> AppResult<i32> {
        let mut conn = self.bootstrap_conn.lock().await;
        let use_v4 = conn.negotiate_version(10, 0, 3).is_none();
        let mut req = FindCoordinatorRequest::default();
        req.key_type = 0; // GROUP
        if use_v4 {
            req.coordinator_keys = vec![StrBytes::from_string(group_id.to_string())];
            let (_, resp) = conn.send(req, 4, 6).await?;
            let coord = resp.coordinators.into_iter().next().ok_or_else(|| {
                AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    "未返回消费组 Coordinator 节点",
                )
            })?;
            if coord.error_code != 0 {
                return Err(AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!(
                        "定位消费组 Coordinator 失败：{}",
                        kafka_error_description(coord.error_code)
                    ),
                ));
            }
            Ok(coord.node_id.0)
        } else {
            req.key = StrBytes::from_string(group_id.to_string());
            let (_, resp) = conn.send(req, 0, 3).await?;
            if resp.error_code != 0 {
                return Err(AppError::new(
                    ErrorCode::WaKafkaProtocolError,
                    format!(
                        "定位消费组 Coordinator 失败：{}",
                        kafka_error_description(resp.error_code)
                    ),
                ));
            }
            Ok(resp.node_id.0)
        }
    }

    async fn describe_topic_configs(&self, topic: &str) -> AppResult<Vec<KafkaConfigEntry>> {
        let mut resource = DescribeConfigsResource::default();
        resource.resource_type = RESOURCE_TYPE_TOPIC;
        resource.resource_name = StrBytes::from_string(topic.to_string());
        resource.configuration_keys = None;

        let mut req = DescribeConfigsRequest::default();
        req.resources = vec![resource];
        req.include_synonyms = false;
        req.include_documentation = false;

        let conn_arc = self.controller_or_bootstrap_conn().await?;
        let (_, resp) = conn_arc.lock().await.send(req, 1, 4).await?;
        let Some(result) = resp.results.into_iter().next() else {
            return Ok(Vec::new());
        };
        if result.error_code != 0 {
            return Ok(Vec::new());
        }

        let mut entries: Vec<KafkaConfigEntry> = result
            .configs
            .into_iter()
            .map(|c| {
                let is_default = c.config_source == 5;
                let value = if c.is_sensitive {
                    Some("***".to_string())
                } else {
                    c.value.map(|v| v.to_string())
                };
                KafkaConfigEntry {
                    name: c.name.to_string(),
                    value,
                    is_default,
                    is_sensitive: c.is_sensitive,
                    is_read_only: c.read_only,
                    source: config_source_label(c.config_source).to_string(),
                }
            })
            .collect();
        entries.sort_by(|a, b| {
            a.is_default
                .cmp(&b.is_default)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(entries)
    }

    async fn fetch_metadata(&self, topics: Option<Vec<String>>) -> AppResult<MetadataResponse> {
        let mut req = MetadataRequest::default();
        req.allow_auto_topic_creation = false;
        req.topics = topics.map(|list| {
            list.into_iter()
                .map(|name| {
                    let mut t = MetadataRequestTopic::default();
                    t.name = Some(TopicName(StrBytes::from_string(name)));
                    t
                })
                .collect()
        });

        let (_, resp) = self.bootstrap_conn.lock().await.send(req, 1, 9).await?;

        // 刷新本地 Broker 地址表与 Controller ID。
        let mut brokers = self.brokers.lock().await;
        for b in &resp.brokers {
            if let Ok(port) = u16::try_from(b.port) {
                brokers.insert(
                    b.node_id.0,
                    BrokerAddress {
                        host: b.host.to_string(),
                        port,
                    },
                );
            }
        }
        *self.controller_id.lock().await = resp.controller_id.0;
        Ok(resp)
    }

    async fn batch_list_offsets(
        &self,
        by_leader: &HashMap<i32, Vec<(String, i32)>>,
        timestamp: i64,
    ) -> HashMap<(String, i32), i64> {
        let mut offsets = HashMap::new();
        for (&leader_id, items) in by_leader {
            let Ok(conn_arc) = self.broker_conn(leader_id).await else {
                continue;
            };
            let mut per_topic: HashMap<String, Vec<ListOffsetsPartition>> = HashMap::new();
            for (topic, part) in items {
                let mut lp = ListOffsetsPartition::default();
                lp.partition_index = *part;
                lp.current_leader_epoch = -1;
                lp.timestamp = timestamp;
                per_topic.entry(topic.clone()).or_default().push(lp);
            }

            let mut req = ListOffsetsRequest::default();
            req.replica_id = BrokerId(-1);
            req.isolation_level = 0;
            req.topics = per_topic
                .into_iter()
                .map(|(topic, partitions)| {
                    let mut lt = ListOffsetsTopic::default();
                    lt.name = TopicName(StrBytes::from_string(topic));
                    lt.partitions = partitions;
                    lt
                })
                .collect();

            let send_res = {
                let mut conn = conn_arc.lock().await;
                conn.send(req, 1, 5).await
            };
            if let Ok((_, resp)) = send_res {
                for t in resp.topics {
                    let tname = t.name.0.to_string();
                    for p in t.partitions {
                        if p.error_code == 0 {
                            offsets.insert((tname.clone(), p.partition_index), p.offset);
                        }
                    }
                }
            }
        }
        offsets
    }

    async fn controller_or_bootstrap_conn(&self) -> AppResult<Arc<TokioMutex<KafkaBrokerConn>>> {
        let ctrl_id = *self.controller_id.lock().await;
        if ctrl_id >= 0 {
            if let Ok(conn) = self.broker_conn(ctrl_id).await {
                return Ok(conn);
            }
        }
        Ok(self.bootstrap_conn.clone())
    }

    async fn broker_conn(&self, node_id: i32) -> AppResult<Arc<TokioMutex<KafkaBrokerConn>>> {
        if let Some(existing) = self.broker_conns.lock().await.get(&node_id).cloned() {
            return Ok(existing);
        }

        let (broker_addr, broker_count) = {
            let guard = self.brokers.lock().await;
            (guard.get(&node_id).cloned(), guard.len())
        };

        let Some(addr) = broker_addr else {
            return Ok(self.bootstrap_conn.clone());
        };

        // 如果目标 Broker 地址恰好与首个 Bootstrap 地址一致，直接复用 Bootstrap 连接（减少一次连接与隧道）。
        if self
            .config
            .bootstrap_servers
            .first()
            .is_some_and(|(h, p)| h == &addr.host && *p == addr.port)
        {
            return Ok(self.bootstrap_conn.clone());
        }

        let mut tunnels = self.tunnels.lock().await;
        let dial_result = Self::build_dial_config(
            &self.config,
            self.tunnel_provider.as_deref(),
            &self.cancel_token,
            &mut tunnels,
            &addr.host,
            addr.port,
        )
        .await;
        drop(tunnels);

        match dial_result {
            Ok(dial_cfg) => match KafkaBrokerConn::connect(&dial_cfg).await {
                Ok(conn) => {
                    let arc = Arc::new(TokioMutex::new(conn));
                    self.broker_conns.lock().await.insert(node_id, arc.clone());
                    Ok(arc)
                }
                Err(err) => {
                    // 单 Broker Docker / NAT 环境下 advertised.listeners 常指向容器内主机名，优雅回退至 Bootstrap。
                    if broker_count <= 1 {
                        warn!(
                            module = "kafka",
                            node_id,
                            advertised = %format!("{}:{}", addr.host, addr.port),
                            "直连单节点广告地址失败，自动回退复用 Bootstrap 连接"
                        );
                        Ok(self.bootstrap_conn.clone())
                    } else {
                        Err(err)
                    }
                }
            },
            Err(err) => {
                if broker_count <= 1 {
                    Ok(self.bootstrap_conn.clone())
                } else {
                    Err(err)
                }
            }
        }
    }

    async fn build_dial_config(
        config: &KafkaClusterConfig,
        tunnel_provider: Option<&dyn TunnelProvider>,
        cancel_token: &CancellationToken,
        tunnels: &mut HashMap<(String, u16), TunnelLease>,
        target_host: &str,
        target_port: u16,
    ) -> AppResult<BrokerDialConfig> {
        let (connect_host, connect_port) = if let Some(ssh_id) = &config.ssh_tunnel_connection_id {
            let tp = tunnel_provider.ok_or_else(|| {
                AppError::new(ErrorCode::WaSshTunnelFailed, "SSH 隧道管理器未初始化")
            })?;
            let key = (target_host.to_string(), target_port);
            if let Some(existing) = tunnels.get(&key) {
                (
                    existing.local_addr.ip().to_string(),
                    existing.local_addr.port(),
                )
            } else {
                let lease = tp
                    .open_tunnel(ssh_id, target_host, target_port, cancel_token.child_token())
                    .await?;
                let pair = (lease.local_addr.ip().to_string(), lease.local_addr.port());
                tunnels.insert(key, lease);
                pair
            }
        } else {
            (target_host.to_string(), target_port)
        };

        Ok(BrokerDialConfig {
            connect_host,
            connect_port,
            sni_host: target_host.to_string(),
            tls_mode: config.tls_mode,
            ca_cert_path: config.ca_cert_path.clone(),
            sasl_mechanism: config.sasl_mechanism,
            username: config.username.clone(),
            password: config.password.clone(),
            client_id: config.client_id.clone(),
            timeout: config.timeout,
        })
    }
}

/// 宽容解码 Fetch 返回的 RecordBatch 字节流：末尾因 `max_bytes` 截断的不完整批次自动忽略。
pub(crate) fn decode_record_batches_lenient(buf: &mut Bytes) -> Vec<Record> {
    let mut records = Vec::new();
    while buf.has_remaining() {
        match RecordBatchDecoder::decode(buf) {
            Ok(set) => records.extend(set.records),
            Err(_) => break,
        }
    }
    records
}

/// 将单条消息编码为 Kafka v2 RecordBatch 字节。
pub(crate) fn encode_single_record_batch(
    key: Option<&str>,
    value: &str,
    headers: &[KafkaMessageHeader],
    timestamp_ms: i64,
) -> AppResult<Bytes> {
    let mut header_map = IndexMap::new();
    for h in headers {
        if !h.key.trim().is_empty() {
            header_map.insert(
                StrBytes::from_string(h.key.clone()),
                h.value
                    .as_ref()
                    .map(|v| Bytes::from(v.clone().into_bytes())),
            );
        }
    }

    let record = Record {
        transactional: false,
        control: false,
        delete_horizon: false,
        partition_leader_epoch: NO_PARTITION_LEADER_EPOCH,
        producer_id: NO_PRODUCER_ID,
        producer_epoch: NO_PRODUCER_EPOCH,
        timestamp_type: TimestampType::Creation,
        offset: 0,
        sequence: NO_SEQUENCE,
        timestamp: timestamp_ms,
        key: key.map(|k| Bytes::from(k.as_bytes().to_vec())),
        value: Some(Bytes::from(value.as_bytes().to_vec())),
        headers: header_map,
    };

    let mut out = BytesMut::new();
    RecordBatchEncoder::encode(
        &mut out,
        std::iter::once(&record),
        &RecordEncodeOptions {
            version: 2,
            compression: Compression::None,
        },
    )
    .map_err(|err| {
        AppError::new(
            ErrorCode::WaKafkaProtocolError,
            format!("编码 Kafka RecordBatch 失败：{err}"),
        )
    })?;
    Ok(out.freeze())
}

fn convert_protocol_record(topic: &str, partition: i32, record: Record) -> KafkaMessageRecord {
    let key = record.key.map(|b| decode_text_or_base64(&b).0);
    let (value, value_is_binary, value_size_bytes) = match record.value {
        Some(bytes) => {
            let size = bytes.len();
            let (text, is_bin) = decode_text_or_base64(&bytes);
            (Some(text), is_bin, size)
        }
        None => (None, false, 0),
    };
    let headers = record
        .headers
        .into_iter()
        .map(|(k, v)| KafkaMessageHeader {
            key: k.to_string(),
            value: v.map(|b| decode_text_or_base64(&b).0),
        })
        .collect();

    KafkaMessageRecord {
        topic: topic.to_string(),
        partition,
        offset: record.offset,
        timestamp_ms: record.timestamp,
        key,
        value,
        value_is_binary,
        value_size_bytes,
        headers,
    }
}

fn decode_text_or_base64(bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) => (s.to_string(), false),
        Err(_) => (BASE64_STD.encode(bytes), true),
    }
}

fn record_matches_keyword(record: &KafkaMessageRecord, keyword_lower: &str) -> bool {
    if record
        .key
        .as_deref()
        .is_some_and(|k| k.to_ascii_lowercase().contains(keyword_lower))
    {
        return true;
    }
    if record
        .value
        .as_deref()
        .is_some_and(|v| v.to_ascii_lowercase().contains(keyword_lower))
    {
        return true;
    }
    record.headers.iter().any(|h| {
        h.key.to_ascii_lowercase().contains(keyword_lower)
            || h.value
                .as_deref()
                .is_some_and(|v| v.to_ascii_lowercase().contains(keyword_lower))
    })
}

/// 解析 Kafka Consumer Protocol `MemberAssignment` 二进制块中的已分配 Topic 列表。
pub(crate) fn parse_member_assignment_topics(raw: &Bytes) -> Vec<String> {
    let mut slice = raw.as_ref();
    // 最小布局：version(i16) + topic_count(i32)
    if slice.len() < 6 {
        return Vec::new();
    }
    let _version = slice.get_i16();
    let topic_count = slice.get_i32();
    if topic_count <= 0 || topic_count > 10_000 {
        return Vec::new();
    }

    let mut topics = Vec::new();
    for _ in 0..topic_count {
        if slice.len() < 2 {
            break;
        }
        let name_len = slice.get_i16();
        if name_len < 0 || slice.len() < name_len as usize {
            break;
        }
        let name_bytes = &slice[..name_len as usize];
        slice.advance(name_len as usize);
        if let Ok(name) = std::str::from_utf8(name_bytes) {
            topics.push(name.to_string());
        }
        if slice.len() < 4 {
            break;
        }
        let part_count = slice.get_i32();
        if part_count < 0 || slice.len() < (part_count as usize).saturating_mul(4) {
            break;
        }
        slice.advance((part_count as usize).saturating_mul(4));
    }
    topics.sort();
    topics.dedup();
    topics
}

fn config_source_label(source: i8) -> &'static str {
    match source {
        1 => "DYNAMIC_TOPIC",
        2 => "DYNAMIC_BROKER",
        3 => "DYNAMIC_DEFAULT_BROKER",
        4 => "STATIC_BROKER",
        5 => "DEFAULT",
        6 => "DYNAMIC_BROKER_LOGGER",
        _ => "UNKNOWN",
    }
}

fn fnv1a_hash(data: &[u8]) -> usize {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in data {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash as usize
}

/// 解析主 `host:port` 与可选逗号分隔的附加 Bootstrap 节点列表。
pub fn parse_bootstrap_servers(
    primary_host: &str,
    primary_port: u16,
    extra: Option<&str>,
) -> Vec<(String, u16)> {
    let mut list = vec![(primary_host.trim().to_string(), primary_port)];
    if let Some(raw) = extra {
        for item in raw.split([',', ';', '\n']) {
            let trimmed = item.trim();
            if trimmed.is_empty() {
                continue;
            }
            let (h, p) = if let Some((host_part, port_part)) = trimmed.rsplit_once(':') {
                let parsed_port = port_part.trim().parse::<u16>().unwrap_or(primary_port);
                (host_part.trim().to_string(), parsed_port)
            } else {
                (trimmed.to_string(), primary_port)
            };
            if !h.is_empty() && !list.iter().any(|(eh, ep)| eh == &h && *ep == p) {
                list.push((h, p));
            }
        }
    }
    list
}
