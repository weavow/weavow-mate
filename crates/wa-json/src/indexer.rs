//! 非递归迭代式 JSON 树索引器、语法错误精准定位与虚拟滚动切片引擎。
//!
//! 采用显式迭代栈构建扁平 `Vec<IndexedNode>`，杜绝恶意超深嵌套 JSON 导致线程栈溢出。

use std::collections::HashSet;

use serde_json::Value;
use wa_core::{AppError, AppResult, ErrorCode};

use crate::model::{
    JsonMatchKind, JsonNodeKind, JsonQueryMatch, JsonQueryResult, JsonTreeRow, JsonTreeSlice,
};

/// 节点预览文本最大字符数，防止单条超长字符串拖慢前端渲染。
const MAX_PREVIEW_CHARS: usize = 160;

/// 单条索引节点元数据。
#[derive(Debug, Clone)]
pub struct IndexedNode {
    /// 节点在扁平数组中的下标 ID。
    pub id: usize,
    /// 父节点 ID（根节点为 `None`）。
    pub parent_id: Option<usize>,
    /// 嵌套层级（根为 0）。
    pub depth: usize,
    /// 规范 JSONPath（如 `$.users[0].name`）。
    pub path: String,
    /// 键名或数组下标标签。
    pub key: String,
    /// 节点类型。
    pub kind: JsonNodeKind,
    /// 直接子节点索引列表。
    pub children: Vec<usize>,
    /// 节点紧凑预览文案。
    pub preview: String,
}

/// 已解析并建立扁平树索引的 JSON 内存文档。
#[derive(Debug)]
pub struct IndexedDocument {
    /// 原始文本字节数。
    pub byte_len: usize,
    /// 原始未修改文本（用于 Escape/Unescape 或快速复制）。
    pub raw_text: String,
    /// 完整解析后的 `serde_json::Value`。
    pub value: Value,
    /// 扁平节点数组，下标 0 恒为根节点。
    pub nodes: Vec<IndexedNode>,
    /// 最大嵌套深度。
    pub max_depth: usize,
    /// 来源本地文件路径（若有）。
    pub source_path: Option<String>,
}

impl IndexedDocument {
    /// 解析原始 JSON 文本并构建迭代式树索引；语法错误时返回精准行列与字节偏移。
    pub fn parse(raw_text: String, source_path: Option<String>) -> AppResult<Self> {
        let byte_len = raw_text.len();
        let value: Value =
            serde_json::from_str(&raw_text).map_err(|err| build_syntax_error(&raw_text, &err))?;

        let (nodes, max_depth) = build_flat_index(&value);
        Ok(Self {
            byte_len,
            raw_text,
            value,
            nodes,
            max_depth,
            source_path,
        })
    }

    /// 返回根节点类型。
    pub fn root_kind(&self) -> JsonNodeKind {
        self.nodes
            .first()
            .map_or(JsonNodeKind::Null, |node| node.kind)
    }

    /// 按当前展开路径集合执行视口切片，仅遍历可见子树，时间复杂度 O(可见节点数)。
    pub fn slice_tree(
        &self,
        expanded_paths: &HashSet<String>,
        offset: usize,
        limit: usize,
    ) -> JsonTreeSlice {
        if self.nodes.is_empty() {
            return JsonTreeSlice {
                total_visible: 0,
                offset,
                items: Vec::new(),
            };
        }

        let bounded_limit = limit.clamp(1, 500);
        let mut stack: Vec<usize> = vec![0];
        let mut visible_index: usize = 0;
        let mut items = Vec::with_capacity(bounded_limit.min(self.nodes.len()));

        while let Some(node_id) = stack.pop() {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let expandable = !node.children.is_empty();
            let is_expanded = expandable && expanded_paths.contains(&node.path);

            if visible_index >= offset && items.len() < bounded_limit {
                items.push(JsonTreeRow {
                    path: node.path.clone(),
                    key: node.key.clone(),
                    kind: node.kind,
                    depth: node.depth,
                    child_count: node.children.len(),
                    expandable,
                    expanded: is_expanded,
                    preview: node.preview.clone(),
                });
            }
            visible_index += 1;

            if is_expanded {
                // 逆序入栈以保持正向视觉顺序。
                for &child_id in node.children.iter().rev() {
                    stack.push(child_id);
                }
            }
        }

        JsonTreeSlice {
            total_visible: visible_index,
            offset,
            items,
        }
    }

    /// 返回最多 `max_count` 个可展开容器路径，供“一键展开”安全使用。
    pub fn collect_expandable_paths(&self, max_count: usize) -> Vec<String> {
        self.nodes
            .iter()
            .filter(|n| !n.children.is_empty())
            .take(max_count)
            .map(|n| n.path.clone())
            .collect()
    }

    /// 按节点 ID 追溯从根到直接父节点的全部路径，用于搜索命中后自动展开。
    pub fn ancestor_paths_of(&self, node_id: usize) -> Vec<String> {
        let mut chain = Vec::new();
        let mut cursor = self.nodes.get(node_id).and_then(|n| n.parent_id);
        while let Some(pid) = cursor {
            if let Some(parent) = self.nodes.get(pid) {
                chain.push(parent.path.clone());
                cursor = parent.parent_id;
            } else {
                break;
            }
        }
        chain.reverse();
        chain
    }

    /// 大小写不敏感全文关键词检索（覆盖键名与叶子节点值）。
    pub fn search_text(&self, keyword: &str, limit: usize) -> JsonQueryResult {
        let term = keyword.trim().to_ascii_lowercase();
        if term.is_empty() {
            return JsonQueryResult {
                total_matches: 0,
                truncated: false,
                matches: Vec::new(),
            };
        }

        let bounded_limit = limit.clamp(1, 500);
        let mut total_matches = 0;
        let mut matches = Vec::new();

        for node in &self.nodes {
            let key_hit = node.id != 0 && node.key.to_ascii_lowercase().contains(&term);
            let value_hit =
                node.children.is_empty() && node.preview.to_ascii_lowercase().contains(&term);

            if !key_hit && !value_hit {
                continue;
            }

            total_matches += 1;
            if matches.len() < bounded_limit {
                matches.push(JsonQueryMatch {
                    path: node.path.clone(),
                    key: node.key.clone(),
                    kind: node.kind,
                    match_kind: if key_hit {
                        JsonMatchKind::Key
                    } else {
                        JsonMatchKind::Value
                    },
                    preview: node.preview.clone(),
                    ancestor_paths: self.ancestor_paths_of(node.id),
                });
            }
        }

        JsonQueryResult {
            total_matches,
            truncated: total_matches > matches.len(),
            matches,
        }
    }
}

/// 迭代构建扁平树节点数组，保证深层嵌套零栈溢出。
fn build_flat_index(root: &Value) -> (Vec<IndexedNode>, usize) {
    let mut nodes: Vec<IndexedNode> = Vec::new();
    let mut max_depth: usize = 0;

    // 栈帧：(待处理 Value 引用, 归属节点 ID)
    let root_node = make_node(0, None, 0, "$".to_string(), "$".to_string(), root);
    nodes.push(root_node);
    let mut stack: Vec<(&Value, usize)> = vec![(root, 0)];

    while let Some((val, node_id)) = stack.pop() {
        let depth = nodes[node_id].depth;
        if depth > max_depth {
            max_depth = depth;
        }
        let parent_path = nodes[node_id].path.clone();

        match val {
            Value::Object(map) => {
                let mut child_ids = Vec::with_capacity(map.len());
                let mut pending = Vec::with_capacity(map.len());
                for (k, v) in map {
                    let child_id = nodes.len();
                    let child_path = format_child_key_path(&parent_path, k);
                    nodes.push(make_node(
                        child_id,
                        Some(node_id),
                        depth + 1,
                        child_path,
                        k.clone(),
                        v,
                    ));
                    child_ids.push(child_id);
                    pending.push((v, child_id));
                }
                nodes[node_id].children = child_ids;
                for item in pending.into_iter().rev() {
                    stack.push(item);
                }
            }
            Value::Array(arr) => {
                let mut child_ids = Vec::with_capacity(arr.len());
                let mut pending = Vec::with_capacity(arr.len());
                for (idx, v) in arr.iter().enumerate() {
                    let child_id = nodes.len();
                    let child_path = format!("{parent_path}[{idx}]");
                    nodes.push(make_node(
                        child_id,
                        Some(node_id),
                        depth + 1,
                        child_path,
                        format!("[{idx}]"),
                        v,
                    ));
                    child_ids.push(child_id);
                    pending.push((v, child_id));
                }
                nodes[node_id].children = child_ids;
                for item in pending.into_iter().rev() {
                    stack.push(item);
                }
            }
            _ => {}
        }
    }

    (nodes, max_depth)
}

fn make_node(
    id: usize,
    parent_id: Option<usize>,
    depth: usize,
    path: String,
    key: String,
    val: &Value,
) -> IndexedNode {
    IndexedNode {
        id,
        parent_id,
        depth,
        path,
        key,
        kind: value_kind(val),
        children: Vec::new(),
        preview: format_value_preview(val),
    }
}

/// 判断 `serde_json::Value` 对应的强类型枚举。
pub fn value_kind(val: &Value) -> JsonNodeKind {
    match val {
        Value::Object(_) => JsonNodeKind::Object,
        Value::Array(_) => JsonNodeKind::Array,
        Value::String(_) => JsonNodeKind::String,
        Value::Number(_) => JsonNodeKind::Number,
        Value::Bool(_) => JsonNodeKind::Bool,
        Value::Null => JsonNodeKind::Null,
    }
}

/// 生成标准 JSONPath 字段路径：简单标识符使用 `.key`，含特殊字符使用 `['key']`。
pub fn format_child_key_path(parent_path: &str, key: &str) -> String {
    let simple = !key.is_empty()
        && key.chars().enumerate().all(|(idx, ch)| {
            if idx == 0 {
                ch.is_ascii_alphabetic() || ch == '_'
            } else {
                ch.is_ascii_alphanumeric() || ch == '_'
            }
        });
    if simple {
        format!("{parent_path}.{key}")
    } else {
        let escaped = key.replace('\\', "\\\\").replace('\'', "\\'");
        format!("{parent_path}['{escaped}']")
    }
}

/// 生成面向虚拟树展示的紧凑节点预览文本（大字符串安全截断，64 位整数精确保留）。
pub fn format_value_preview(val: &Value) -> String {
    match val {
        Value::Object(map) => format!("{{ {} 项 }}", map.len()),
        Value::Array(arr) => format!("[ {} 项 ]", arr.len()),
        Value::String(s) => {
            let char_count = s.chars().count();
            if char_count <= MAX_PREVIEW_CHARS {
                format!("\"{s}\"")
            } else {
                let truncated: String = s.chars().take(MAX_PREVIEW_CHARS).collect();
                format!("\"{truncated}…\" ({char_count} 字符)")
            }
        }
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => "null".to_string(),
    }
}

/// 从 `serde_json::Error` 提取精准行号、列号、字节偏移与出错行片段。
fn build_syntax_error(raw: &str, err: &serde_json::Error) -> AppError {
    let line = err.line();
    let column = err.column();
    let mut byte_offset = 0usize;
    let mut snippet = String::new();

    for (idx, line_str) in raw.split('\n').enumerate() {
        let current_line = idx + 1;
        if current_line == line {
            let col_bytes: usize = line_str
                .chars()
                .take(column.saturating_sub(1))
                .map(char::len_utf8)
                .sum();
            byte_offset += col_bytes;
            snippet = line_str.chars().take(120).collect();
            break;
        }
        byte_offset += line_str.len() + 1;
    }

    AppError::new(
        ErrorCode::WaJsonSyntaxError,
        format!("JSON 语法错误（第 {line} 行，第 {column} 列）：{err}"),
    )
    .with_details(serde_json::json!({
        "line": line,
        "column": column,
        "byteOffset": byte_offset,
        "snippet": snippet,
    }))
}
