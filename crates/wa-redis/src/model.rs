//! `wa-redis` 跨 IPC 领域 DTO（严格零 `tauri` 依赖）。

use serde::{Deserialize, Serialize};
use wa_core::EnvironmentTag;

/// 已建立的 Redis 会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisSessionInfo {
    /// Redis 会话 ID。
    pub session_id: String,
    /// 关联连接配置 ID。
    pub connection_id: String,
    /// 连接显示名称。
    pub connection_name: String,
    /// 远端主机（脱敏展示）。
    pub host: String,
    /// 远端端口。
    pub port: u16,
    /// 当前选中的逻辑库编号（0~15）。
    pub db_index: u32,
    /// 环境标签（`DEV` / `STAGING` / `PROD`）。
    pub environment_tag: EnvironmentTag,
    /// 是否启用只读保护。
    pub read_only: bool,
    /// 是否经 SSH 隧道连接。
    pub via_ssh_tunnel: bool,
    /// 服务端版本号。
    pub server_version: String,
    /// 当前库 Key 总数（`DBSIZE`）。
    pub db_size: u64,
    /// 命名空间树默认分隔符（默认 `:`）。
    pub key_delimiter: String,
}

/// Redis Key 数据类型枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RedisKeyType {
    /// 字符串。
    String,
    /// 哈希表。
    Hash,
    /// 列表。
    List,
    /// 无序集合。
    Set,
    /// 有序集合。
    Zset,
    /// 消息流。
    Stream,
    /// 其他或未知类型。
    Unknown,
}

impl RedisKeyType {
    /// 将 Redis `TYPE` 命令返回文本转为强类型枚举。
    pub fn from_redis_name(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "string" => Self::String,
            "hash" => Self::Hash,
            "list" => Self::List,
            "set" => Self::Set,
            "zset" => Self::Zset,
            "stream" => Self::Stream,
            _ => Self::Unknown,
        }
    }
}

/// 单个 Key 的摘要信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisKeySummary {
    /// 完整 Key 名称。
    pub key: String,
    /// 数据类型。
    pub key_type: RedisKeyType,
    /// 剩余生存时间（秒）：`-1` 表示永不过期，`-2` 表示已过期/不存在。
    pub ttl_seconds: i64,
}

/// 按分隔符分组后的命名空间树节点。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisNamespaceNode {
    /// 当前层级短名称。
    pub name: String,
    /// 节点完整前缀或完整 Key 名称。
    pub full_path: String,
    /// 是否为具体 Key 叶子节点。
    pub is_leaf: bool,
    /// 子树下包含的 Key 总数。
    pub key_count: usize,
    /// 叶子节点对应的 Key 类型。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_type: Option<RedisKeyType>,
    /// 叶子节点对应的 TTL（秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ttl_seconds: Option<i64>,
    /// 子节点列表。
    pub children: Vec<RedisNamespaceNode>,
}

/// 单次 `SCAN` 分页扫描结果与对应命名空间树。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisScanPage {
    /// 下一次 `SCAN` 游标（`"0"` 表示扫描结束）。
    pub cursor: String,
    /// 是否已扫描完毕。
    pub finished: bool,
    /// 本页返回的 Key 数量。
    pub scanned_count: usize,
    /// 本页 Key 扁平列表。
    pub keys: Vec<RedisKeySummary>,
    /// 按分隔符聚合后的命名空间树。
    pub tree: Vec<RedisNamespaceNode>,
}

/// Hash 字段键值对。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisHashEntry {
    /// 字段名。
    pub field: String,
    /// 字段值。
    pub value: String,
}

/// ZSet 成员与分值。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisZSetEntry {
    /// 成员文本。
    pub member: String,
    /// 排序分值。
    pub score: f64,
}

/// Stream 消息条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisStreamEntry {
    /// Stream 消息 ID。
    pub id: String,
    /// 字段列表。
    pub fields: Vec<RedisHashEntry>,
}

/// Key 详情与分页值载荷。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisKeyValue {
    /// 完整 Key 名。
    pub key: String,
    /// 数据类型。
    pub key_type: RedisKeyType,
    /// 剩余 TTL（秒）。
    pub ttl_seconds: i64,
    /// 底层内存编码（`OBJECT ENCODING`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoding: Option<String>,
    /// 总长度 / 元素数。
    pub total_len: u64,
    /// 分页游标（List 为下一页偏移量字符串，Hash/Set/ZSet 为 SCAN 游标）。
    pub cursor: String,
    /// 当前集合是否已拉取完毕。
    pub finished: bool,
    /// String 值。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_value: Option<String>,
    /// Hash 字段列表。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_entries: Option<Vec<RedisHashEntry>>,
    /// List 元素列表。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list_items: Option<Vec<String>>,
    /// Set 成员列表。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set_members: Option<Vec<String>>,
    /// ZSet 成员与分值列表。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zset_members: Option<Vec<RedisZSetEntry>>,
    /// Stream 消息条目。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_entries: Option<Vec<RedisStreamEntry>>,
}

/// Redis Key 可视化写操作枚举。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RedisKeyMutation {
    /// 写入或新建 String 值（可选 TTL 秒数）。
    #[serde(rename_all = "camelCase")]
    SetString {
        value: String,
        #[serde(default)]
        ttl_seconds: Option<i64>,
    },
    /// 新增或更新 Hash 字段。
    #[serde(rename_all = "camelCase")]
    Hset { field: String, value: String },
    /// 删除 Hash 字段。
    #[serde(rename_all = "camelCase")]
    Hdel { field: String },
    /// 从左侧压入 List 元素。
    #[serde(rename_all = "camelCase")]
    Lpush { value: String },
    /// 从右侧追加 List 元素。
    #[serde(rename_all = "camelCase")]
    Rpush { value: String },
    /// 按索引修改 List 元素。
    #[serde(rename_all = "camelCase")]
    Lset { index: i64, value: String },
    /// 删除匹配的 List 元素。
    #[serde(rename_all = "camelCase")]
    Lrem { count: i64, value: String },
    /// 向 Set 添加成员。
    #[serde(rename_all = "camelCase")]
    Sadd { member: String },
    /// 从 Set 移除成员。
    #[serde(rename_all = "camelCase")]
    Srem { member: String },
    /// 向 ZSet 新增或更新成员分值。
    #[serde(rename_all = "camelCase")]
    Zadd { member: String, score: f64 },
    /// 从 ZSet 移除成员。
    #[serde(rename_all = "camelCase")]
    Zrem { member: String },
    /// 设置 Key 过期时间（秒）。
    #[serde(rename_all = "camelCase")]
    Expire { ttl_seconds: i64 },
    /// 移除 Key 过期时间使其持久化。
    Persist,
    /// 重命名 Key。
    #[serde(rename_all = "camelCase")]
    Rename { new_key: String },
    /// 删除整个 Key。
    Del,
}

impl RedisKeyMutation {
    /// 返回等价的 Redis 主命令名称，供统一安全护栏评估。
    pub const fn redis_command_name(&self) -> &'static str {
        match self {
            Self::SetString { .. } => "SET",
            Self::Hset { .. } => "HSET",
            Self::Hdel { .. } => "HDEL",
            Self::Lpush { .. } => "LPUSH",
            Self::Rpush { .. } => "RPUSH",
            Self::Lset { .. } => "LSET",
            Self::Lrem { .. } => "LREM",
            Self::Sadd { .. } => "SADD",
            Self::Srem { .. } => "SREM",
            Self::Zadd { .. } => "ZADD",
            Self::Zrem { .. } => "ZREM",
            Self::Expire { .. } => "EXPIRE",
            Self::Persist => "PERSIST",
            Self::Rename { .. } => "RENAME",
            Self::Del => "DEL",
        }
    }
}

/// 内置 Redis CLI 命令执行结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisCommandResult {
    /// 执行的命令行文本。
    pub command_line: String,
    /// 格式化后的 CLI 输出正文。
    pub output: String,
    /// 返回值类型摘要（`OK` / `STRING` / `INTEGER` / `ARRAY` / `NIL` / `ERROR`）。
    pub value_type: String,
    /// 执行耗时（毫秒）。
    pub execution_ms: u64,
    /// 是否为错误返回。
    pub is_error: bool,
}
