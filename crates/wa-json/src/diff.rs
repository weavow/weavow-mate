//! 非递归迭代式结构化 JSON Diff 引擎。
//!
//! 按标准 JSONPath 输出 `ADDED`、`REMOVED`、`CHANGED`、`TYPE_CHANGED` 四类精准差异。

use std::collections::BTreeSet;

use serde_json::Value;

use crate::indexer::{format_child_key_path, format_value_preview, value_kind};
use crate::model::{JsonDiffItem, JsonDiffKind, JsonDiffSummary};

/// 单次 Diff 明细返回上限，防止对比超大无关文件撑爆前端内存。
const MAX_DIFF_ITEMS: usize = 2000;

/// 执行两份 JSON 值的结构化差异对比。
pub fn diff_json_values(left: &Value, right: &Value, ignore_key_order: bool) -> JsonDiffSummary {
    let mut summary = JsonDiffSummary {
        added: 0,
        removed: 0,
        changed: 0,
        type_changed: 0,
        unchanged: 0,
        items: Vec::new(),
        truncated: false,
    };

    let mut stack: Vec<(String, Option<&Value>, Option<&Value>)> =
        vec![("$".to_string(), Some(left), Some(right))];

    while let Some((path, l_opt, r_opt)) = stack.pop() {
        match (l_opt, r_opt) {
            (None, Some(r)) => {
                summary.added += 1;
                push_item(
                    &mut summary,
                    JsonDiffItem {
                        path,
                        kind: JsonDiffKind::Added,
                        left_preview: None,
                        right_preview: Some(format_value_preview(r)),
                    },
                );
            }
            (Some(l), None) => {
                summary.removed += 1;
                push_item(
                    &mut summary,
                    JsonDiffItem {
                        path,
                        kind: JsonDiffKind::Removed,
                        left_preview: Some(format_value_preview(l)),
                        right_preview: None,
                    },
                );
            }
            (Some(l), Some(r)) => {
                if value_kind(l) != value_kind(r) {
                    summary.type_changed += 1;
                    push_item(
                        &mut summary,
                        JsonDiffItem {
                            path,
                            kind: JsonDiffKind::TypeChanged,
                            left_preview: Some(format_value_preview(l)),
                            right_preview: Some(format_value_preview(r)),
                        },
                    );
                    continue;
                }

                match (l, r) {
                    (Value::Object(l_map), Value::Object(r_map)) => {
                        let keys: Vec<&String> = if ignore_key_order {
                            let set: BTreeSet<&String> = l_map.keys().chain(r_map.keys()).collect();
                            set.into_iter().collect()
                        } else {
                            let mut ordered: Vec<&String> = l_map.keys().collect();
                            for k in r_map.keys() {
                                if !l_map.contains_key(k) {
                                    ordered.push(k);
                                }
                            }
                            ordered
                        };

                        for key in keys.into_iter().rev() {
                            let child_path = format_child_key_path(&path, key);
                            stack.push((child_path, l_map.get(key), r_map.get(key)));
                        }
                    }
                    (Value::Array(l_arr), Value::Array(r_arr)) => {
                        let max_len = l_arr.len().max(r_arr.len());
                        for idx in (0..max_len).rev() {
                            let child_path = format!("{path}[{idx}]");
                            stack.push((child_path, l_arr.get(idx), r_arr.get(idx)));
                        }
                    }
                    _ => {
                        if l == r {
                            summary.unchanged += 1;
                        } else {
                            summary.changed += 1;
                            push_item(
                                &mut summary,
                                JsonDiffItem {
                                    path,
                                    kind: JsonDiffKind::Changed,
                                    left_preview: Some(format_value_preview(l)),
                                    right_preview: Some(format_value_preview(r)),
                                },
                            );
                        }
                    }
                }
            }
            (None, None) => {}
        }
    }

    summary
}

fn push_item(summary: &mut JsonDiffSummary, item: JsonDiffItem) {
    if summary.items.len() < MAX_DIFF_ITEMS {
        summary.items.push(item);
    } else {
        summary.truncated = true;
    }
}
