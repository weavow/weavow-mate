//! `wa-db` 跨 IPC 领域 DTO 与查询结果模型（严格零 `tauri` 依赖）。

use serde::{Deserialize, Serialize};
use wa_core::EnvironmentTag;

/// 数据库引擎类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbEngineKind {
    /// MySQL / MariaDB。
    Mysql,
    /// PostgreSQL。
    Postgresql,
}

/// 已建立的数据库连接会话摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbSessionInfo {
    /// 数据库会话 ID。
    pub session_id: String,
    /// 关联连接配置 ID。
    pub connection_id: String,
    /// 连接显示名称。
    pub connection_name: String,
    /// 数据库类型。
    pub kind: DbEngineKind,
    /// 远端主机（用于界面展示，脱敏）。
    pub host: String,
    /// 远端端口。
    pub port: u16,
    /// 当前默认或选中的数据库名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_database: Option<String>,
    /// PostgreSQL 默认 Schema（MySQL 为 `None`）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_schema: Option<String>,
    /// 环境标签（`DEV` / `STAGING` / `PROD`）。
    pub environment_tag: EnvironmentTag,
    /// 是否启用只读保护。
    pub read_only: bool,
    /// 是否经 SSH 隧道连接。
    pub via_ssh_tunnel: bool,
    /// 服务端版本号摘要。
    pub server_version: String,
}

/// 数据库对象元数据懒加载范围。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbMetadataScope {
    /// 列出全部数据库。
    Databases,
    /// 列出指定数据库下的 Schema（PostgreSQL）。
    Schemas,
    /// 列出指定库/Schema 下的表与视图。
    Tables,
    /// 列出指定表的列定义。
    Columns,
    /// 列出指定表的索引定义。
    Indexes,
    /// 查询指定表的建表 DDL。
    TableDdl,
}

/// 元数据懒加载定位目标。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbMetadataTarget {
    /// 目标数据库名。
    #[serde(default)]
    pub database: Option<String>,
    /// 目标 Schema（PostgreSQL 默认 `public`）。
    #[serde(default)]
    pub schema: Option<String>,
    /// 目标表名。
    #[serde(default)]
    pub table: Option<String>,
}

/// 元数据树节点或结构条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbMetadataNode {
    /// 节点类型（`DATABASE` / `SCHEMA` / `TABLE` / `VIEW` / `COLUMN` / `INDEX` / `DDL`）。
    pub kind: String,
    /// 节点名称。
    pub name: String,
    /// 所属数据库名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// 所属 Schema 名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    /// 数据类型或索引类型描述。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_type: Option<String>,
    /// 列是否允许为空。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nullable: Option<bool>,
    /// 是否主键列或主键索引。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_primary_key: Option<bool>,
    /// 列默认值表达式。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    /// 附加说明（如自增、索引列清单等）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
    /// 表或列注释。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// 建表 DDL 正文（仅 `TABLE_DDL` 返回）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ddl: Option<String>,
}

/// SQL 查询结果列元信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbColumnMeta {
    /// 列名或别名。
    pub name: String,
    /// 数据库原生类型名称（如 `BIGINT`、`DECIMAL`、`jsonb`）。
    pub type_name: String,
}

/// SQL 执行结果集（单元格均以精确字符串表达，`None` 表示 SQL `NULL`，严禁丢精度）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbQueryResult {
    /// 本次查询唯一 ID（供取消查询与结果导出引用）。
    pub query_id: String,
    /// 结果列定义。
    pub columns: Vec<DbColumnMeta>,
    /// 结果行数据（每行为与 `columns` 对齐的 `Option<String>`）。
    pub rows: Vec<Vec<Option<String>>>,
    /// 返回的行数。
    pub row_count: usize,
    /// 写操作影响行数（如 `UPDATE`/`DELETE`/`INSERT`）。
    pub affected_rows: u64,
    /// 是否触发最大返回行数保护而被截断。
    pub truncated: bool,
    /// 执行耗时（毫秒）。
    pub execution_ms: u64,
    /// 识别出的首关键字语句类型（如 `SELECT`、`UPDATE`）。
    pub statement_type: String,
    /// 本次执行所在数据库名。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// 补充执行回执说明。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// 查询结果导出格式枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DbExportFormat {
    /// RFC 4180 CSV。
    Csv,
    /// JSON 对象数组。
    Json,
    /// SQL `INSERT INTO ... VALUES ...;` 脚本。
    SqlInsert,
}

/// 查询结果导出完成回执。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DbExportResult {
    /// 导出行数。
    pub rows_exported: usize,
    /// 目标文件路径。
    pub file_path: String,
    /// 写入文件字节数。
    pub size_bytes: u64,
}
