//! 核心领域模型、配置结构、工作区快照与会话状态定义。
//!
//! 所有跨 IPC 传输结构体均采用 `camelCase` 序列化风格，枚举采用 `SCREAMING_SNAKE_CASE`。

use std::collections::BTreeMap;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use ulid::Ulid;

/// 生成按时间有序的全局唯一 ULID 字符串。
pub fn new_id() -> String {
    Ulid::new().to_string()
}

/// 获取当前 UTC Unix 毫秒时间戳。
pub fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

/// 应用内集成的六大工具模块标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ModuleId {
    /// JSON 格式化与大文件阅读工具。
    Json,
    /// SSH 交互终端与端口转发管理。
    Ssh,
    /// SFTP 远程文件管理器。
    Sftp,
    /// 关系型数据库客户端（MySQL / PostgreSQL）。
    Database,
    /// Redis 可视化客户端。
    Redis,
    /// Elasticsearch 可视化与 REST/DSL 控制台。
    Elasticsearch,
    /// Kafka 集群、Topic、消息浏览/生产与消费组客户端。
    Kafka,
    /// 高频开发小工具箱。
    Devtools,
}

impl ModuleId {
    /// 返回全部内置模块的固定侧栏排序清单。
    pub const fn all() -> &'static [ModuleId] {
        &[
            Self::Json,
            Self::Ssh,
            Self::Sftp,
            Self::Database,
            Self::Redis,
            Self::Elasticsearch,
            Self::Kafka,
            Self::Devtools,
        ]
    }
}

/// 受支持的远程连接协议类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionKind {
    /// SSH / SFTP 远程主机连接。
    Ssh,
    /// MySQL / MariaDB 关系型数据库连接。
    Mysql,
    /// PostgreSQL 关系型数据库连接。
    Postgresql,
    /// Redis 缓存与键值存储连接。
    Redis,
    /// Elasticsearch / OpenSearch 集群 HTTP(S) 连接。
    Elasticsearch,
    /// Apache Kafka / Redpanda 消息队列集群连接。
    Kafka,
}

impl ConnectionKind {
    /// 返回连接类型对应的标准默认网络端口。
    pub const fn default_port(self) -> u16 {
        match self {
            Self::Ssh => 22,
            Self::Mysql => 3306,
            Self::Postgresql => 5432,
            Self::Redis => 6379,
            Self::Elasticsearch => 9200,
            Self::Kafka => 9092,
        }
    }

    /// 返回连接分组在数据库中的类型字符串。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Mysql => "MYSQL",
            Self::Postgresql => "POSTGRESQL",
            Self::Redis => "REDIS",
            Self::Elasticsearch => "ELASTICSEARCH",
            Self::Kafka => "KAFKA",
        }
    }
}

/// 连接分组允许绑定的范围类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum GroupKind {
    /// 跨协议通用分组。
    All,
    /// 仅 SSH / SFTP 连接分组。
    Ssh,
    /// 仅 MySQL 分组。
    Mysql,
    /// 仅 PostgreSQL 分组。
    Postgresql,
    /// 仅 Redis 分组。
    Redis,
    /// 仅 Elasticsearch 分组。
    Elasticsearch,
    /// 仅 Kafka 分组。
    Kafka,
}

/// 环境安全标签，用于驱动界面警示色与 `PROD` 危险操作护栏。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EnvironmentTag {
    /// 开发或本机环境（绿色）。
    #[default]
    Dev,
    /// 测试或预发环境（琥珀色）。
    Staging,
    /// 生产环境（红色，默认启用高危语句二次确认）。
    Prod,
}

/// 指向 macOS Keychain 凭据项的逻辑引用键，严禁承载明文密码。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SecretRef(String);

impl SecretRef {
    /// 构造标准格式 `{resource_type}:{resource_id}:{secret_field}` 的凭据引用。
    pub fn for_connection(connection_id: &str, field: &str) -> Self {
        Self(format!("connection:{connection_id}:{field}"))
    }

    /// 从既有存储字符串构造引用键。
    pub fn from_raw(raw: impl Into<String>) -> Self {
        Self(raw.into())
    }

    /// 获取底层 Keychain Account 字符串。
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// SSH 认证方式枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SshAuthMethod {
    /// 密码认证（密码存 Keychain）。
    Password,
    /// 本地私钥文件认证（私钥口令存 Keychain）。
    #[default]
    PrivateKey,
    /// 使用系统 `ssh-agent`（`SSH_AUTH_SOCK`）认证。
    Agent,
}

/// TLS 连接校验模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TlsMode {
    /// 不启用 TLS。
    #[default]
    Disabled,
    /// 优先启用 TLS 并校验证书。
    Required,
    /// 强制校验证书与主机名。
    VerifyFull,
    /// 跳过证书校验（仅测试环境使用，界面展示警告）。
    InsecureSkipVerify,
}

/// SSH 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshOptions {
    /// 认证方式。
    pub auth_method: SshAuthMethod,
    /// 本地私钥文件路径（如 `~/.ssh/id_ed25519`），不存私钥明文。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub private_key_path: Option<String>,
    /// 跳板机连接 ID（ProxyJump 上游 SSH 连接）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jump_host_connection_id: Option<String>,
    /// 终端仿真类型（默认 `xterm-256color`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub term_type: Option<String>,
    /// 心跳保活间隔（秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keepalive_interval_sec: Option<u32>,
}

/// MySQL / MariaDB 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MysqlOptions {
    /// 默认打开的数据库名称。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_database: Option<String>,
    /// TLS 校验模式。
    pub tls_mode: TlsMode,
    /// 可选自定义 CA 证书路径。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ca_cert_path: Option<String>,
}

/// PostgreSQL 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PostgresOptions {
    /// 默认数据库名称（通常为 `postgres`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_database: Option<String>,
    /// 默认 Schema（通常为 `public`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_schema: Option<String>,
    /// TLS 校验模式。
    pub tls_mode: TlsMode,
    /// 可选自定义 CA 证书路径。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ca_cert_path: Option<String>,
}

/// Redis 连接模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RedisTopology {
    /// 单机或主从直连。
    #[default]
    Standalone,
    /// Sentinel 哨兵模式。
    Sentinel,
    /// Cluster 集群模式。
    Cluster,
}

/// Redis 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RedisOptions {
    /// 默认逻辑库编号（0~15）。
    pub db_index: u32,
    /// 连接拓扑模式。
    pub topology: RedisTopology,
    /// TLS 校验模式。
    pub tls_mode: TlsMode,
    /// Key 命名空间树默认分隔符（默认 `:`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_delimiter: Option<String>,
}

/// Elasticsearch 认证方式枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EsAuthMethod {
    /// 无认证（内网或本机测试集群）。
    #[default]
    None,
    /// HTTP Basic Auth（用户名 + 密码存 Keychain）。
    Basic,
    /// Elasticsearch API Key（`Authorization: ApiKey <key>`）。
    ApiKey,
    /// Bearer Token（`Authorization: Bearer <token>`）。
    Bearer,
}

/// Elasticsearch / OpenSearch 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ElasticsearchOptions {
    /// 认证方式。
    pub auth_method: EsAuthMethod,
    /// TLS / HTTPS 模式（`DISABLED` 为 HTTP，其余为 HTTPS）。
    pub tls_mode: TlsMode,
    /// 可选反向代理路径前缀（如 `/es`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    /// 可选自定义 CA 证书路径。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ca_cert_path: Option<String>,
    /// 可选单次请求超时（毫秒，默认 15000）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_timeout_ms: Option<u64>,
}

/// Kafka SASL 认证机制枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum KafkaSaslMechanism {
    /// 无 SASL 认证（PLAINTEXT 或纯 TLS）。
    #[default]
    None,
    /// SASL/PLAIN（用户名 + 密码存 Keychain）。
    Plain,
    /// SASL/SCRAM-SHA-256。
    ScramSha256,
    /// SASL/SCRAM-SHA-512。
    ScramSha512,
}

/// Kafka 连接扩展非敏感参数。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KafkaOptions {
    /// 可选附加 Bootstrap 节点列表（逗号分隔 `host:port`，主 `host:port` 自动包含在内）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bootstrap_servers: Option<String>,
    /// SASL 认证机制。
    pub sasl_mechanism: KafkaSaslMechanism,
    /// TLS 校验模式。
    pub tls_mode: TlsMode,
    /// 可选自定义 CA 证书路径。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ca_cert_path: Option<String>,
    /// 可选 Client ID（默认 `weavow-mate`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    /// 可选单次 RPC 超时（毫秒，默认 15000）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_timeout_ms: Option<u64>,
}

/// 按协议区分的强类型扩展参数枚举。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ConnectionOptions {
    /// SSH 扩展参数。
    Ssh(SshOptions),
    /// MySQL 扩展参数。
    Mysql(MysqlOptions),
    /// PostgreSQL 扩展参数。
    Postgresql(PostgresOptions),
    /// Redis 扩展参数。
    Redis(RedisOptions),
    /// Elasticsearch 扩展参数。
    Elasticsearch(ElasticsearchOptions),
    /// Kafka 扩展参数。
    Kafka(KafkaOptions),
}

impl ConnectionOptions {
    /// 返回当前扩展参数对应的连接类型。
    pub const fn kind(&self) -> ConnectionKind {
        match self {
            Self::Ssh(_) => ConnectionKind::Ssh,
            Self::Mysql(_) => ConnectionKind::Mysql,
            Self::Postgresql(_) => ConnectionKind::Postgresql,
            Self::Redis(_) => ConnectionKind::Redis,
            Self::Elasticsearch(_) => ConnectionKind::Elasticsearch,
            Self::Kafka(_) => ConnectionKind::Kafka,
        }
    }
}

/// 连接分组实体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionGroup {
    /// 分组唯一标识（ULID）。
    pub id: String,
    /// 分组适用协议类型。
    pub kind: GroupKind,
    /// 父分组 ID，空表示顶层分组。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// 分组展示名称。
    pub name: String,
    /// 排序权重（越小越靠前）。
    pub sort_order: i32,
    /// 创建时间（Unix 毫秒）。
    pub created_at_ms: i64,
    /// 更新时间（Unix 毫秒）。
    pub updated_at_ms: i64,
}

/// 创建或更新连接分组的入参。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveGroupInput {
    /// 留空表示新建，有值表示更新既有分组。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 分组适用范围。
    pub kind: GroupKind,
    /// 父分组 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    /// 分组名称。
    pub name: String,
    /// 排序值。
    #[serde(default)]
    pub sort_order: i32,
}

/// 持久化于 SQLite 的非敏感连接配置详情（绝不含明文凭据）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    /// 连接唯一标识（ULID）。
    pub id: String,
    /// 所属分组 ID，空表示未分组。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    /// 协议类型。
    pub kind: ConnectionKind,
    /// 连接展示名称。
    pub name: String,
    /// 环境安全标签（`DEV` / `STAGING` / `PROD`）。
    pub environment_tag: EnvironmentTag,
    /// 是否启用只读保护模式。
    pub read_only: bool,
    /// 目标主机地址或域名。
    pub host: String,
    /// 目标端口号（1~65535）。
    pub port: u16,
    /// 登录用户名（Redis 无 ACL 时可为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// 可选关联的 SSH 隧道连接 ID（适用于 MySQL/PostgreSQL/Redis）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh_tunnel_connection_id: Option<String>,
    /// 协议专属非敏感配置。
    pub options: ConnectionOptions,
    /// 字段名到 Keychain `SecretRef` 的映射（如 `db_password` -> `connection:xxx:db_password`）。
    pub secret_refs: BTreeMap<String, SecretRef>,
    /// 指示是否已配置至少一项敏感凭据。
    pub has_secret: bool,
    /// 最近连接成功时间（Unix 毫秒）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_connected_at_ms: Option<i64>,
    /// 创建时间（Unix 毫秒）。
    pub created_at_ms: i64,
    /// 更新时间（Unix 毫秒）。
    pub updated_at_ms: i64,
}

/// 列表展示用的脱敏连接摘要。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionSummary {
    /// 连接唯一标识。
    pub id: String,
    /// 所属分组 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    /// 协议类型。
    pub kind: ConnectionKind,
    /// 连接名称。
    pub name: String,
    /// 环境标签。
    pub environment_tag: EnvironmentTag,
    /// 只读开关。
    pub read_only: bool,
    /// 主机地址。
    pub host: String,
    /// 端口号。
    pub port: u16,
    /// 用户名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// 是否关联 SSH 隧道。
    pub has_ssh_tunnel: bool,
    /// 是否已在钥匙串保存凭据。
    pub has_secret: bool,
    /// 最近连接时间。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_connected_at_ms: Option<i64>,
}

impl From<&ConnectionProfile> for ConnectionSummary {
    fn from(profile: &ConnectionProfile) -> Self {
        Self {
            id: profile.id.clone(),
            group_id: profile.group_id.clone(),
            kind: profile.kind,
            name: profile.name.clone(),
            environment_tag: profile.environment_tag,
            read_only: profile.read_only,
            host: profile.host.clone(),
            port: profile.port,
            username: profile.username.clone(),
            has_ssh_tunnel: profile.ssh_tunnel_connection_id.is_some(),
            has_secret: profile.has_secret,
            last_connected_at_ms: profile.last_connected_at_ms,
        }
    }
}

/// 新建或编辑连接配置的前端提交参数（非敏感部分）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveConnectionInput {
    /// 留空表示新建，有值表示更新。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 所属分组 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    /// 协议类型。
    pub kind: ConnectionKind,
    /// 连接名称。
    pub name: String,
    /// 环境标签。
    #[serde(default)]
    pub environment_tag: EnvironmentTag,
    /// 是否开启只读模式。
    #[serde(default)]
    pub read_only: bool,
    /// 目标主机。
    pub host: String,
    /// 目标端口。
    pub port: u16,
    /// 登录用户名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    /// 可选 SSH 隧道连接 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh_tunnel_connection_id: Option<String>,
    /// 协议专属非敏感扩展配置。
    pub options: ConnectionOptions,
}

/// 连接测试结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTestResult {
    /// 连通性测试是否成功。
    pub reachable: bool,
    /// 网络往返延迟（毫秒）。
    pub latency_ms: u64,
    /// 脱敏状态说明（如目标协议/版本或 TCP 探活信息）。
    pub summary: String,
}

/// 主题外观模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ThemeMode {
    /// 跟随 macOS 系统深浅色外观。
    #[default]
    System,
    /// 强制浅色。
    Light,
    /// 强制深色。
    Dark,
}

/// 全局应用设置结构体，对应 `_docs/reference/config-keys.md`。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// 主题外观模式。
    pub theme: ThemeMode,
    /// 界面基础字号（px，11~18）。
    pub ui_font_size: u8,
    /// 编辑器与终端等宽字体栈。
    pub editor_font_family: String,
    /// 编辑器与终端字号（px，11~22）。
    pub editor_font_size: u8,
    /// 启动时是否恢复上次静态标签页。
    pub restore_tabs_on_launch: bool,
    /// 本地滚动日志保留天数（1~30）。
    pub log_retention_days: u8,
    /// 是否对 `PROD` 连接强制开启危险语句二次确认。
    pub prod_safety_guard: bool,
    /// 是否开启严格 SSH `known_hosts` 指纹校验。
    pub strict_host_key_check: bool,
    /// JSON 默认格式化缩进空格数（2 或 4）。
    pub json_default_indent: u8,
    /// JSON 大文件模式切换阈值（字节，默认 2 MiB）。
    pub json_large_file_threshold_bytes: u64,
    /// 数据库默认分页行数上限。
    pub db_default_row_limit: u32,
    /// 数据库单次查询超时（毫秒）。
    pub db_query_timeout_ms: u64,
    /// SFTP 全局最大并发传输数。
    pub sftp_max_concurrent_transfers: u8,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            ui_font_size: 13,
            editor_font_family: "SF Mono, JetBrains Mono, Menlo, monospace".to_string(),
            editor_font_size: 13,
            restore_tabs_on_launch: false,
            log_retention_days: 7,
            prod_safety_guard: true,
            strict_host_key_check: true,
            json_default_indent: 2,
            json_large_file_threshold_bytes: 2 * 1024 * 1024,
            db_default_row_limit: 1000,
            db_query_timeout_ms: 30_000,
            sftp_max_concurrent_transfers: 3,
        }
    }
}

/// 局部更新应用设置的补丁结构体。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettingsPatch {
    /// 可选更新主题模式。
    pub theme: Option<ThemeMode>,
    /// 可选更新界面字号。
    pub ui_font_size: Option<u8>,
    /// 可选更新编辑器字体栈。
    pub editor_font_family: Option<String>,
    /// 可选更新编辑器字号。
    pub editor_font_size: Option<u8>,
    /// 可选更新启动恢复标签策略。
    pub restore_tabs_on_launch: Option<bool>,
    /// 可选更新日志保留天数。
    pub log_retention_days: Option<u8>,
    /// 可选更新生产护栏开关。
    pub prod_safety_guard: Option<bool>,
    /// 可选更新 SSH 指纹严格校验开关。
    pub strict_host_key_check: Option<bool>,
    /// 可选更新 JSON 缩进。
    pub json_default_indent: Option<u8>,
    /// 可选更新 JSON 大文件阈值。
    pub json_large_file_threshold_bytes: Option<u64>,
    /// 可选更新数据库默认行数上限。
    pub db_default_row_limit: Option<u32>,
    /// 可选更新数据库查询超时。
    pub db_query_timeout_ms: Option<u64>,
    /// 可选更新 SFTP 并发上限。
    pub sftp_max_concurrent_transfers: Option<u8>,
}

impl AppSettings {
    /// 将局部补丁合并并做合法范围校验。
    pub fn apply_patch(&mut self, patch: AppSettingsPatch) -> crate::AppResult<()> {
        if let Some(theme) = patch.theme {
            self.theme = theme;
        }
        if let Some(size) = patch.ui_font_size {
            if !(11..=18).contains(&size) {
                return Err(crate::AppError::validation("界面字号必须在 11~18 px 之间"));
            }
            self.ui_font_size = size;
        }
        if let Some(font) = patch.editor_font_family {
            if font.trim().is_empty() {
                return Err(crate::AppError::validation("等宽字体配置不能为空"));
            }
            self.editor_font_family = font.trim().to_string();
        }
        if let Some(size) = patch.editor_font_size {
            if !(11..=22).contains(&size) {
                return Err(crate::AppError::validation(
                    "编辑器字号必须在 11~22 px 之间",
                ));
            }
            self.editor_font_size = size;
        }
        if let Some(restore) = patch.restore_tabs_on_launch {
            self.restore_tabs_on_launch = restore;
        }
        if let Some(days) = patch.log_retention_days {
            if !(1..=30).contains(&days) {
                return Err(crate::AppError::validation(
                    "日志保留天数必须在 1~30 天之间",
                ));
            }
            self.log_retention_days = days;
        }
        if let Some(guard) = patch.prod_safety_guard {
            self.prod_safety_guard = guard;
        }
        if let Some(strict) = patch.strict_host_key_check {
            self.strict_host_key_check = strict;
        }
        if let Some(indent) = patch.json_default_indent {
            if indent != 2 && indent != 4 {
                return Err(crate::AppError::validation("JSON 默认缩进仅支持 2 或 4"));
            }
            self.json_default_indent = indent;
        }
        if let Some(threshold) = patch.json_large_file_threshold_bytes {
            if !(64 * 1024..=50 * 1024 * 1024).contains(&threshold) {
                return Err(crate::AppError::validation(
                    "JSON 大文件阈值需在 64 KiB ~ 50 MiB 之间",
                ));
            }
            self.json_large_file_threshold_bytes = threshold;
        }
        if let Some(limit) = patch.db_default_row_limit {
            if !(10..=100_000).contains(&limit) {
                return Err(crate::AppError::validation(
                    "数据库默认行数上限需在 10 ~ 100000 之间",
                ));
            }
            self.db_default_row_limit = limit;
        }
        if let Some(timeout) = patch.db_query_timeout_ms {
            if timeout > 600_000 {
                return Err(crate::AppError::validation(
                    "数据库查询超时不得超过 600000 ms",
                ));
            }
            self.db_query_timeout_ms = timeout;
        }
        if let Some(concurrency) = patch.sftp_max_concurrent_transfers {
            if !(1..=8).contains(&concurrency) {
                return Err(crate::AppError::validation(
                    "SFTP 最大并发传输数需在 1 ~ 8 之间",
                ));
            }
            self.sftp_max_concurrent_transfers = concurrency;
        }
        Ok(())
    }
}

/// 单个工作台标签页的静态可恢复快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabState {
    /// 标签页唯一 ID。
    pub id: String,
    /// 归属工具模块。
    pub module: ModuleId,
    /// 标签页展示标题。
    pub title: String,
    /// 关联的连接 ID（适用于 SSH/SFTP/Database/Redis）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    /// 环境标签快照（用于渲染红色 PROD 标识）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment_tag: Option<EnvironmentTag>,
    /// 是否固定标签。
    #[serde(default)]
    pub pinned: bool,
}

/// 工作台整体布局与打开标签页快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceLayout {
    /// 当前左侧激活的工具模块。
    pub active_module: ModuleId,
    /// 资源侧栏是否展开。
    pub sidebar_open: bool,
    /// 资源侧栏宽度（px）。
    pub sidebar_width: u16,
    /// 当前激活标签页 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_tab_id: Option<String>,
    /// 当前打开的全部标签页列表。
    pub tabs: Vec<TabState>,
}

impl Default for WorkspaceLayout {
    fn default() -> Self {
        let initial_tab = TabState {
            id: "tab-welcome-json".to_string(),
            module: ModuleId::Json,
            title: "JSON 格式化".to_string(),
            connection_id: None,
            environment_tag: None,
            pinned: false,
        };
        Self {
            active_module: ModuleId::Json,
            sidebar_open: true,
            sidebar_width: 260,
            active_tab_id: Some(initial_tab.id.clone()),
            tabs: vec![initial_tab],
        }
    }
}

/// 常用命令 / SQL / JSONPath 片段实体。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedSnippet {
    /// 片段唯一 ID（ULID）。
    pub id: String,
    /// 所属工具模块。
    pub module: ModuleId,
    /// 片段标题。
    pub title: String,
    /// 片段正文内容。
    pub content: String,
    /// 标签分类列表。
    pub tags: Vec<String>,
    /// 创建时间（Unix 毫秒）。
    pub created_at_ms: i64,
    /// 更新时间（Unix 毫秒）。
    pub updated_at_ms: i64,
}

/// 新建或更新常用片段入参。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnippetInput {
    /// 留空表示新建，有值表示更新。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// 所属工具模块。
    pub module: ModuleId,
    /// 片段标题。
    pub title: String,
    /// 片段正文。
    pub content: String,
    /// 标签列表。
    #[serde(default)]
    pub tags: Vec<String>,
}

/// 应用受管的 SSH `known_hosts` 主机指纹记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownHostRecord {
    /// 记录 ID。
    pub id: String,
    /// 主机地址。
    pub host: String,
    /// 端口号。
    pub port: u16,
    /// 公钥算法标识（如 `ssh-ed25519`）。
    pub algorithm: String,
    /// SHA-256 指纹字符串。
    pub fingerprint_sha256: String,
    /// 首次信任时间（Unix 毫秒）。
    pub first_seen_at_ms: i64,
    /// 最近校验通过时间（Unix 毫秒）。
    pub last_verified_at_ms: i64,
}

/// 远程连接会话生命周期状态机枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    /// 空闲未建立连接。
    #[default]
    Idle,
    /// 正在握手与认证。
    Connecting,
    /// 等待用户确认 SSH 主机指纹。
    VerifyingHostKey,
    /// 已连接就绪。
    Connected,
    /// 网络抖动正在重连。
    Reconnecting,
    /// 已主动断开。
    Disconnected,
    /// 建连或运行报错。
    Error,
}

/// SFTP 文件传输任务状态枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TransferState {
    /// 已入队等待并发槽位。
    #[default]
    Queued,
    /// 正在分块传输。
    Running,
    /// 已暂停。
    Paused,
    /// 传输完成且原子落盘。
    Completed,
    /// 传输失败。
    Failed,
    /// 已被用户取消。
    Canceled,
}

/// 前端启动时通过 `app_bootstrap` 一次性拉取的脱敏初始化快照。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapSnapshot {
    /// 应用版本号。
    pub app_version: String,
    /// 当前操作系统与架构摘要（如 `macos-aarch64`）。
    pub platform: String,
    /// 数据目录路径（供设置页只读展示）。
    pub data_dir: String,
    /// 日志目录路径（供诊断页只读展示）。
    pub log_dir: String,
    /// 全局应用设置。
    pub settings: AppSettings,
    /// 工作台布局快照。
    pub workspace: WorkspaceLayout,
    /// 连接分组列表。
    pub groups: Vec<ConnectionGroup>,
    /// 脱敏连接摘要列表（零明文凭据）。
    pub connections: Vec<ConnectionSummary>,
    /// 常用片段列表。
    pub snippets: Vec<SavedSnippet>,
}

/// 导出文件结果概要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFileResult {
    /// 导出目标路径。
    pub file_path: String,
    /// 导出记录数量或日志条目数。
    pub count: usize,
    /// 导出文件字节大小。
    pub size_bytes: u64,
}

/// 本地脱敏查询/命令执行历史记录（对应 SQLite `query_history` 表）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryHistoryItem {
    /// 历史记录主键。
    pub id: String,
    /// 所属连接 ID（可选）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connection_id: Option<String>,
    /// 所属模块（`DATABASE` / `REDIS`）。
    pub module: ModuleId,
    /// 执行时的数据库名或 Redis DB 编号文本。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database_name: Option<String>,
    /// 脱敏后的语句或命令正文。
    pub statement: String,
    /// 执行状态（`SUCCESS` / `FAILED` / `CANCELED`）。
    pub status: String,
    /// 耗时（毫秒）。
    pub duration_ms: u64,
    /// 返回行数或影响行数。
    pub row_count: u64,
    /// 执行时间戳（UTC 毫秒）。
    pub executed_at_ms: i64,
}

/// 写入一条脱敏查询历史记录的入参。
#[derive(Debug, Clone)]
pub struct RecordQueryHistoryInput {
    /// 所属连接 ID。
    pub connection_id: Option<String>,
    /// 所属模块。
    pub module: ModuleId,
    /// 执行时的数据库名。
    pub database_name: Option<String>,
    /// 原始语句（仓储层会自动脱敏并截断）。
    pub statement: String,
    /// 执行状态。
    pub status: String,
    /// 执行耗时（毫秒）。
    pub duration_ms: u64,
    /// 行数统计。
    pub row_count: u64,
}
