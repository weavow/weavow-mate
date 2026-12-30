//! Redis CLI 命令行词法切分、命名空间树构建与 RESP 结果格式化纯函数。

use std::collections::BTreeMap;

use redis::Value as RedisValue;
use wa_core::{AppError, AppResult};

use crate::model::{RedisKeySummary, RedisNamespaceNode};

/// 按 Shell 风格将 Redis CLI 命令行切分为参数向量（支持单双引号与转义符）。
pub fn tokenize_redis_command(line: &str) -> AppResult<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();

    while let Some(ch) = chars.next() {
        match quote {
            Some('\'') => {
                if ch == '\'' {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            Some('"') => {
                if ch == '"' {
                    quote = None;
                } else if ch == '\\' {
                    if let Some(escaped) = chars.next() {
                        match escaped {
                            'n' => current.push('\n'),
                            'r' => current.push('\r'),
                            't' => current.push('\t'),
                            '"' => current.push('"'),
                            '\\' => current.push('\\'),
                            other => {
                                current.push('\\');
                                current.push(other);
                            }
                        }
                    } else {
                        return Err(AppError::validation("双引号内存在未闭合的反斜杠转义"));
                    }
                } else {
                    current.push(ch);
                }
            }
            Some(_) => {}
            None => {
                if ch.is_whitespace() {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                    in_token = true;
                } else if ch == '\\' {
                    in_token = true;
                    if let Some(escaped) = chars.next() {
                        current.push(escaped);
                    }
                } else {
                    in_token = true;
                    current.push(ch);
                }
            }
        }
    }

    if quote.is_some() {
        return Err(AppError::validation("Redis 命令存在未闭合的引号"));
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

#[derive(Default)]
struct TreeAccumulator {
    folders: BTreeMap<String, TreeAccumulator>,
    leaves: Vec<RedisKeySummary>,
}

impl TreeAccumulator {
    fn insert(&mut self, parts: &[&str], item: &RedisKeySummary) {
        if parts.len() <= 1 {
            self.leaves.push(item.clone());
            return;
        }
        let head = parts[0].to_string();
        self.folders
            .entry(head)
            .or_default()
            .insert(&parts[1..], item);
    }

    fn into_nodes(self, prefix: &str, delimiter: &str) -> (Vec<RedisNamespaceNode>, usize) {
        let mut nodes = Vec::new();
        let mut total_keys = 0;

        // 文件夹节点排在前面
        for (folder_name, child_acc) in self.folders {
            let full_path = if prefix.is_empty() {
                folder_name.clone()
            } else {
                format!("{prefix}{delimiter}{folder_name}")
            };
            let (children, count) = child_acc.into_nodes(&full_path, delimiter);
            total_keys += count;
            nodes.push(RedisNamespaceNode {
                name: folder_name,
                full_path,
                is_leaf: false,
                key_count: count,
                key_type: None,
                ttl_seconds: None,
                children,
            });
        }

        // 具体 Key 叶子节点按字母序排列
        let mut sorted_leaves = self.leaves;
        sorted_leaves.sort_by(|a, b| a.key.cmp(&b.key));
        for leaf in sorted_leaves {
            total_keys += 1;
            let short_name = if delimiter.is_empty() {
                leaf.key.clone()
            } else {
                leaf.key
                    .rsplit(delimiter)
                    .next()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&leaf.key)
                    .to_string()
            };
            nodes.push(RedisNamespaceNode {
                name: short_name,
                full_path: leaf.key,
                is_leaf: true,
                key_count: 1,
                key_type: Some(leaf.key_type),
                ttl_seconds: Some(leaf.ttl_seconds),
                children: Vec::new(),
            });
        }

        (nodes, total_keys)
    }
}

/// 将扁平扫描到的 Key 列表按指定分隔符聚合成命名空间树。
pub fn build_namespace_tree(keys: &[RedisKeySummary], delimiter: &str) -> Vec<RedisNamespaceNode> {
    if delimiter.is_empty() {
        let mut sorted = keys.to_vec();
        sorted.sort_by(|a, b| a.key.cmp(&b.key));
        return sorted
            .into_iter()
            .map(|k| RedisNamespaceNode {
                name: k.key.clone(),
                full_path: k.key,
                is_leaf: true,
                key_count: 1,
                key_type: Some(k.key_type),
                ttl_seconds: Some(k.ttl_seconds),
                children: Vec::new(),
            })
            .collect();
    }

    let mut root = TreeAccumulator::default();
    for item in keys {
        let segments: Vec<&str> = item.key.split(delimiter).collect();
        root.insert(&segments, item);
    }
    root.into_nodes("", delimiter).0
}

/// 将 Redis 协议返回对象格式化为可读的 CLI 输出字符串及顶层类型标签。
pub fn format_redis_value(value: &RedisValue) -> (String, String) {
    let type_label = match value {
        RedisValue::Nil => "NIL",
        RedisValue::Int(_) => "INTEGER",
        RedisValue::BulkString(_) | RedisValue::VerbatimString { .. } => "STRING",
        RedisValue::SimpleString(_) | RedisValue::Okay => "OK",
        RedisValue::Array(_) | RedisValue::Set(_) | RedisValue::Push { .. } => "ARRAY",
        RedisValue::Map(_) => "MAP",
        RedisValue::Double(_) => "DOUBLE",
        RedisValue::Boolean(_) => "BOOLEAN",
        RedisValue::BigNumber(_) => "BIGNUMBER",
        RedisValue::Attribute { .. } => "ATTRIBUTE",
        RedisValue::ServerError(_) => "ERROR",
        _ => "UNKNOWN",
    }
    .to_string();

    (format_value_indent(value, 0), type_label)
}

fn format_value_indent(value: &RedisValue, depth: usize) -> String {
    let pad = "  ".repeat(depth);
    match value {
        RedisValue::Nil => "(nil)".to_string(),
        RedisValue::Okay => "OK".to_string(),
        RedisValue::SimpleString(s) => s.clone(),
        RedisValue::Int(i) => format!("(integer) {i}"),
        RedisValue::Double(d) => format!("(double) {d}"),
        RedisValue::Boolean(b) => format!("(boolean) {b}"),
        RedisValue::BigNumber(n) => format!("(bignum) {n}"),
        RedisValue::BulkString(bytes) => match std::str::from_utf8(bytes) {
            Ok(text) => format!("\"{text}\""),
            Err(_) => {
                let mut hex = String::with_capacity(bytes.len() * 2 + 2);
                hex.push_str("0x");
                for b in bytes.iter().take(512) {
                    use std::fmt::Write;
                    let _ = write!(&mut hex, "{b:02x}");
                }
                if bytes.len() > 512 {
                    hex.push_str(&format!("… ({} bytes)", bytes.len()));
                }
                hex
            }
        },
        RedisValue::VerbatimString { text, .. } => format!("\"{text}\""),
        RedisValue::Array(items) | RedisValue::Set(items) => {
            if items.is_empty() {
                return "(empty array)".to_string();
            }
            items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    format!("{pad}{}) {}", idx + 1, format_value_indent(item, depth + 1))
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        RedisValue::Map(entries) => {
            if entries.is_empty() {
                return "(empty map)".to_string();
            }
            entries
                .iter()
                .enumerate()
                .map(|(idx, (k, v))| {
                    format!(
                        "{pad}{}) {} => {}",
                        idx + 1,
                        format_value_indent(k, depth + 1),
                        format_value_indent(v, depth + 1)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        }
        RedisValue::Push { kind, data } => {
            format!(
                "push({kind:?}): {}",
                format_value_indent(&RedisValue::Array(data.clone()), depth + 1)
            )
        }
        RedisValue::Attribute { data, .. } => format_value_indent(data, depth),
        RedisValue::ServerError(err) => format!("(error) {err:?}"),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::RedisKeyType;

    #[test]
    fn test_tokenize_redis_command_quotes_and_escapes() -> Result<(), Box<dyn std::error::Error>> {
        let tokens = tokenize_redis_command(r#"SET "user:profile:1" '{"name":"Alice"}' EX 60"#)?;
        assert_eq!(
            tokens,
            vec!["SET", "user:profile:1", r#"{"name":"Alice"}"#, "EX", "60"]
        );

        assert!(tokenize_redis_command(r#"GET "unterminated"#).is_err());
        Ok(())
    }

    #[test]
    fn test_build_namespace_tree_groups_folders_and_counts() {
        let keys = vec![
            RedisKeySummary {
                key: "app:user:1001".to_string(),
                key_type: RedisKeyType::Hash,
                ttl_seconds: 300,
            },
            RedisKeySummary {
                key: "app:user:1002".to_string(),
                key_type: RedisKeyType::Hash,
                ttl_seconds: -1,
            },
            RedisKeySummary {
                key: "app:config".to_string(),
                key_type: RedisKeyType::String,
                ttl_seconds: -1,
            },
            RedisKeySummary {
                key: "standalone".to_string(),
                key_type: RedisKeyType::String,
                ttl_seconds: -1,
            },
        ];

        let tree = build_namespace_tree(&keys, ":");
        assert_eq!(tree.len(), 2);
        assert_eq!(tree[0].name, "app");
        assert!(!tree[0].is_leaf);
        assert_eq!(tree[0].key_count, 3);
        assert_eq!(tree[0].children[0].name, "user");
        assert_eq!(tree[0].children[0].key_count, 2);
        assert_eq!(tree[0].children[1].name, "config");
        assert!(tree[0].children[1].is_leaf);
        assert_eq!(tree[1].name, "standalone");
        assert!(tree[1].is_leaf);
    }

    #[test]
    fn test_format_redis_value_outputs_cli_style() {
        let (out, ty) = format_redis_value(&RedisValue::Array(vec![
            RedisValue::BulkString(b"alpha".to_vec()),
            RedisValue::Int(42),
            RedisValue::Nil,
        ]));
        assert_eq!(ty, "ARRAY");
        assert!(out.contains("1) \"alpha\""));
        assert!(out.contains("2) (integer) 42"));
        assert!(out.contains("3) (nil)"));
    }
}
