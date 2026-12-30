//! `wa-json` 是 JSON 格式化、大文件增量索引、JSONPath 检索与结构化 Diff 引擎（Level 1）。
//!
//! 严禁依赖 `tauri`。通过文档池按 `documentId` 管理打开中的大 JSON 索引，
//! 标签关闭或应用退出时主动释放内存。

#![forbid(unsafe_code)]

pub mod diff;
pub mod indexer;
pub mod jsonpath;
pub mod model;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::RwLock;
use serde_json::Value;
use wa_core::{new_id, AppError, AppResult, ErrorCode, SessionLifecycle};

pub use diff::diff_json_values;
pub use indexer::IndexedDocument;
pub use jsonpath::evaluate_jsonpath;
pub use model::*;

/// 默认单文档最大打开文件大小上限（200 MiB）。
pub const DEFAULT_MAX_OPEN_FILE_BYTES: u64 = 200 * 1024 * 1024;

/// 默认进入大文件虚拟树模式的阈值（2 MiB）。
pub const DEFAULT_LARGE_FILE_THRESHOLD_BYTES: u64 = 2 * 1024 * 1024;

/// JSON 内存文档池管理器（线程安全）。
#[derive(Default)]
pub struct JsonEngineManager {
    docs: RwLock<HashMap<String, Arc<IndexedDocument>>>,
    tab_to_doc: RwLock<HashMap<String, String>>,
}

impl JsonEngineManager {
    /// 创建空的 JSON 引擎管理器。
    pub fn new() -> Self {
        Self::default()
    }

    /// 解析并索引文本 JSON，同一 `tab_id` 重复打开时自动释放旧文档索引。
    pub fn open_text(
        &self,
        content: String,
        tab_id: String,
        large_threshold_bytes: u64,
    ) -> AppResult<JsonDocumentMeta> {
        let doc = Arc::new(IndexedDocument::parse(content, None)?);
        Ok(self.register_document(doc, tab_id, large_threshold_bytes))
    }

    /// 流式校验大小上限后读取本地 JSON 文件并构建索引。
    pub fn open_file(
        &self,
        file_path: &Path,
        tab_id: String,
        large_threshold_bytes: u64,
        max_open_file_bytes: u64,
    ) -> AppResult<JsonDocumentMeta> {
        let meta = fs::metadata(file_path).map_err(|err| {
            AppError::new(
                ErrorCode::WaFsIoError,
                format!("无法读取文件信息（{}）：{err}", file_path.display()),
            )
        })?;
        let limit = if max_open_file_bytes == 0 {
            DEFAULT_MAX_OPEN_FILE_BYTES
        } else {
            max_open_file_bytes
        };
        if meta.len() > limit {
            return Err(AppError::new(
                ErrorCode::WaJsonFileTooLarge,
                format!(
                    "JSON 文件大小（{} MiB）超过安全打开上限（{} MiB）",
                    meta.len() / (1024 * 1024),
                    limit / (1024 * 1024)
                ),
            ));
        }

        let content = fs::read_to_string(file_path).map_err(|err| {
            AppError::new(
                ErrorCode::WaFsIoError,
                format!("读取 JSON 文件失败（{}）：{err}", file_path.display()),
            )
        })?;
        let doc = Arc::new(IndexedDocument::parse(
            content,
            Some(file_path.display().to_string()),
        )?);
        Ok(self.register_document(doc, tab_id, large_threshold_bytes))
    }

    /// 显式释放指定 `document_id` 的内存索引。
    pub fn close_document(&self, document_id: &str) {
        self.docs.write().remove(document_id);
        self.tab_to_doc
            .write()
            .retain(|_, doc_id| doc_id != document_id);
    }

    /// 按标签页释放关联文档索引。
    pub fn close_tab(&self, tab_id: &str) {
        if let Some(doc_id) = self.tab_to_doc.write().remove(tab_id) {
            self.docs.write().remove(&doc_id);
        }
    }

    /// 获取文档句柄引用。
    pub fn get_document(&self, document_id: &str) -> AppResult<Arc<IndexedDocument>> {
        self.docs
            .read()
            .get(document_id)
            .cloned()
            .ok_or_else(|| AppError::new(ErrorCode::WaSessionNotFound, "JSON 文档不存在或已关闭"))
    }

    /// 对已打开文档执行格式化、压缩、键排序或转义/去转义，支持行窗口分页返回。
    pub fn format_document(
        &self,
        document_id: &str,
        mode: JsonFormatMode,
        indent: u8,
        sort_keys: bool,
        line_offset: usize,
        line_limit: usize,
    ) -> AppResult<JsonTextChunk> {
        let doc = self.get_document(document_id)?;
        let full_text = format_value_or_raw(&doc.value, &doc.raw_text, mode, indent, sort_keys)?;
        Ok(slice_text_chunk(&full_text, line_offset, line_limit))
    }

    /// 直接对原始文本执行转义/去转义或格式化（用于“去转义尚未合法的 JSON 串”等快捷操作）。
    pub fn transform_raw_text(
        raw_text: &str,
        mode: JsonFormatMode,
        indent: u8,
        sort_keys: bool,
    ) -> AppResult<String> {
        match mode {
            JsonFormatMode::Escape => serde_json::to_string(raw_text)
                .map_err(|err| AppError::internal(format!("JSON 转义失败：{err}"))),
            JsonFormatMode::Unescape => unescape_json_text(raw_text),
            JsonFormatMode::Pretty | JsonFormatMode::Minify => {
                let doc = IndexedDocument::parse(raw_text.to_string(), None)?;
                format_value_or_raw(&doc.value, &doc.raw_text, mode, indent, sort_keys)
            }
        }
    }

    /// 查询虚拟树视口可见节点切片。
    pub fn tree_slice(
        &self,
        document_id: &str,
        expanded_paths: &[String],
        offset: usize,
        limit: usize,
    ) -> AppResult<JsonTreeSlice> {
        let doc = self.get_document(document_id)?;
        let expanded_set: HashSet<String> = expanded_paths.iter().cloned().collect();
        Ok(doc.slice_tree(&expanded_set, offset, limit))
    }

    /// 返回最多 `max_count` 个可展开路径，便于一键展开。
    pub fn expandable_paths(&self, document_id: &str, max_count: usize) -> AppResult<Vec<String>> {
        let doc = self.get_document(document_id)?;
        Ok(doc.collect_expandable_paths(max_count.clamp(1, 10_000)))
    }

    /// 在文档上执行全文搜索或 JSONPath 查询。
    pub fn query(
        &self,
        document_id: &str,
        mode: JsonQueryMode,
        expression: &str,
        limit: usize,
    ) -> AppResult<JsonQueryResult> {
        let doc = self.get_document(document_id)?;
        match mode {
            JsonQueryMode::Text => Ok(doc.search_text(expression, limit)),
            JsonQueryMode::Jsonpath => evaluate_jsonpath(&doc.value, expression, limit),
        }
    }

    /// 对比两份 JSON（支持传入 `documentId` 或原始文本，左右任意组合）。
    pub fn diff(
        &self,
        left_document_id: Option<&str>,
        left_text: Option<&str>,
        right_document_id: Option<&str>,
        right_text: Option<&str>,
        ignore_key_order: bool,
    ) -> AppResult<JsonDiffSummary> {
        let left_val = self.resolve_diff_side(left_document_id, left_text, "左侧")?;
        let right_val = self.resolve_diff_side(right_document_id, right_text, "右侧")?;
        Ok(diff_json_values(&left_val, &right_val, ignore_key_order))
    }

    fn resolve_diff_side(
        &self,
        doc_id: Option<&str>,
        raw_text: Option<&str>,
        label: &str,
    ) -> AppResult<Value> {
        if let Some(id) = doc_id.filter(|s| !s.trim().is_empty()) {
            let doc = self.get_document(id)?;
            return Ok(doc.value.clone());
        }
        if let Some(txt) = raw_text {
            let parsed = IndexedDocument::parse(txt.to_string(), None)?;
            return Ok(parsed.value);
        }
        Err(AppError::validation(format!(
            "请提供{label} JSON 文档或文本内容"
        )))
    }

    fn register_document(
        &self,
        doc: Arc<IndexedDocument>,
        tab_id: String,
        large_threshold_bytes: u64,
    ) -> JsonDocumentMeta {
        let document_id = format!("jdoc_{}", new_id());
        let threshold = if large_threshold_bytes == 0 {
            DEFAULT_LARGE_FILE_THRESHOLD_BYTES
        } else {
            large_threshold_bytes
        };

        // 替换同一标签页既有文档，防止反复粘贴造成内存累积。
        if let Some(old_id) = self
            .tab_to_doc
            .write()
            .insert(tab_id.clone(), document_id.clone())
        {
            self.docs.write().remove(&old_id);
        }
        self.docs
            .write()
            .insert(document_id.clone(), Arc::clone(&doc));

        JsonDocumentMeta {
            document_id,
            tab_id,
            byte_len: doc.byte_len,
            node_count: doc.nodes.len(),
            max_depth: doc.max_depth,
            root_kind: doc.root_kind(),
            is_large_mode: (doc.byte_len as u64) >= threshold,
            source_path: doc.source_path.clone(),
        }
    }
}

#[async_trait]
impl SessionLifecycle for JsonEngineManager {
    fn module_name(&self) -> &'static str {
        "json"
    }

    fn active_count(&self) -> usize {
        self.docs.read().len()
    }

    async fn shutdown_all(&self) {
        self.docs.write().clear();
        self.tab_to_doc.write().clear();
    }
}

fn format_value_or_raw(
    value: &Value,
    raw_text: &str,
    mode: JsonFormatMode,
    indent: u8,
    sort_keys: bool,
) -> AppResult<String> {
    let target_val = if sort_keys {
        Some(sort_json_keys(value))
    } else {
        None
    };
    let effective = target_val.as_ref().unwrap_or(value);

    match mode {
        JsonFormatMode::Pretty => {
            let spaces = if indent == 4 {
                b"    ".as_slice()
            } else {
                b"  ".as_slice()
            };
            let formatter = serde_json::ser::PrettyFormatter::with_indent(spaces);
            let mut buf = Vec::new();
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, formatter);
            serde::Serialize::serialize(effective, &mut ser)
                .map_err(|err| AppError::internal(format!("JSON 格式化失败：{err}")))?;
            String::from_utf8(buf)
                .map_err(|err| AppError::internal(format!("格式化输出编码异常：{err}")))
        }
        JsonFormatMode::Minify => serde_json::to_string(effective)
            .map_err(|err| AppError::internal(format!("JSON 压缩失败：{err}"))),
        JsonFormatMode::Escape => {
            let compact = serde_json::to_string(effective)
                .map_err(|err| AppError::internal(format!("JSON 序列化失败：{err}")))?;
            serde_json::to_string(&compact)
                .map_err(|err| AppError::internal(format!("JSON 转义失败：{err}")))
        }
        JsonFormatMode::Unescape => unescape_json_text(raw_text),
    }
}

/// 去除 JSON 字符串转义：支持标准带双引号的转义 JSON 串以及裸转义片段 `{\"a\":1}`。
fn unescape_json_text(raw: &str) -> AppResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if let Ok(Value::String(unescaped)) = serde_json::from_str::<Value>(trimmed) {
        return Ok(unescaped);
    }
    let wrapped = format!("\"{trimmed}\"");
    if let Ok(Value::String(unescaped)) = serde_json::from_str::<Value>(&wrapped) {
        return Ok(unescaped);
    }
    Err(AppError::new(
        ErrorCode::WaJsonSyntaxError,
        "当前文本不是合法的 JSON 转义字符串，无法执行去转义",
    ))
}

/// 按字典序排序全部对象键（受最大深度保护，避免恶意深嵌套）。
fn sort_json_keys(val: &Value) -> Value {
    sort_json_keys_bounded(val, 0)
}

fn sort_json_keys_bounded(val: &Value, depth: usize) -> Value {
    if depth > 128 {
        return val.clone();
    }
    match val {
        Value::Object(map) => {
            let mut sorted: BTreeMap<String, Value> = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.clone(), sort_json_keys_bounded(v, depth + 1));
            }
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k, v);
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(
            arr.iter()
                .map(|v| sort_json_keys_bounded(v, depth + 1))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn slice_text_chunk(full: &str, line_offset: usize, line_limit: usize) -> JsonTextChunk {
    let total_bytes = full.len();
    let lines: Vec<&str> = full.split('\n').collect();
    let total_lines = lines.len();

    if line_limit == 0 || (line_offset == 0 && total_lines <= line_limit) {
        return JsonTextChunk {
            content: full.to_string(),
            total_lines,
            total_bytes,
            line_offset: 0,
            returned_lines: total_lines,
            truncated: false,
        };
    }

    let start = line_offset.min(total_lines);
    let end = (start + line_limit).min(total_lines);
    let sliced = lines[start..end].join("\n");
    JsonTextChunk {
        content: sliced,
        total_lines,
        total_bytes,
        line_offset: start,
        returned_lines: end - start,
        truncated: end < total_lines || start > 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_parse_tree_slice_and_syntax_error_location() -> Result<(), Box<dyn std::error::Error>> {
        let mgr = JsonEngineManager::new();
        let meta = mgr.open_text(
            r#"{"user":{"id":9007199254740993,"name":"Alice"},"tags":["rust","macos"]}"#
                .to_string(),
            "tab-1".to_string(),
            DEFAULT_LARGE_FILE_THRESHOLD_BYTES,
        )?;
        assert_eq!(meta.root_kind, JsonNodeKind::Object);
        assert_eq!(meta.node_count, 7);
        assert_eq!(mgr.active_count(), 1);

        // 展开根节点与 user 节点后，验证 64 位大整数完整保留不丢精度
        let slice = mgr.tree_slice(
            &meta.document_id,
            &["$".to_string(), "$.user".to_string()],
            0,
            50,
        )?;
        assert!(slice
            .items
            .iter()
            .any(|r| r.path == "$.user.id" && r.preview == "9007199254740993"));

        // 非法 JSON 精准报错行/列
        let bad = mgr.open_text(
            "{\n  \"a\": 1,\n  \"b\": ]\n}".to_string(),
            "tab-2".to_string(),
            1024,
        );
        assert!(bad.is_err());
        if let Err(err) = bad {
            assert_eq!(err.code, ErrorCode::WaJsonSyntaxError);
            let details = err.details.as_ref();
            assert!(details.is_some());
            if let Some(d) = details {
                assert_eq!(d["line"], 3);
            }
        }
        Ok(())
    }

    #[test]
    fn test_jsonpath_and_text_search() -> Result<(), Box<dyn std::error::Error>> {
        let mgr = JsonEngineManager::new();
        let meta = mgr.open_text(
            r#"{"orders":[{"id":1,"status":"PAID","amount":120},{"id":2,"status":"PENDING","amount":45}]}"#.to_string(),
            "tab-1".to_string(),
            DEFAULT_LARGE_FILE_THRESHOLD_BYTES,
        )?;

        let jp = mgr.query(
            &meta.document_id,
            JsonQueryMode::Jsonpath,
            "$.orders[?(@.amount > 100)].status",
            50,
        )?;
        assert_eq!(jp.total_matches, 1);
        assert_eq!(jp.matches[0].path, "$.orders[0].status");
        assert_eq!(jp.matches[0].preview, "\"PAID\"");

        let rec = mgr.query(&meta.document_id, JsonQueryMode::Jsonpath, "$..id", 50)?;
        assert_eq!(rec.total_matches, 2);

        let text = mgr.query(&meta.document_id, JsonQueryMode::Text, "pending", 50)?;
        assert_eq!(text.total_matches, 1);
        assert_eq!(text.matches[0].path, "$.orders[1].status");
        Ok(())
    }

    #[test]
    fn test_format_escape_unescape_and_diff() -> Result<(), Box<dyn std::error::Error>> {
        let mgr = JsonEngineManager::new();
        let meta = mgr.open_text(
            r#"{"b":1,"a":2}"#.to_string(),
            "tab-1".to_string(),
            DEFAULT_LARGE_FILE_THRESHOLD_BYTES,
        )?;

        let sorted =
            mgr.format_document(&meta.document_id, JsonFormatMode::Pretty, 2, true, 0, 100)?;
        assert!(
            sorted.content.find("\"a\"").unwrap_or(99) < sorted.content.find("\"b\"").unwrap_or(0)
        );

        let escaped = JsonEngineManager::transform_raw_text(
            r#"{"k":"v"}"#,
            JsonFormatMode::Escape,
            2,
            false,
        )?;
        let unescaped =
            JsonEngineManager::transform_raw_text(&escaped, JsonFormatMode::Unescape, 2, false)?;
        assert_eq!(unescaped, r#"{"k":"v"}"#);

        let diff = mgr.diff(
            None,
            Some(r#"{"a":1,"b":"old","c":true}"#),
            None,
            Some(r#"{"a":1,"b":"new","d":42}"#),
            true,
        )?;
        assert_eq!(diff.unchanged, 1);
        assert_eq!(diff.changed, 1);
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.added, 1);
        Ok(())
    }

    #[test]
    fn test_open_file_enforces_size_limit_and_tab_cleanup() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = tempdir()?;
        let file = dir.path().join("sample.json");
        fs::write(&file, r#"{"hello":"world"}"#)?;

        let mgr = JsonEngineManager::new();
        let too_large = mgr.open_file(&file, "tab-f".to_string(), 1024, 5);
        assert!(too_large.is_err());
        if let Err(err) = too_large {
            assert_eq!(err.code, ErrorCode::WaJsonFileTooLarge);
        }

        let ok = mgr.open_file(&file, "tab-f".to_string(), 1024, 1024 * 1024)?;
        assert_eq!(mgr.active_count(), 1);
        mgr.close_document(&ok.document_id);
        assert_eq!(mgr.active_count(), 0);
        Ok(())
    }
}
