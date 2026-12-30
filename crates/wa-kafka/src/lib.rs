//! `wa-kafka`：纯 Rust Apache Kafka 可视化客户端引擎（Level 1）。
//!
//! 严禁依赖 `tauri`，通过 `wa-core` Trait 复用 SSH 隧道、读取 macOS Keychain 凭据、
//! 执行只读/`PROD` 安全护栏校验与本地脱敏历史记录。

#![forbid(unsafe_code)]

pub mod client;
pub mod model;
pub mod wire;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use parking_lot::Mutex;
use secrecy::SecretString;
use tokio_util::sync::CancellationToken;
use tracing::info;
use wa_core::{
    evaluate_kafka_safety, new_id, AppError, AppResult, ConnectionKind, ConnectionLookup,
    ConnectionOptions, EnvironmentTag, ErrorCode, KafkaOptions, KafkaSaslMechanism, ModuleId,
    QueryHistoryStore, RecordQueryHistoryInput, SafetyDecision, SecretStore, SessionLifecycle,
    TunnelProvider,
};

use crate::client::{parse_bootstrap_servers, KafkaClusterClient, KafkaClusterConfig};
pub use crate::model::{
    KafkaBrokerInfo, KafkaClusterOverview, KafkaConfigEntry, KafkaConsumerGroupDetail,
    KafkaConsumerGroupSummary, KafkaConsumerMemberInfo, KafkaCreateTopicInput, KafkaFetchRequest,
    KafkaFetchResult, KafkaGroupTopicOffset, KafkaMessageHeader, KafkaMessageRecord,
    KafkaPartitionInfo, KafkaProduceRequest, KafkaProduceResult, KafkaSessionInfo,
    KafkaStartOffsetMode, KafkaTopicDetail, KafkaTopicSummary,
};

/// 一次性 `PROD` 确认令牌有效时长（5 分钟）。
const CONFIRM_TOKEN_TTL_SECS: u64 = 300;

struct ConfirmTokenEntry {
    session_id: String,
    fingerprint: String,
    expires_at: Instant,
}

struct ActiveKafkaSession {
    info: KafkaSessionInfo,
    client: Arc<KafkaClusterClient>,
}

/// Kafka 引擎管理器：维护活跃连接池、SSH 隧道释放、一次性安全确认令牌与脱敏审计历史。
pub struct KafkaEngineManager {
    connections: Arc<dyn ConnectionLookup>,
    secrets: Arc<dyn SecretStore>,
    tunnels: Arc<dyn TunnelProvider>,
    history: Arc<dyn QueryHistoryStore>,
    root_cancel: CancellationToken,
    sessions: Mutex<HashMap<String, ActiveKafkaSession>>,
    confirm_tokens: Mutex<HashMap<String, ConfirmTokenEntry>>,
}

impl KafkaEngineManager {
    /// 构造 `KafkaEngineManager`。
    pub fn new(
        connections: Arc<dyn ConnectionLookup>,
        secrets: Arc<dyn SecretStore>,
        tunnels: Arc<dyn TunnelProvider>,
        history: Arc<dyn QueryHistoryStore>,
        root_cancel: CancellationToken,
    ) -> Self {
        Self {
            connections,
            secrets,
            tunnels,
            history,
            root_cancel,
            sessions: Mutex::new(HashMap::new()),
            confirm_tokens: Mutex::new(HashMap::new()),
        }
    }

    /// 打开 Kafka 会话（支持直连或透明 SSH 隧道转发 + TLS + SASL）。
    pub async fn open_session(
        &self,
        connection_id: &str,
        one_time_secret: Option<SecretString>,
    ) -> AppResult<KafkaSessionInfo> {
        let profile = self
            .connections
            .get_connection_profile(connection_id)
            .await?;
        if profile.kind != ConnectionKind::Kafka {
            return Err(AppError::validation("目标连接类型不是 Kafka"));
        }

        let opts: KafkaOptions = match &profile.options {
            ConnectionOptions::Kafka(o) => o.clone(),
            _ => KafkaOptions::default(),
        };

        let password = if one_time_secret.is_some() {
            one_time_secret
        } else if opts.sasl_mechanism != KafkaSaslMechanism::None {
            let key = profile
                .secret_refs
                .get("kafka_password")
                .or_else(|| profile.secret_refs.get("password"));
            if let Some(secret_ref) = key {
                self.secrets.get_secret(secret_ref)?
            } else {
                None
            }
        } else {
            None
        };

        let bootstrap_servers = parse_bootstrap_servers(
            &profile.host,
            profile.port,
            opts.bootstrap_servers.as_deref(),
        );
        let bootstrap_display = bootstrap_servers
            .iter()
            .map(|(h, p)| format!("{h}:{p}"))
            .collect::<Vec<_>>()
            .join(", ");

        let timeout = Duration::from_millis(
            opts.request_timeout_ms
                .unwrap_or(15_000)
                .clamp(2_000, 120_000),
        );
        let client_id = opts
            .client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("weavow-mate")
            .to_string();

        let cluster_cfg = KafkaClusterConfig {
            bootstrap_servers,
            ssh_tunnel_connection_id: profile.ssh_tunnel_connection_id.clone(),
            tls_mode: opts.tls_mode,
            ca_cert_path: opts.ca_cert_path.clone(),
            sasl_mechanism: opts.sasl_mechanism,
            username: profile.username.clone(),
            password,
            client_id,
            timeout,
        };

        let (client, overview) = KafkaClusterClient::connect(
            cluster_cfg,
            Some(self.tunnels.clone()),
            self.root_cancel.child_token(),
        )
        .await?;

        let session_id = new_id();
        let info = KafkaSessionInfo {
            session_id: session_id.clone(),
            connection_id: profile.id.clone(),
            cluster_id: overview.cluster_id,
            controller_id: overview.controller_id,
            broker_count: overview.brokers.len(),
            topic_count: overview.topic_count + overview.internal_topic_count,
            bootstrap_display,
            via_ssh_tunnel: profile.ssh_tunnel_connection_id.is_some(),
            environment_tag: profile.environment_tag,
            read_only: profile.read_only,
        };

        self.sessions.lock().insert(
            session_id.clone(),
            ActiveKafkaSession {
                info: info.clone(),
                client: Arc::new(client),
            },
        );

        info!(
            module = "kafka",
            session_id = %session_id,
            brokers = info.broker_count,
            via_ssh_tunnel = info.via_ssh_tunnel,
            "Kafka 会话已建立"
        );
        Ok(info)
    }

    /// 关闭指定 Kafka 会话并释放底层 Broker 连接与 SSH 隧道。
    pub async fn close_session(&self, session_id: &str) -> AppResult<()> {
        let removed = self.sessions.lock().remove(session_id);
        if let Some(session) = removed {
            session.client.shutdown().await;
            self.confirm_tokens
                .lock()
                .retain(|_, entry| entry.session_id != session_id);
            info!(module = "kafka", session_id = %session_id, "Kafka 会话已关闭");
        }
        Ok(())
    }

    /// 获取集群总览。
    pub async fn cluster_overview(&self, session_id: &str) -> AppResult<KafkaClusterOverview> {
        let (_, client) = self.get_session(session_id)?;
        client.cluster_overview().await
    }

    /// 列出 Topic 摘要列表。
    pub async fn list_topics(
        &self,
        session_id: &str,
        include_internal: bool,
    ) -> AppResult<Vec<KafkaTopicSummary>> {
        let (_, client) = self.get_session(session_id)?;
        client.list_topics(include_internal).await
    }

    /// 查看单个 Topic 分区水位与配置详情。
    pub async fn describe_topic(
        &self,
        session_id: &str,
        topic: &str,
    ) -> AppResult<KafkaTopicDetail> {
        let (_, client) = self.get_session(session_id)?;
        client.describe_topic(topic).await
    }

    /// 创建 Topic（含只读与 `PROD` 护栏校验）。
    pub async fn create_topic(
        &self,
        session_id: &str,
        input: KafkaCreateTopicInput,
        prod_guard_enabled: bool,
        confirm_token: Option<&str>,
    ) -> AppResult<()> {
        let (info, client) = self.get_session(session_id)?;
        self.check_safety(
            &info,
            "CREATE_TOPIC",
            &input.name,
            prod_guard_enabled,
            confirm_token,
        )?;

        let started = Instant::now();
        let res = client.create_topic(&input).await;
        let _ = self
            .history
            .record_query_history(RecordQueryHistoryInput {
                connection_id: Some(info.connection_id.clone()),
                module: ModuleId::Kafka,
                database_name: Some(input.name.clone()),
                statement: format!(
                    "CREATE_TOPIC {} (partitions={}, rf={})",
                    input.name, input.num_partitions, input.replication_factor
                ),
                status: if res.is_ok() { "SUCCESS" } else { "FAILED" }.to_string(),
                duration_ms: started.elapsed().as_millis() as u64,
                row_count: 0,
            })
            .await;
        res
    }

    /// 删除 Topic（含只读与 `PROD` 护栏校验）。
    pub async fn delete_topic(
        &self,
        session_id: &str,
        topic: &str,
        prod_guard_enabled: bool,
        confirm_token: Option<&str>,
    ) -> AppResult<()> {
        let (info, client) = self.get_session(session_id)?;
        self.check_safety(
            &info,
            "DELETE_TOPIC",
            topic,
            prod_guard_enabled,
            confirm_token,
        )?;

        let started = Instant::now();
        let res = client.delete_topic(topic).await;
        let _ = self
            .history
            .record_query_history(RecordQueryHistoryInput {
                connection_id: Some(info.connection_id.clone()),
                module: ModuleId::Kafka,
                database_name: Some(topic.to_string()),
                statement: format!("DELETE_TOPIC {topic}"),
                status: if res.is_ok() { "SUCCESS" } else { "FAILED" }.to_string(),
                duration_ms: started.elapsed().as_millis() as u64,
                row_count: 0,
            })
            .await;
        res
    }

    /// 拉取消息列表。
    pub async fn fetch_messages(
        &self,
        session_id: &str,
        request: KafkaFetchRequest,
    ) -> AppResult<KafkaFetchResult> {
        let (_, client) = self.get_session(session_id)?;
        client.fetch_messages(&request).await
    }

    /// 发送消息（含只读与 `PROD` 护栏校验）。
    pub async fn produce_message(
        &self,
        session_id: &str,
        request: KafkaProduceRequest,
        prod_guard_enabled: bool,
        confirm_token: Option<&str>,
    ) -> AppResult<KafkaProduceResult> {
        let (info, client) = self.get_session(session_id)?;
        self.check_safety(
            &info,
            "PRODUCE",
            &request.topic,
            prod_guard_enabled,
            confirm_token,
        )?;

        let started = Instant::now();
        let res = client.produce_message(&request).await;
        let _ = self
            .history
            .record_query_history(RecordQueryHistoryInput {
                connection_id: Some(info.connection_id.clone()),
                module: ModuleId::Kafka,
                database_name: Some(request.topic.clone()),
                statement: format!(
                    "PRODUCE {} key={} ({} bytes)",
                    request.topic,
                    request.key.as_deref().unwrap_or("<null>"),
                    request.value.len()
                ),
                status: if res.is_ok() { "SUCCESS" } else { "FAILED" }.to_string(),
                duration_ms: started.elapsed().as_millis() as u64,
                row_count: 1,
            })
            .await;
        res
    }

    /// 查询全集群消费组列表。
    pub async fn list_consumer_groups(
        &self,
        session_id: &str,
    ) -> AppResult<Vec<KafkaConsumerGroupSummary>> {
        let (_, client) = self.get_session(session_id)?;
        client.list_consumer_groups().await
    }

    /// 查询消费组详情与各分区 Lag。
    pub async fn describe_consumer_group(
        &self,
        session_id: &str,
        group_id: &str,
    ) -> AppResult<KafkaConsumerGroupDetail> {
        let (_, client) = self.get_session(session_id)?;
        client.describe_consumer_group(group_id).await
    }

    fn get_session(
        &self,
        session_id: &str,
    ) -> AppResult<(KafkaSessionInfo, Arc<KafkaClusterClient>)> {
        if self.root_cancel.is_cancelled() {
            return Err(AppError::new(
                ErrorCode::WaOperationCanceled,
                "应用正在退出，已取消 Kafka 操作",
            ));
        }
        let guard = self.sessions.lock();
        let entry = guard.get(session_id).ok_or_else(|| {
            AppError::new(ErrorCode::WaSessionNotFound, "Kafka 会话不存在或已关闭")
        })?;
        Ok((entry.info.clone(), entry.client.clone()))
    }

    fn check_safety(
        &self,
        info: &KafkaSessionInfo,
        action: &str,
        topic: &str,
        prod_guard_enabled: bool,
        confirm_token: Option<&str>,
    ) -> AppResult<()> {
        let check = evaluate_kafka_safety(
            action,
            topic,
            info.environment_tag,
            info.read_only,
            prod_guard_enabled,
        );
        match check.decision {
            SafetyDecision::Allow => Ok(()),
            SafetyDecision::BlockReadonly => Err(AppError::new(
                ErrorCode::WaKafkaReadonlyBlocked,
                check.reason,
            )),
            SafetyDecision::RequireConfirm => {
                let fingerprint = format!(
                    "{}:{}:{}",
                    action.to_ascii_uppercase(),
                    topic.trim(),
                    info.connection_id
                );
                if let Some(tok) = confirm_token {
                    if self.consume_confirm_token(tok, &info.session_id, &fingerprint) {
                        return Ok(());
                    }
                }
                let issued = check.confirm_token.unwrap_or_else(new_id);
                self.issue_confirm_token(&issued, &info.session_id, &fingerprint);
                Err(
                    AppError::new(ErrorCode::WaKafkaSafetyBlocked, check.reason).with_details(
                        serde_json::json!({
                            "statementType": check.statement_type,
                            "riskLevel": check.risk_level,
                            "confirmToken": issued,
                            "environmentTag": EnvironmentTag::Prod,
                        }),
                    ),
                )
            }
        }
    }

    fn issue_confirm_token(&self, token: &str, session_id: &str, fingerprint: &str) {
        let now = Instant::now();
        let mut guard = self.confirm_tokens.lock();
        guard.retain(|_, v| v.expires_at > now);
        guard.insert(
            token.to_string(),
            ConfirmTokenEntry {
                session_id: session_id.to_string(),
                fingerprint: fingerprint.to_string(),
                expires_at: now + Duration::from_secs(CONFIRM_TOKEN_TTL_SECS),
            },
        );
    }

    fn consume_confirm_token(&self, token: &str, session_id: &str, fingerprint: &str) -> bool {
        let now = Instant::now();
        let mut guard = self.confirm_tokens.lock();
        guard.retain(|_, v| v.expires_at > now);
        if let Some(entry) = guard.get(token) {
            if entry.session_id == session_id && entry.fingerprint == fingerprint {
                guard.remove(token);
                return true;
            }
        }
        false
    }
}

#[async_trait]
impl SessionLifecycle for KafkaEngineManager {
    fn module_name(&self) -> &'static str {
        "kafka"
    }

    fn active_count(&self) -> usize {
        self.sessions.lock().len()
    }

    async fn shutdown_all(&self) {
        let clients: Vec<Arc<KafkaClusterClient>> = {
            let mut guard = self.sessions.lock();
            guard.drain().map(|(_, s)| s.client).collect()
        };
        self.confirm_tokens.lock().clear();
        for client in clients {
            client.shutdown().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{
        decode_record_batches_lenient, encode_single_record_batch, parse_member_assignment_topics,
    };
    use crate::wire::{BrokerDialConfig, KafkaBrokerConn};
    use bytes::{BufMut, Bytes, BytesMut};
    use kafka_protocol::messages::api_versions_response::ApiVersion;
    use kafka_protocol::messages::fetch_response::{FetchableTopicResponse, PartitionData};
    use kafka_protocol::messages::list_offsets_response::{
        ListOffsetsPartitionResponse, ListOffsetsTopicResponse,
    };
    use kafka_protocol::messages::metadata_response::{
        MetadataResponseBroker, MetadataResponsePartition, MetadataResponseTopic,
    };
    use kafka_protocol::messages::produce_response::{
        PartitionProduceResponse, TopicProduceResponse,
    };
    use kafka_protocol::messages::{
        ApiKey, ApiVersionsResponse, BrokerId, FetchResponse, ListOffsetsRequest,
        ListOffsetsResponse, MetadataResponse, ProduceResponse, ResponseHeader, TopicName,
    };
    use kafka_protocol::messages::{FetchRequest, MetadataRequest, ProduceRequest};
    use kafka_protocol::protocol::{
        decode_request_header_from_buffer, Decodable, Encodable, HeaderVersion, StrBytes,
    };
    use tokio::io::{duplex, AsyncReadExt, AsyncWriteExt};
    use wa_core::{ConnectionProfile, QueryHistoryItem, SecretRef, TunnelLease};

    struct DummyStore;

    #[async_trait]
    impl ConnectionLookup for DummyStore {
        async fn get_connection_profile(&self, _id: &str) -> AppResult<ConnectionProfile> {
            Err(AppError::not_found("dummy"))
        }
    }

    impl SecretStore for DummyStore {
        fn set_secret(&self, _ref_key: &SecretRef, _secret: &SecretString) -> AppResult<()> {
            Ok(())
        }
        fn get_secret(&self, _ref_key: &SecretRef) -> AppResult<Option<SecretString>> {
            Ok(None)
        }
        fn delete_secret(&self, _ref_key: &SecretRef) -> AppResult<()> {
            Ok(())
        }
    }

    #[async_trait]
    impl TunnelProvider for DummyStore {
        async fn open_tunnel(
            &self,
            _ssh_connection_id: &str,
            _remote_host: &str,
            _remote_port: u16,
            _cancel: CancellationToken,
        ) -> AppResult<TunnelLease> {
            Err(AppError::internal("dummy"))
        }
    }

    #[async_trait]
    impl QueryHistoryStore for DummyStore {
        async fn record_query_history(
            &self,
            _input: RecordQueryHistoryInput,
        ) -> AppResult<QueryHistoryItem> {
            Err(AppError::internal("dummy"))
        }
        async fn list_query_history(
            &self,
            _module: Option<ModuleId>,
            _connection_id: Option<String>,
            _keyword: Option<String>,
            _limit: usize,
        ) -> AppResult<Vec<QueryHistoryItem>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn test_record_batch_encode_decode_roundtrip_and_assignment_parse() -> AppResult<()> {
        let headers = vec![KafkaMessageHeader {
            key: "trace-id".to_string(),
            value: Some("abc-123".to_string()),
        }];
        let mut batch = encode_single_record_batch(
            Some("order-42"),
            "{\"amount\":99.5}",
            &headers,
            1_735_000_000_000,
        )?;
        let decoded = decode_record_batches_lenient(&mut batch);
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].key.as_deref(), Some(b"order-42".as_slice()));
        assert_eq!(
            decoded[0].value.as_deref(),
            Some(b"{\"amount\":99.5}".as_slice())
        );
        assert_eq!(decoded[0].headers.len(), 1);

        // 验证 MemberAssignment 二进制解析
        let mut assign = BytesMut::new();
        assign.put_i16(0); // version
        assign.put_i32(1); // 1 topic
        assign.put_i16(6);
        assign.put_slice(b"orders");
        assign.put_i32(2); // 2 partitions
        assign.put_i32(0);
        assign.put_i32(1);
        let parsed = parse_member_assignment_topics(&assign.freeze());
        assert_eq!(parsed, vec!["orders".to_string()]);
        Ok(())
    }

    #[test]
    fn test_kafka_confirm_token_single_use_and_action_bound() {
        let dummy = Arc::new(DummyStore);
        let mgr = KafkaEngineManager::new(
            dummy.clone(),
            dummy.clone(),
            dummy.clone(),
            dummy,
            CancellationToken::new(),
        );
        mgr.issue_confirm_token("tok-1", "sess-1", "DELETE_TOPIC:orders:conn-1");
        assert!(!mgr.consume_confirm_token("tok-1", "sess-1", "DELETE_TOPIC:other:conn-1"));
        assert!(mgr.consume_confirm_token("tok-1", "sess-1", "DELETE_TOPIC:orders:conn-1"));
        assert!(!mgr.consume_confirm_token("tok-1", "sess-1", "DELETE_TOPIC:orders:conn-1"));
    }

    #[tokio::test]
    async fn test_mock_kafka_broker_overview_topics_fetch_produce() -> AppResult<()> {
        let (client_io, mut server_io) = duplex(64 * 1024);

        let sample_batch = encode_single_record_batch(
            Some("k1"),
            "{\"event\":\"paid\"}",
            &[KafkaMessageHeader {
                key: "source".to_string(),
                value: Some("checkout".to_string()),
            }],
            1_735_100_000_000,
        )?;

        let server = tokio::spawn(async move {
            loop {
                let mut len_buf = [0u8; 4];
                if server_io.read_exact(&mut len_buf).await.is_err() {
                    break;
                }
                let frame_len = i32::from_be_bytes(len_buf) as usize;
                let mut body = vec![0u8; frame_len];
                if server_io.read_exact(&mut body).await.is_err() {
                    break;
                }
                let mut buf = Bytes::from(body);
                let Ok(req_header) = decode_request_header_from_buffer(&mut buf) else {
                    break;
                };
                let api_key = req_header.request_api_key;
                let ver = req_header.request_api_version;
                let corr_id = req_header.correlation_id;

                let mut resp_payload = BytesMut::new();
                let mut rh = ResponseHeader::default();
                rh.correlation_id = corr_id;

                if api_key == ApiKey::ApiVersions as i16 {
                    let _ = rh.encode(&mut resp_payload, ApiVersionsResponse::header_version(ver));
                    let mut r = ApiVersionsResponse::default();
                    for (k, min_v, max_v) in [
                        (ApiKey::ApiVersions as i16, 0, 3),
                        (ApiKey::Metadata as i16, 1, 9),
                        (ApiKey::ListOffsets as i16, 1, 5),
                        (ApiKey::Fetch as i16, 4, 11),
                        (ApiKey::Produce as i16, 3, 8),
                    ] {
                        let mut av = ApiVersion::default();
                        av.api_key = k;
                        av.min_version = min_v;
                        av.max_version = max_v;
                        r.api_keys.push(av);
                    }
                    let _ = r.encode(&mut resp_payload, ver);
                } else if api_key == ApiKey::Metadata as i16 {
                    let _ = rh.encode(&mut resp_payload, MetadataResponse::header_version(ver));
                    let mut r = MetadataResponse::default();
                    r.cluster_id = Some(StrBytes::from_static_str("mock-cluster-01"));
                    r.controller_id = BrokerId(1);
                    let mut b = MetadataResponseBroker::default();
                    b.node_id = BrokerId(1);
                    b.host = StrBytes::from_static_str("127.0.0.1");
                    b.port = 9092;
                    r.brokers.push(b);

                    let mut p = MetadataResponsePartition::default();
                    p.partition_index = 0;
                    p.leader_id = BrokerId(1);
                    p.replica_nodes = vec![BrokerId(1)];
                    p.isr_nodes = vec![BrokerId(1)];

                    let mut t = MetadataResponseTopic::default();
                    t.name = Some(TopicName(StrBytes::from_static_str("orders")));
                    t.partitions = vec![p];
                    r.topics.push(t);
                    let _ = r.encode(&mut resp_payload, ver);
                } else if api_key == ApiKey::ListOffsets as i16 {
                    let parsed = ListOffsetsRequest::decode(&mut buf, ver).ok();
                    let ts = parsed
                        .and_then(|r| r.topics.into_iter().next())
                        .and_then(|t| t.partitions.into_iter().next())
                        .map_or(-1, |p| p.timestamp);
                    let _ = rh.encode(&mut resp_payload, ListOffsetsResponse::header_version(ver));
                    let mut r = ListOffsetsResponse::default();
                    let mut p = ListOffsetsPartitionResponse::default();
                    p.partition_index = 0;
                    p.offset = if ts == -2 { 0 } else { 5 };
                    let mut t = ListOffsetsTopicResponse::default();
                    t.name = TopicName(StrBytes::from_static_str("orders"));
                    t.partitions = vec![p];
                    r.topics.push(t);
                    let _ = r.encode(&mut resp_payload, ver);
                } else if api_key == ApiKey::Fetch as i16 {
                    let _ = rh.encode(&mut resp_payload, FetchResponse::header_version(ver));
                    let mut r = FetchResponse::default();
                    let mut p = PartitionData::default();
                    p.partition_index = 0;
                    p.high_watermark = 5;
                    p.records = Some(sample_batch.clone());
                    let mut t = FetchableTopicResponse::default();
                    t.topic = TopicName(StrBytes::from_static_str("orders"));
                    t.partitions = vec![p];
                    r.responses.push(t);
                    let _ = r.encode(&mut resp_payload, ver);
                } else if api_key == ApiKey::Produce as i16 {
                    let _ = rh.encode(&mut resp_payload, ProduceResponse::header_version(ver));
                    let mut r = ProduceResponse::default();
                    let mut p = PartitionProduceResponse::default();
                    p.index = 0;
                    p.base_offset = 6;
                    let mut t = TopicProduceResponse::default();
                    t.name = TopicName(StrBytes::from_static_str("orders"));
                    t.partition_responses = vec![p];
                    r.responses.push(t);
                    let _ = r.encode(&mut resp_payload, ver);
                }

                let mut wire = BytesMut::with_capacity(4 + resp_payload.len());
                wire.put_i32(resp_payload.len() as i32);
                wire.extend_from_slice(&resp_payload);
                if server_io.write_all(&wire).await.is_err() {
                    break;
                }
            }
        });

        let dial_cfg = BrokerDialConfig {
            connect_host: "127.0.0.1".to_string(),
            connect_port: 9092,
            sni_host: "127.0.0.1".to_string(),
            tls_mode: wa_core::TlsMode::Disabled,
            ca_cert_path: None,
            sasl_mechanism: KafkaSaslMechanism::None,
            username: None,
            password: None,
            client_id: "wa-test".to_string(),
            timeout: Duration::from_secs(5),
        };
        let mut conn = KafkaBrokerConn::connect_duplex(client_io, &dial_cfg).await?;
        assert_eq!(conn.api_version_count(), 5);

        let (_, meta) = conn.send(MetadataRequest::default(), 1, 9).await?;
        assert_eq!(meta.cluster_id.as_deref(), Some("mock-cluster-01"));
        assert_eq!(meta.topics.len(), 1);

        let (_, fetch_resp) = conn.send(FetchRequest::default(), 4, 11).await?;
        let mut raw = fetch_resp.responses[0].partitions[0]
            .records
            .clone()
            .unwrap_or_default();
        let records = decode_record_batches_lenient(&mut raw);
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].key.as_deref(), Some(b"k1".as_slice()));
        assert_eq!(
            records[0].value.as_deref(),
            Some(b"{\"event\":\"paid\"}".as_slice())
        );

        let (_, prod_resp) = conn.send(ProduceRequest::default(), 3, 8).await?;
        assert_eq!(prod_resp.responses[0].partition_responses[0].base_offset, 6);

        server.abort();
        Ok(())
    }
}
