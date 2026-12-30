//! 线性时间正则表达式测试、捕获组提取与替换预览引擎。
//!
//! 底层使用 Rust `regex` 有限状态机，天然免疫 ReDoS 灾难性回溯。

use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use wa_core::{AppError, AppResult, ErrorCode};

/// 单次捕获组明细。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexCaptureGroup {
    /// 捕获组序号（1-based）。
    pub index: usize,
    /// 可选命名捕获组名称。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 捕获到的文本（未匹配到时为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// 字符起始下标。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<usize>,
    /// 字符结束下标。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<usize>,
}

/// 单条正则匹配结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexMatchItem {
    /// 匹配项序号（0-based）。
    pub index: usize,
    /// 完整匹配文本。
    pub full_match: String,
    /// 字符起始位置。
    pub start: usize,
    /// 字符结束位置。
    pub end: usize,
    /// 所有子捕获组明细。
    pub groups: Vec<RegexCaptureGroup>,
}

/// 正则测试汇总结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegexTestResult {
    /// 是否至少命中一条。
    pub matched: bool,
    /// 总命中条数。
    pub total_matches: usize,
    /// 是否超过返回上限（500 条）截断。
    pub truncated: bool,
    /// 命中列表。
    pub matches: Vec<RegexMatchItem>,
    /// 若提供了 `replacement`，返回替换预览结果。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced_preview: Option<String>,
}

/// 在目标文本上执行正则测试与可选替换预览。
pub fn test_regex(
    pattern: &str,
    flags: &str,
    text: &str,
    replacement: Option<&str>,
) -> AppResult<RegexTestResult> {
    if pattern.is_empty() {
        return Err(AppError::new(
            ErrorCode::WaDevtoolsInvalidRegex,
            "正则表达式不能为空",
        ));
    }

    let mut builder = RegexBuilder::new(pattern);
    // 限制编译后状态机内存上限，防极端超长模式耗尽内存。
    builder.size_limit(10 * 1024 * 1024);

    for flag in flags.chars() {
        match flag {
            'i' => {
                builder.case_insensitive(true);
            }
            'm' => {
                builder.multi_line(true);
            }
            's' => {
                builder.dot_matches_new_line(true);
            }
            'x' => {
                builder.ignore_whitespace(true);
            }
            'g' | 'u' | ' ' => {}
            other => {
                return Err(AppError::new(
                    ErrorCode::WaDevtoolsInvalidRegex,
                    format!("不支持的正则标志位：`{other}`（支持 i / m / s / x）"),
                ));
            }
        }
    }

    let re = builder.build().map_err(|err| {
        AppError::new(
            ErrorCode::WaDevtoolsInvalidRegex,
            format!("正则表达式语法错误：{err}"),
        )
    })?;

    let group_names: Vec<Option<String>> = re
        .capture_names()
        .map(|opt| opt.map(String::from))
        .collect();

    let mut matches = Vec::new();
    let mut total_matches = 0usize;
    const MAX_MATCHES: usize = 500;

    for caps in re.captures_iter(text) {
        total_matches += 1;
        if matches.len() >= MAX_MATCHES {
            continue;
        }
        let Some(whole) = caps.get(0) else {
            continue;
        };

        let mut groups = Vec::new();
        for idx in 1..caps.len() {
            let name = group_names.get(idx).cloned().flatten();
            if let Some(m) = caps.get(idx) {
                groups.push(RegexCaptureGroup {
                    index: idx,
                    name,
                    text: Some(m.as_str().to_string()),
                    start: Some(byte_to_char_offset(text, m.start())),
                    end: Some(byte_to_char_offset(text, m.end())),
                });
            } else {
                groups.push(RegexCaptureGroup {
                    index: idx,
                    name,
                    text: None,
                    start: None,
                    end: None,
                });
            }
        }

        matches.push(RegexMatchItem {
            index: total_matches - 1,
            full_match: whole.as_str().to_string(),
            start: byte_to_char_offset(text, whole.start()),
            end: byte_to_char_offset(text, whole.end()),
            groups,
        });
    }

    let replaced_preview = replacement.map(|rep| re.replace_all(text, rep).into_owned());

    Ok(RegexTestResult {
        matched: total_matches > 0,
        total_matches,
        truncated: total_matches > matches.len(),
        matches,
        replaced_preview,
    })
}

fn byte_to_char_offset(text: &str, byte_idx: usize) -> usize {
    text[..byte_idx.min(text.len())].chars().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_regex_named_groups_and_replace() -> Result<(), Box<dyn std::error::Error>> {
        let res = test_regex(
            r"(?P<user>[a-z]+)@(?P<host>[a-z.]+)",
            "i",
            "Contact Alice@example.com or Bob@weavow.dev",
            Some("$user [at] $host"),
        )?;
        assert_eq!(res.total_matches, 2);
        assert_eq!(res.matches[0].groups[0].name.as_deref(), Some("user"));
        assert_eq!(res.matches[0].groups[0].text.as_deref(), Some("Alice"));
        assert!(res
            .replaced_preview
            .as_deref()
            .is_some_and(|s| s.contains("Alice [at] example.com")));
        Ok(())
    }
}
