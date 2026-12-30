/**
 * Tauri IPC 强类型契约定义（严格对齐 `crates/wa-core` 与 `_docs/reference/ipc-commands.md`）。
 */

export type ModuleId =
  | "JSON"
  | "SSH"
  | "SFTP"
  | "DATABASE"
  | "REDIS"
  | "ELASTICSEARCH"
  | "KAFKA"
  | "DEVTOOLS";

export type ConnectionKind =
  | "SSH"
  | "MYSQL"
  | "POSTGRESQL"
  | "REDIS"
  | "ELASTICSEARCH"
  | "KAFKA";

export type GroupKind =
  | "ALL"
  | "SSH"
  | "MYSQL"
  | "POSTGRESQL"
  | "REDIS"
  | "ELASTICSEARCH"
  | "KAFKA";

export type EnvironmentTag = "DEV" | "STAGING" | "PROD";

export type ThemeMode = "SYSTEM" | "LIGHT" | "DARK";

export type SshAuthMethod = "PASSWORD" | "PRIVATE_KEY" | "AGENT";

export type TlsMode = "DISABLED" | "REQUIRED" | "VERIFY_FULL" | "INSECURE_SKIP_VERIFY";

export type RedisTopology = "STANDALONE" | "SENTINEL" | "CLUSTER";

export type EsAuthMethod = "NONE" | "BASIC" | "API_KEY" | "BEARER";

export type KafkaSaslMechanism = "NONE" | "PLAIN" | "SCRAM_SHA256" | "SCRAM_SHA512";

export type ErrorCategory =
  | "VALIDATION_ERROR"
  | "AUTH_OR_SECRET_ERROR"
  | "CONNECTION_ERROR"
  | "PROTOCOL_OR_QUERY_ERROR"
  | "FS_OR_STORAGE_ERROR"
  | "SAFETY_BLOCKED"
  | "CANCELED_OR_TIMEOUT"
  | "INTERNAL_ERROR";

export interface IpcErrorPayload {
  code: string;
  category: ErrorCategory;
  retryable: boolean;
  message: string;
  details?: Record<string, unknown>;
}

export interface SshOptions {
  kind: "SSH";
  authMethod: SshAuthMethod;
  privateKeyPath?: string;
  jumpHostConnectionId?: string;
  termType?: string;
  keepaliveIntervalSec?: number;
}

export interface MysqlOptions {
  kind: "MYSQL";
  defaultDatabase?: string;
  tlsMode: TlsMode;
  caCertPath?: string;
}

export interface PostgresOptions {
  kind: "POSTGRESQL";
  defaultDatabase?: string;
  defaultSchema?: string;
  tlsMode: TlsMode;
  caCertPath?: string;
}

export interface RedisOptions {
  kind: "REDIS";
  dbIndex: number;
  topology: RedisTopology;
  tlsMode: TlsMode;
  keyDelimiter?: string;
}

export interface ElasticsearchOptions {
  kind: "ELASTICSEARCH";
  authMethod: EsAuthMethod;
  tlsMode: TlsMode;
  basePath?: string;
  caCertPath?: string;
  requestTimeoutMs?: number;
}

export interface KafkaOptions {
  kind: "KAFKA";
  bootstrapServers?: string;
  saslMechanism: KafkaSaslMechanism;
  tlsMode: TlsMode;
  caCertPath?: string;
  clientId?: string;
  requestTimeoutMs?: number;
}

export type ConnectionOptions =
  | SshOptions
  | MysqlOptions
  | PostgresOptions
  | RedisOptions
  | ElasticsearchOptions
  | KafkaOptions;

export interface ConnectionGroup {
  id: string;
  kind: GroupKind;
  parentId?: string;
  name: string;
  sortOrder: number;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface SaveGroupInput {
  id?: string;
  kind: GroupKind;
  parentId?: string;
  name: string;
  sortOrder?: number;
}

export interface ConnectionSummary {
  id: string;
  groupId?: string;
  kind: ConnectionKind;
  name: string;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  host: string;
  port: number;
  username?: string;
  hasSshTunnel: boolean;
  hasSecret: boolean;
  lastConnectedAtMs?: number;
}

export interface ConnectionProfile {
  id: string;
  groupId?: string;
  kind: ConnectionKind;
  name: string;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  host: string;
  port: number;
  username?: string;
  sshTunnelConnectionId?: string;
  options: ConnectionOptions;
  secretRefs: Record<string, string>;
  hasSecret: boolean;
  lastConnectedAtMs?: number;
  createdAtMs: number;
  updatedAtMs: number;
}

export interface SaveConnectionInput {
  id?: string;
  groupId?: string;
  kind: ConnectionKind;
  name: string;
  environmentTag: EnvironmentTag;
  readOnly: boolean;
  host: string;
  port: number;
  username?: string;
  sshTunnelConnectionId?: string;
  options: ConnectionOptions;
}

export interface ConnectionTestResult {
  reachable: boolean;
  latencyMs: number;
  summary: string;
}

export interface AppSettings {
  theme: ThemeMode;
  uiFontSize: number;
  editorFontFamily: string;
  editorFontSize: number;
  restoreTabsOnLaunch: boolean;
  logRetentionDays: number;
  prodSafetyGuard: boolean;
  strictHostKeyCheck: boolean;
  jsonDefaultIndent: number;
  jsonLargeFileThresholdBytes: number;
  dbDefaultRowLimit: number;
  dbQueryTimeoutMs: number;
  sftpMaxConcurrentTransfers: number;
}

export type AppSettingsPatch = Partial<AppSettings>;

export interface TabState {
  id: string;
  module: ModuleId;
  title: string;
  connectionId?: string;
  environmentTag?: EnvironmentTag;
  pinned?: boolean;
}

export interface WorkspaceLayout {
  activeModule: ModuleId;
  sidebarOpen: boolean;
  sidebarWidth: number;
  activeTabId?: string;
  tabs: TabState[];
}

export interface SavedSnippet {
  id: string;
  module: ModuleId;
  title: string;
  content: string;
  tags: string[];
  createdAtMs: number;
  updatedAtMs: number;
}

export interface SaveSnippetInput {
  id?: string;
  module: ModuleId;
  title: string;
  content: string;
  tags?: string[];
}

export interface BootstrapSnapshot {
  appVersion: string;
  platform: string;
  dataDir: string;
  logDir: string;
  settings: AppSettings;
  workspace: WorkspaceLayout;
  groups: ConnectionGroup[];
  connections: ConnectionSummary[];
  snippets: SavedSnippet[];
}

export interface ExportFileResult {
  filePath: string;
  count: number;
  sizeBytes: number;
}

export interface ModuleDescriptor {
  id: ModuleId;
  label: string;
  shortLabel: string;
  shortcut: string;
  milestone: string;
  description: string;
  capabilities: string[];
  connectionKinds: ConnectionKind[];
}

/** 六大工具模块注册清单（驱动侧栏导航、命令面板与模块占位视图）。 */
export const MODULE_REGISTRY: ModuleDescriptor[] = [
  {
    id: "JSON",
    label: "JSON 格式化与阅读",
    shortLabel: "JSON",
    shortcut: "⌘1",
    milestone: "M1a",
    description: "面向超大 JSON 的增量索引树、格式化/压缩/转义、JSONPath 检索与双栏 Diff。",
    capabilities: [
      "Rust 字节偏移索引（20MB+ 文件不卡顿）",
      "语法错误精准行列定位与一键折叠",
      "JSONPath 查询与双栏结构 Diff",
      "100% 本地离线解析，敏感报文零外泄",
    ],
    connectionKinds: [],
  },
  {
    id: "SSH",
    label: "SSH 终端管理",
    shortLabel: "SSH",
    shortcut: "⌘2",
    milestone: "M1b",
    description: "基于纯 Rust russh 与 xterm.js 的多标签交互终端，支持跳板机与端口转发。",
    capabilities: [
      "多标签 PTY 终端与微批输出防雪崩",
      "密码 / 私钥 / macOS ssh-agent 认证",
      "ProxyJump 多跳堡垒机与本地端口转发",
      "严格 known_hosts 主机指纹核验",
    ],
    connectionKinds: ["SSH"],
  },
  {
    id: "SFTP",
    label: "SFTP 文件管理",
    shortLabel: "SFTP",
    shortcut: "⌘3",
    milestone: "M1b",
    description: "支持从活跃 SSH 会话一键联动打开的远程文件管理器与队列传输引擎。",
    capabilities: [
      "复用已认证 SSH 会话免二次登录",
      "并发限流上传下载队列（暂停/取消/进度）",
      "防路径穿越校验与 .part 原子落盘",
      "远端小文本配置快捷阅读与编辑",
    ],
    connectionKinds: ["SSH"],
  },
  {
    id: "DATABASE",
    label: "数据库客户端",
    shortLabel: "数据库",
    shortcut: "⌘4",
    milestone: "M1c",
    description: "首期原生支持 MySQL / MariaDB 与 PostgreSQL，内置 SSH 隧道与生产护栏。",
    capabilities: [
      "库/Schema/表/索引懒加载对象树",
      "CodeMirror 6 SQL 编辑器与查询主动取消",
      "万行虚拟结果表（BIGINT/DECIMAL 零精度丢失）",
      "只读模式与 PROD 高危语句二次确认护栏",
    ],
    connectionKinds: ["MYSQL", "POSTGRESQL"],
  },
  {
    id: "REDIS",
    label: "Redis 可视化",
    shortLabel: "Redis",
    shortcut: "⌘5",
    milestone: "M1c",
    description: "基于 SCAN 的命名空间树浏览、常见数据结构与 TTL 编辑以及内置 CLI。",
    capabilities: [
      "SCAN 渐进扫描（默认规避 KEYS * 阻塞）",
      "String/Hash/List/Set/ZSet 可视化编辑",
      "TLS 与 SSH 隧道穿透连接",
      "PROD 高危命令（FLUSHALL/FLUSHDB）二次拦截",
    ],
    connectionKinds: ["REDIS"],
  },
  {
    id: "ELASTICSEARCH",
    label: "Elasticsearch 控制台",
    shortLabel: "ES",
    shortcut: "⌘6",
    milestone: "M1d",
    description: "类 Chrome es-client 的集群概览、索引管理、可视化数据浏览与 REST/DSL 开发者控制台。",
    capabilities: [
      "集群健康状态、分片分布与节点资源概览",
      "索引列表/Mapping/Settings/别名与生命周期操作",
      "可视化字段条件数据浏览（表格/JSON 双视图）",
      "REST/DSL 控制台、SSH 隧道穿透与 PROD 护栏",
    ],
    connectionKinds: ["ELASTICSEARCH"],
  },
  {
    id: "KAFKA",
    label: "Kafka 客户端",
    shortLabel: "Kafka",
    shortcut: "⌘7",
    milestone: "M1e",
    description: "纯 Rust Kafka 可视化客户端，覆盖集群 Broker、Topics 管理、消息浏览/生产与消费组 Lag 监控。",
    capabilities: [
      "集群 Broker 拓扑、Controller 与分区健康统计",
      "Topics 分区水位、配置项检视及新建/删除管理",
      "多模式消息浏览（最新/最早/Offset/时间戳）与 JSON 工具联动",
      "消息发送、消费组 Lag 实时监控、SSH 隧道与 PROD 护栏",
    ],
    connectionKinds: ["KAFKA"],
  },
  {
    id: "DEVTOOLS",
    label: "开发小工具箱",
    shortLabel: "工具箱",
    shortcut: "⌘8",
    milestone: "M1a",
    description: "100% 本地离线的高频开发计算工具集合，告别不可信的在线编解码网页。",
    capabilities: [
      "时间戳与多时区日期互转",
      "Base64 / URL / Unicode / Hex 编解码",
      "JWT 本地解析与签名验证",
      "安全超时正则测试、UUID/Hash 与文本 Diff",
    ],
    connectionKinds: [],
  },
];

export const MODULE_MAP: Record<ModuleId, ModuleDescriptor> = MODULE_REGISTRY.reduce(
  (acc, item) => {
    acc[item.id] = item;
    return acc;
  },
  {} as Record<ModuleId, ModuleDescriptor>,
);
