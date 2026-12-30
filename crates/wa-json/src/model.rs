//! `wa-json` 跨 IPC 领域模型与 DTO 定义（全量 `camelCase`）。

use serde::{Deserialize, Serialize};

/// JSON 节点值类型枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JsonNodeKind {
    /// 对象 `{ ... }`。
    Object,
    /// 数组 `[ ... ]`。
    Array,
    /// 字符串 `"..."`。
    String,
    /// 数值（整数/浮点，预览保留完整精度字符串）。
    Number,
    /// 布尔值 `true` / `false`。
    Bool,
    /// 空值 `null`。
    Null,
}

/// 打开或解析 JSON 文档后的元信息摘要。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonDocumentMeta {
    /// Rust 内存文档池唯一标识。
    pub document_id: String,
    /// 所属工作台标签页 ID。
    pub tab_id: String,
    /// 原始文本字节长度。
    pub byte_len: usize,
    /// 总节点数（含容器与叶子节点）。
    pub node_count: usize,
    /// 最大嵌套深度。
    pub max_depth: usize,
    /// 根节点类型。
    pub root_kind: JsonNodeKind,
    /// 是否达到大文件阈值并建议切换至虚拟树浏览模式。
    pub is_large_mode: bool,
    /// 来源本地文件路径（文本粘贴时为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_path: Option<String>,
}

/// 格式化与文本转换模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JsonFormatMode {
    /// 美化缩进输出。
    Pretty,
    /// 单行压缩输出。
    Minify,
    /// 转义为 JSON 字符串字面量（便于塞入字段或日志）。
    Escape,
    /// 去除外层转义还原原始 JSON 文本。
    Unescape,
}

/// 格式化文本的分页行窗口结果（大文件防爆 IPC）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonTextChunk {
    /// 当前窗口的文本内容。
    pub content: String,
    /// 全文总行数。
    pub total_lines: usize,
    /// 全文总字节数。
    pub total_bytes: usize,
    /// 本次返回起始行号（0-based）。
    pub line_offset: usize,
    /// 本次返回实际行数。
    pub returned_lines: usize,
    /// 是否被行窗口截断。
    pub truncated: bool,
}

/// 虚拟树中的单行展示节点。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonTreeRow {
    /// 节点标准路径（如 `$.users[0].name`）。
    pub path: String,
    /// 当前节点键名或数组索引标签（根节点为 `$`）。
    pub key: String,
    /// 节点值类型。
    pub kind: JsonNodeKind,
    /// 嵌套层级（根为 0）。
    pub depth: usize,
    /// 容器直接子节点数量（叶子节点为 0）。
    pub child_count: usize,
    /// 是否可展开（对象或数组且非空）。
    pub expandable: bool,
    /// 当前是否处于展开态。
    pub expanded: bool,
    /// 节点预览文本（对大字符串截断，对 64 位整数保留原样不丢精度）。
    pub preview: String,
}

/// 虚拟树视口切片返回结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonTreeSlice {
    /// 当前展开状态下可见树总行数。
    pub total_visible: usize,
    /// 本次请求起始偏移。
    pub offset: usize,
    /// 本次视口内节点行列表。
    pub items: Vec<JsonTreeRow>,
}

/// 检索模式枚举。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JsonQueryMode {
    /// 大小写不敏感全文关键词检索（键名与值）。
    Text,
    /// 标准 JSONPath 表达式求值。
    Jsonpath,
}

/// 匹配命中类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JsonMatchKind {
    /// 命中对象键名。
    Key,
    /// 命中叶子值文本。
    Value,
    /// 命中 JSONPath 表达式结果节点。
    Path,
}

/// 单条检索命中项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonQueryMatch {
    /// 命中节点标准 JSONPath。
    pub path: String,
    /// 节点键名或索引。
    pub key: String,
    /// 节点值类型。
    pub kind: JsonNodeKind,
    /// 命中方式。
    pub match_kind: JsonMatchKind,
    /// 节点预览文案。
    pub preview: String,
    /// 从根到父节点的展开路径列表（点击结果时自动展开树）。
    pub ancestor_paths: Vec<String>,
}

/// 检索 / JSONPath 执行结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonQueryResult {
    /// 总命中条数（若超过 limit 则记录截断前总量）。
    pub total_matches: usize,
    /// 是否触发 limit 截断。
    pub truncated: bool,
    /// 命中明细列表。
    pub matches: Vec<JsonQueryMatch>,
}

/// JSON 结构化 Diff 差异类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum JsonDiffKind {
    /// 右侧新增字段或数组元素。
    Added,
    /// 右侧删除字段或数组元素。
    Removed,
    /// 同类型值发生变更。
    Changed,
    /// 节点类型发生变化（例如字符串变为数字或对象）。
    TypeChanged,
}

/// 单条结构化 Diff 差异记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonDiffItem {
    /// 发生差异的标准 JSONPath。
    pub path: String,
    /// 差异类型。
    pub kind: JsonDiffKind,
    /// 左侧值预览。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub left_preview: Option<String>,
    /// 右侧值预览。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub right_preview: Option<String>,
}

/// JSON 双栏 Diff 汇总结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JsonDiffSummary {
    /// 新增数量。
    pub added: usize,
    /// 删除数量。
    pub removed: usize,
    /// 值变更数量。
    pub changed: usize,
    /// 类型变更数量。
    pub type_changed: usize,
    /// 未变化叶子节点统计。
    pub unchanged: usize,
    /// 差异明细列表（上限截断保护）。
    pub items: Vec<JsonDiffItem>,
    /// 是否因差异条目过多而截断。
    pub truncated: bool,
}
