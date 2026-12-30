//! Kafka 可视化客户端 IPC Commands（`kafka_*`，对应 SPEC-006）。

use secrecy::SecretString;
use tauri::State;
use wa_core::IpcError;
use wa_kafka::{
    KafkaClusterOverview, KafkaConsumerGroupDetail, KafkaConsumerGroupSummary,
    KafkaCreateTopicInput, KafkaFetchRequest, KafkaFetchResult, KafkaProduceRequest,
    KafkaProduceResult, KafkaSessionInfo, KafkaTopicDetail, KafkaTopicSummary,
};

use crate::state::AppState;

/// 打开 Kafka 会话（支持直连、TLS、SASL 及透明 SSH 隧道转发）。
#[tauri::command]
pub async fn kafka_session_open(
    state: State<'_, AppState>,
    connection_id: String,
    one_time_secret: Option<String>,
) -> Result<KafkaSessionInfo, IpcError> {
    let secret = one_time_secret
        .filter(|s| !s.is_empty())
        .map(SecretString::from);
    state
        .kafka_engine
        .open_session(&connection_id, secret)
        .await
        .map_err(IpcError::from)
}

/// 关闭 Kafka 会话并释放关联 SSH 隧道。
#[tauri::command]
pub async fn kafka_session_close(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<(), IpcError> {
    state
        .kafka_engine
        .close_session(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 获取 Kafka 集群概览与 Broker 列表。
#[tauri::command]
pub async fn kafka_cluster_overview(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<KafkaClusterOverview, IpcError> {
    state
        .kafka_engine
        .cluster_overview(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 列出集群内全部 Topic 摘要。
#[tauri::command]
pub async fn kafka_topics_list(
    state: State<'_, AppState>,
    session_id: String,
    include_internal: Option<bool>,
) -> Result<Vec<KafkaTopicSummary>, IpcError> {
    state
        .kafka_engine
        .list_topics(&session_id, include_internal.unwrap_or(false))
        .await
        .map_err(IpcError::from)
}

/// 获取单个 Topic 的分区水位与配置项详情。
#[tauri::command]
pub async fn kafka_topic_detail(
    state: State<'_, AppState>,
    session_id: String,
    topic: String,
) -> Result<KafkaTopicDetail, IpcError> {
    state
        .kafka_engine
        .describe_topic(&session_id, &topic)
        .await
        .map_err(IpcError::from)
}

/// 创建新 Topic（内置只读与 `PROD` 安全护栏）。
#[tauri::command]
pub async fn kafka_topic_create(
    state: State<'_, AppState>,
    session_id: String,
    input: KafkaCreateTopicInput,
    confirm_token: Option<String>,
) -> Result<(), IpcError> {
    let prod_guard = state
        .storage
        .get_settings()
        .await
        .map(|s| s.prod_safety_guard)
        .unwrap_or(true);
    state
        .kafka_engine
        .create_topic(&session_id, input, prod_guard, confirm_token.as_deref())
        .await
        .map_err(IpcError::from)
}

/// 删除指定 Topic（内置只读与 `PROD` 安全护栏）。
#[tauri::command]
pub async fn kafka_topic_delete(
    state: State<'_, AppState>,
    session_id: String,
    topic: String,
    confirm_token: Option<String>,
) -> Result<(), IpcError> {
    let prod_guard = state
        .storage
        .get_settings()
        .await
        .map(|s| s.prod_safety_guard)
        .unwrap_or(true);
    state
        .kafka_engine
        .delete_topic(&session_id, &topic, prod_guard, confirm_token.as_deref())
        .await
        .map_err(IpcError::from)
}

/// 按分区或全部分区拉取消息（支持最新/最早/Offset/时间戳与关键词过滤）。
#[tauri::command]
pub async fn kafka_messages_fetch(
    state: State<'_, AppState>,
    session_id: String,
    request: KafkaFetchRequest,
) -> Result<KafkaFetchResult, IpcError> {
    state
        .kafka_engine
        .fetch_messages(&session_id, request)
        .await
        .map_err(IpcError::from)
}

/// 向指定 Topic 生产一条消息（内置只读与 `PROD` 安全护栏）。
#[tauri::command]
pub async fn kafka_message_produce(
    state: State<'_, AppState>,
    session_id: String,
    request: KafkaProduceRequest,
    confirm_token: Option<String>,
) -> Result<KafkaProduceResult, IpcError> {
    let prod_guard = state
        .storage
        .get_settings()
        .await
        .map(|s| s.prod_safety_guard)
        .unwrap_or(true);
    state
        .kafka_engine
        .produce_message(&session_id, request, prod_guard, confirm_token.as_deref())
        .await
        .map_err(IpcError::from)
}

/// 查询全集群消费组列表。
#[tauri::command]
pub async fn kafka_consumer_groups_list(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<KafkaConsumerGroupSummary>, IpcError> {
    state
        .kafka_engine
        .list_consumer_groups(&session_id)
        .await
        .map_err(IpcError::from)
}

/// 查询消费组成员与各分区消费位移 / Lag 详情。
#[tauri::command]
pub async fn kafka_consumer_group_detail(
    state: State<'_, AppState>,
    session_id: String,
    group_id: String,
) -> Result<KafkaConsumerGroupDetail, IpcError> {
    state
        .kafka_engine
        .describe_consumer_group(&session_id, &group_id)
        .await
        .map_err(IpcError::from)
}
