//! 纯 Rust JSONPath 词法解析与求值引擎。
//!
//! 支持高频核心语法：
//! - 根 `$`、字段 `.field` / `['field']` / `["field"]`
//! - 数组下标 `[0]` / `[-1]`、切片 `[start:end]`、通配符 `[*]` / `.*`
//! - 递归下降 `..field` / `..[*]`
//! - 条件过滤 `[?(@.key == 'val')]`（支持 `==`、`!=`、`>`、`>=`、`<`、`<=`、`contains` 与存在性检查 `[?(@.key)]`）

use serde_json::Value;
use wa_core::{AppError, AppResult, ErrorCode};

use crate::indexer::{format_child_key_path, format_value_preview, value_kind};
use crate::model::{JsonMatchKind, JsonQueryMatch, JsonQueryResult};

#[derive(Debug, Clone)]
enum Segment {
    Field(String),
    Wildcard,
    Index(isize),
    Slice {
        start: Option<isize>,
        end: Option<isize>,
    },
    RecursiveField(String),
    RecursiveWildcard,
    Filter(FilterExpr),
}

#[derive(Debug, Clone)]
struct FilterExpr {
    field_path: Vec<String>,
    op: Option<FilterOp>,
    rhs: Option<FilterValue>,
}

#[derive(Debug, Clone, Copy)]
enum FilterOp {
    Eq,
    Ne,
    Gt,
    Ge,
    Lt,
    Le,
    Contains,
}

#[derive(Debug, Clone)]
enum FilterValue {
    String(String),
    Number(f64),
    Bool(bool),
    Null,
}

/// 在目标 JSON 值上执行 JSONPath 查询并返回匹配节点路径与祖先展开列表。
pub fn evaluate_jsonpath(
    root: &Value,
    expression: &str,
    limit: usize,
) -> AppResult<JsonQueryResult> {
    let segments = parse_jsonpath(expression)?;
    let bounded_limit = limit.clamp(1, 500);

    // 候选节点：(当前 Value, 标准路径, 键名, 祖先路径列表)
    let mut current: Vec<(&Value, String, String, Vec<String>)> =
        vec![(root, "$".to_string(), "$".to_string(), Vec::new())];

    for seg in &segments {
        let mut next = Vec::new();
        for (val, path, _key, ancestors) in &current {
            let mut next_ancestors = ancestors.clone();
            next_ancestors.push(path.clone());

            match seg {
                Segment::Field(name) => {
                    if let Value::Object(map) = val {
                        if let Some(child) = map.get(name) {
                            next.push((
                                child,
                                format_child_key_path(path, name),
                                name.clone(),
                                next_ancestors,
                            ));
                        }
                    }
                }
                Segment::Wildcard => match val {
                    Value::Object(map) => {
                        for (k, child) in map {
                            next.push((
                                child,
                                format_child_key_path(path, k),
                                k.clone(),
                                next_ancestors.clone(),
                            ));
                        }
                    }
                    Value::Array(arr) => {
                        for (idx, child) in arr.iter().enumerate() {
                            next.push((
                                child,
                                format!("{path}[{idx}]"),
                                format!("[{idx}]"),
                                next_ancestors.clone(),
                            ));
                        }
                    }
                    _ => {}
                },
                Segment::Index(raw_idx) => {
                    if let Value::Array(arr) = val {
                        if let Some(idx) = resolve_index(*raw_idx, arr.len()) {
                            if let Some(child) = arr.get(idx) {
                                next.push((
                                    child,
                                    format!("{path}[{idx}]"),
                                    format!("[{idx}]"),
                                    next_ancestors,
                                ));
                            }
                        }
                    }
                }
                Segment::Slice { start, end } => {
                    if let Value::Array(arr) = val {
                        let len = arr.len() as isize;
                        let s = start
                            .map(|v| if v < 0 { (len + v).max(0) } else { v.min(len) })
                            .unwrap_or(0) as usize;
                        let e = end
                            .map(|v| if v < 0 { (len + v).max(0) } else { v.min(len) })
                            .unwrap_or(len) as usize;
                        if s < e {
                            for (idx, child) in arr.iter().enumerate().take(e).skip(s) {
                                next.push((
                                    child,
                                    format!("{path}[{idx}]"),
                                    format!("[{idx}]"),
                                    next_ancestors.clone(),
                                ));
                            }
                        }
                    }
                }
                Segment::RecursiveField(name) => {
                    collect_recursive_field(val, path, ancestors, name, &mut next);
                }
                Segment::RecursiveWildcard => {
                    collect_recursive_all(val, path, ancestors, &mut next);
                }
                Segment::Filter(expr) => match val {
                    Value::Array(arr) => {
                        for (idx, child) in arr.iter().enumerate() {
                            if matches_filter(child, expr) {
                                next.push((
                                    child,
                                    format!("{path}[{idx}]"),
                                    format!("[{idx}]"),
                                    next_ancestors.clone(),
                                ));
                            }
                        }
                    }
                    Value::Object(map) => {
                        for (k, child) in map {
                            if matches_filter(child, expr) {
                                next.push((
                                    child,
                                    format_child_key_path(path, k),
                                    k.clone(),
                                    next_ancestors.clone(),
                                ));
                            }
                        }
                    }
                    _ => {}
                },
            }
        }
        current = next;
        if current.is_empty() {
            break;
        }
    }

    let total_matches = current.len();
    let matches: Vec<JsonQueryMatch> = current
        .into_iter()
        .take(bounded_limit)
        .map(|(val, path, key, ancestor_paths)| JsonQueryMatch {
            path,
            key,
            kind: value_kind(val),
            match_kind: JsonMatchKind::Path,
            preview: format_value_preview(val),
            ancestor_paths,
        })
        .collect();

    Ok(JsonQueryResult {
        total_matches,
        truncated: total_matches > matches.len(),
        matches,
    })
}

fn resolve_index(raw: isize, len: usize) -> Option<usize> {
    let resolved = if raw < 0 { len as isize + raw } else { raw };
    if resolved < 0 || resolved >= len as isize {
        None
    } else {
        Some(resolved as usize)
    }
}

/// 迭代执行 `..field` 递归下降检索（无递归调用防栈溢出）。
fn collect_recursive_field<'a>(
    start_val: &'a Value,
    start_path: &str,
    start_ancestors: &[String],
    target_field: &str,
    out: &mut Vec<(&'a Value, String, String, Vec<String>)>,
) {
    let mut stack = vec![(start_val, start_path.to_string(), start_ancestors.to_vec())];
    while let Some((val, path, ancestors)) = stack.pop() {
        let mut child_ancestors = ancestors.clone();
        child_ancestors.push(path.clone());

        match val {
            Value::Object(map) => {
                if let Some(hit) = map.get(target_field) {
                    out.push((
                        hit,
                        format_child_key_path(&path, target_field),
                        target_field.to_string(),
                        child_ancestors.clone(),
                    ));
                }
                for (k, child) in map.iter().rev() {
                    if child.is_object() || child.is_array() {
                        stack.push((
                            child,
                            format_child_key_path(&path, k),
                            child_ancestors.clone(),
                        ));
                    }
                }
            }
            Value::Array(arr) => {
                for (idx, child) in arr.iter().enumerate().rev() {
                    if child.is_object() || child.is_array() {
                        stack.push((child, format!("{path}[{idx}]"), child_ancestors.clone()));
                    }
                }
            }
            _ => {}
        }
    }
}

/// 迭代执行 `..*` 递归收集所有子孙节点。
fn collect_recursive_all<'a>(
    start_val: &'a Value,
    start_path: &str,
    start_ancestors: &[String],
    out: &mut Vec<(&'a Value, String, String, Vec<String>)>,
) {
    let mut stack = vec![(start_val, start_path.to_string(), start_ancestors.to_vec())];
    while let Some((val, path, ancestors)) = stack.pop() {
        let mut child_ancestors = ancestors.clone();
        child_ancestors.push(path.clone());

        match val {
            Value::Object(map) => {
                for (k, child) in map {
                    let cpath = format_child_key_path(&path, k);
                    out.push((child, cpath.clone(), k.clone(), child_ancestors.clone()));
                    if child.is_object() || child.is_array() {
                        stack.push((child, cpath, child_ancestors.clone()));
                    }
                }
            }
            Value::Array(arr) => {
                for (idx, child) in arr.iter().enumerate() {
                    let cpath = format!("{path}[{idx}]");
                    out.push((
                        child,
                        cpath.clone(),
                        format!("[{idx}]"),
                        child_ancestors.clone(),
                    ));
                    if child.is_object() || child.is_array() {
                        stack.push((child, cpath, child_ancestors.clone()));
                    }
                }
            }
            _ => {}
        }
    }
}

fn matches_filter(item: &Value, expr: &FilterExpr) -> bool {
    let mut cursor = item;
    for seg in &expr.field_path {
        match cursor.get(seg) {
            Some(next) => cursor = next,
            None => return false,
        }
    }

    let (Some(op), Some(rhs)) = (expr.op, &expr.rhs) else {
        return !cursor.is_null();
    };

    match op {
        FilterOp::Eq => compare_eq(cursor, rhs),
        FilterOp::Ne => !compare_eq(cursor, rhs),
        FilterOp::Gt => compare_num(cursor, rhs).is_some_and(|(a, b)| a > b),
        FilterOp::Ge => compare_num(cursor, rhs).is_some_and(|(a, b)| a >= b),
        FilterOp::Lt => compare_num(cursor, rhs).is_some_and(|(a, b)| a < b),
        FilterOp::Le => compare_num(cursor, rhs).is_some_and(|(a, b)| a <= b),
        FilterOp::Contains => match (cursor, rhs) {
            (Value::String(hay), FilterValue::String(needle)) => hay
                .to_ascii_lowercase()
                .contains(&needle.to_ascii_lowercase()),
            _ => false,
        },
    }
}

fn compare_eq(lhs: &Value, rhs: &FilterValue) -> bool {
    match (lhs, rhs) {
        (Value::String(a), FilterValue::String(b)) => a == b,
        (Value::Number(a), FilterValue::Number(b)) => {
            a.as_f64().is_some_and(|v| (v - b).abs() < f64::EPSILON)
        }
        (Value::Bool(a), FilterValue::Bool(b)) => a == b,
        (Value::Null, FilterValue::Null) => true,
        _ => false,
    }
}

fn compare_num(lhs: &Value, rhs: &FilterValue) -> Option<(f64, f64)> {
    match (lhs, rhs) {
        (Value::Number(a), FilterValue::Number(b)) => a.as_f64().map(|v| (v, *b)),
        _ => None,
    }
}

fn parse_jsonpath(raw: &str) -> AppResult<Vec<Segment>> {
    let expr = raw.trim();
    if expr.is_empty() {
        return Err(path_err("JSONPath 表达式不能为空"));
    }
    let chars: Vec<char> = expr.chars().collect();
    if chars.first() != Some(&'$') {
        return Err(path_err(
            "JSONPath 表达式必须以 `$` 开头，例如 $.items[0].name",
        ));
    }

    let mut i = 1usize;
    let mut segments = Vec::new();

    while i < chars.len() {
        if chars[i] == '.' {
            if i + 1 < chars.len() && chars[i + 1] == '.' {
                i += 2;
                if i < chars.len() && chars[i] == '*' {
                    segments.push(Segment::RecursiveWildcard);
                    i += 1;
                } else {
                    let ident = read_ident(&chars, &mut i)?;
                    segments.push(Segment::RecursiveField(ident));
                }
            } else {
                i += 1;
                if i < chars.len() && chars[i] == '*' {
                    segments.push(Segment::Wildcard);
                    i += 1;
                } else {
                    let ident = read_ident(&chars, &mut i)?;
                    segments.push(Segment::Field(ident));
                }
            }
        } else if chars[i] == '[' {
            i += 1;
            let bracket_content = read_until_bracket_close(&chars, &mut i)?;
            segments.push(parse_bracket_segment(bracket_content.trim())?);
        } else {
            return Err(path_err(&format!(
                "第 {} 个字符处出现未预期符号 `{}`",
                i + 1,
                chars[i]
            )));
        }
    }

    Ok(segments)
}

fn read_ident(chars: &[char], i: &mut usize) -> AppResult<String> {
    let start = *i;
    while *i < chars.len() && !matches!(chars[*i], '.' | '[' | ']') {
        *i += 1;
    }
    if *i == start {
        return Err(path_err("点号后缺少字段名称"));
    }
    Ok(chars[start..*i].iter().collect())
}

fn read_until_bracket_close(chars: &[char], i: &mut usize) -> AppResult<String> {
    let mut buf = String::new();
    let mut quote: Option<char> = None;
    let mut paren_depth: usize = 0;

    while *i < chars.len() {
        let ch = chars[*i];
        *i += 1;

        if let Some(q) = quote {
            if ch == '\\' && *i < chars.len() {
                buf.push(ch);
                buf.push(chars[*i]);
                *i += 1;
                continue;
            }
            if ch == q {
                quote = None;
            }
            buf.push(ch);
            continue;
        }

        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                buf.push(ch);
            }
            '(' => {
                paren_depth += 1;
                buf.push(ch);
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                buf.push(ch);
            }
            ']' if paren_depth == 0 => return Ok(buf),
            _ => buf.push(ch),
        }
    }

    Err(path_err("方括号 `[` 缺少对应的闭合 `]`"))
}

fn parse_bracket_segment(inner: &str) -> AppResult<Segment> {
    if inner.is_empty() {
        return Err(path_err("方括号 `[]` 内不能为空"));
    }
    if inner == "*" {
        return Ok(Segment::Wildcard);
    }
    if (inner.starts_with('\'') && inner.ends_with('\''))
        || (inner.starts_with('"') && inner.ends_with('"'))
    {
        if inner.len() < 2 {
            return Err(path_err("引号字段名格式非法"));
        }
        let unquoted = &inner[1..inner.len() - 1];
        let clean = unquoted
            .replace("\\'", "'")
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
        return Ok(Segment::Field(clean));
    }
    if let Some(rest) = inner.strip_prefix('?') {
        let body = rest
            .trim()
            .strip_prefix('(')
            .and_then(|s| s.strip_suffix(')'))
            .ok_or_else(|| path_err("过滤表达式必须写作 `[?(@.field == value)]`"))?;
        return Ok(Segment::Filter(parse_filter_expr(body.trim())?));
    }
    if let Some((left, right)) = inner.split_once(':') {
        let start = if left.trim().is_empty() {
            None
        } else {
            Some(
                left.trim()
                    .parse::<isize>()
                    .map_err(|_| path_err("数组切片起始下标必须为整数"))?,
            )
        };
        let end = if right.trim().is_empty() {
            None
        } else {
            Some(
                right
                    .trim()
                    .parse::<isize>()
                    .map_err(|_| path_err("数组切片结束下标必须为整数"))?,
            )
        };
        return Ok(Segment::Slice { start, end });
    }

    let idx = inner
        .parse::<isize>()
        .map_err(|_| path_err(&format!("无法解析方括号选择器：`[{inner}]`")))?;
    Ok(Segment::Index(idx))
}

fn parse_filter_expr(body: &str) -> AppResult<FilterExpr> {
    let rest = body
        .strip_prefix("@.")
        .ok_or_else(|| path_err("过滤表达式左侧必须以 `@.` 引用当前元素字段"))?;

    let ops: &[(&str, FilterOp)] = &[
        ("==", FilterOp::Eq),
        ("!=", FilterOp::Ne),
        (">=", FilterOp::Ge),
        ("<=", FilterOp::Le),
        (">", FilterOp::Gt),
        ("<", FilterOp::Lt),
        (" contains ", FilterOp::Contains),
    ];

    for (token, op) in ops {
        if let Some((lhs, rhs)) = rest.split_once(token) {
            let field_path: Vec<String> = lhs
                .trim()
                .split('.')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if field_path.is_empty() {
                return Err(path_err("过滤表达式缺少有效字段名"));
            }
            let rhs_val = parse_filter_literal(rhs.trim())?;
            return Ok(FilterExpr {
                field_path,
                op: Some(*op),
                rhs: Some(rhs_val),
            });
        }
    }

    let field_path: Vec<String> = rest
        .trim()
        .split('.')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect();
    if field_path.is_empty() {
        return Err(path_err("过滤表达式缺少字段名"));
    }
    Ok(FilterExpr {
        field_path,
        op: None,
        rhs: None,
    })
}

fn parse_filter_literal(raw: &str) -> AppResult<FilterValue> {
    if raw.len() >= 2
        && ((raw.starts_with('\'') && raw.ends_with('\''))
            || (raw.starts_with('"') && raw.ends_with('"')))
    {
        return Ok(FilterValue::String(raw[1..raw.len() - 1].to_string()));
    }
    if raw.eq_ignore_ascii_case("true") {
        return Ok(FilterValue::Bool(true));
    }
    if raw.eq_ignore_ascii_case("false") {
        return Ok(FilterValue::Bool(false));
    }
    if raw.eq_ignore_ascii_case("null") {
        return Ok(FilterValue::Null);
    }
    if let Ok(num) = raw.parse::<f64>() {
        return Ok(FilterValue::Number(num));
    }
    Err(path_err(&format!(
        "过滤字面量 `{raw}` 格式非法（字符串请使用单引号或双引号包裹）"
    )))
}

fn path_err(msg: &str) -> AppError {
    AppError::new(
        ErrorCode::WaJsonPathInvalid,
        format!("JSONPath 语法错误：{msg}"),
    )
}
