//! 行级双栏文本 Diff 引擎（基于 LCS + 前后缀裁剪优化，纯 Rust 零外部依赖）。

use serde::{Deserialize, Serialize};

/// 单行差异类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TextDiffKind {
    /// 两侧一致。
    Equal,
    /// 右侧新增行。
    Insert,
    /// 左侧删除行。
    Delete,
}

/// 单条行级 Diff 输出记录。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDiffLine {
    /// 差异类别。
    pub kind: TextDiffKind,
    /// 左侧行号（1-based，新增行时为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_line: Option<usize>,
    /// 右侧行号（1-based，删除行时为空）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_line: Option<usize>,
    /// 行文本正文。
    pub text: String,
}

/// 双栏文本 Diff 汇总结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextDiffResult {
    /// 新增行数。
    pub added_lines: usize,
    /// 删除行数。
    pub removed_lines: usize,
    /// 未变化行数。
    pub unchanged_lines: usize,
    /// 行级差异清单。
    pub lines: Vec<TextDiffLine>,
}

/// 执行行级文本差异对比，支持忽略空白与忽略大小写。
pub fn diff_text(
    left: &str,
    right: &str,
    ignore_whitespace: bool,
    ignore_case: bool,
) -> TextDiffResult {
    let left_lines: Vec<&str> = split_lines(left);
    let right_lines: Vec<&str> = split_lines(right);

    let left_keys: Vec<String> = left_lines
        .iter()
        .map(|l| normalize_line(l, ignore_whitespace, ignore_case))
        .collect();
    let right_keys: Vec<String> = right_lines
        .iter()
        .map(|r| normalize_line(r, ignore_whitespace, ignore_case))
        .collect();

    // 先裁剪共同前缀与共同后缀，大幅缩减核心 DP 规模。
    let mut prefix = 0usize;
    let min_len = left_keys.len().min(right_keys.len());
    while prefix < min_len && left_keys[prefix] == right_keys[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    while suffix < (left_keys.len() - prefix)
        && suffix < (right_keys.len() - prefix)
        && left_keys[left_keys.len() - 1 - suffix] == right_keys[right_keys.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let l_mid_end = left_keys.len() - suffix;
    let r_mid_end = right_keys.len() - suffix;

    let mut result_lines = Vec::with_capacity(left_lines.len() + right_lines.len());

    for (idx, line) in left_lines.iter().enumerate().take(prefix) {
        result_lines.push(TextDiffLine {
            kind: TextDiffKind::Equal,
            old_line: Some(idx + 1),
            new_line: Some(idx + 1),
            text: (*line).to_string(),
        });
    }

    let l_slice = &left_keys[prefix..l_mid_end];
    let r_slice = &right_keys[prefix..r_mid_end];

    // 超大矩阵（> 4,000,000 单元格）降级为快速逐行对齐，防止内存峰值过高。
    if l_slice.len().saturating_mul(r_slice.len()) <= 4_000_000 {
        append_lcs_middle(
            &left_lines[prefix..l_mid_end],
            &right_lines[prefix..r_mid_end],
            l_slice,
            r_slice,
            prefix,
            &mut result_lines,
        );
    } else {
        for (i, line) in left_lines[prefix..l_mid_end].iter().enumerate() {
            result_lines.push(TextDiffLine {
                kind: TextDiffKind::Delete,
                old_line: Some(prefix + i + 1),
                new_line: None,
                text: (*line).to_string(),
            });
        }
        for (j, line) in right_lines[prefix..r_mid_end].iter().enumerate() {
            result_lines.push(TextDiffLine {
                kind: TextDiffKind::Insert,
                old_line: None,
                new_line: Some(prefix + j + 1),
                text: (*line).to_string(),
            });
        }
    }

    for k in 0..suffix {
        let old_idx = l_mid_end + k;
        let new_idx = r_mid_end + k;
        result_lines.push(TextDiffLine {
            kind: TextDiffKind::Equal,
            old_line: Some(old_idx + 1),
            new_line: Some(new_idx + 1),
            text: left_lines[old_idx].to_string(),
        });
    }

    let mut added_lines = 0;
    let mut removed_lines = 0;
    let mut unchanged_lines = 0;
    for line in &result_lines {
        match line.kind {
            TextDiffKind::Equal => unchanged_lines += 1,
            TextDiffKind::Insert => added_lines += 1,
            TextDiffKind::Delete => removed_lines += 1,
        }
    }

    TextDiffResult {
        added_lines,
        removed_lines,
        unchanged_lines,
        lines: result_lines,
    }
}

fn append_lcs_middle(
    left_orig: &[&str],
    right_orig: &[&str],
    left_keys: &[String],
    right_keys: &[String],
    base_offset: usize,
    out: &mut Vec<TextDiffLine>,
) {
    let m = left_keys.len();
    let n = right_keys.len();
    let cols = n + 1;
    let mut dp = vec![0u32; (m + 1) * cols];

    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * cols + j] = if left_keys[i] == right_keys[j] {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }

    let (mut i, mut j) = (0usize, 0usize);
    while i < m && j < n {
        if left_keys[i] == right_keys[j] {
            out.push(TextDiffLine {
                kind: TextDiffKind::Equal,
                old_line: Some(base_offset + i + 1),
                new_line: Some(base_offset + j + 1),
                text: left_orig[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
            out.push(TextDiffLine {
                kind: TextDiffKind::Delete,
                old_line: Some(base_offset + i + 1),
                new_line: None,
                text: left_orig[i].to_string(),
            });
            i += 1;
        } else {
            out.push(TextDiffLine {
                kind: TextDiffKind::Insert,
                old_line: None,
                new_line: Some(base_offset + j + 1),
                text: right_orig[j].to_string(),
            });
            j += 1;
        }
    }

    while i < m {
        out.push(TextDiffLine {
            kind: TextDiffKind::Delete,
            old_line: Some(base_offset + i + 1),
            new_line: None,
            text: left_orig[i].to_string(),
        });
        i += 1;
    }
    while j < n {
        out.push(TextDiffLine {
            kind: TextDiffKind::Insert,
            old_line: None,
            new_line: Some(base_offset + j + 1),
            text: right_orig[j].to_string(),
        });
        j += 1;
    }
}

fn split_lines(input: &str) -> Vec<&str> {
    if input.is_empty() {
        return Vec::new();
    }
    input
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .collect()
}

fn normalize_line(line: &str, ignore_whitespace: bool, ignore_case: bool) -> String {
    let mut s = if ignore_whitespace {
        line.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        line.to_string()
    };
    if ignore_case {
        s = s.to_ascii_lowercase();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_line_diff_basic_and_ignore_whitespace() {
        let res = diff_text(
            "line1\nold\nline3",
            "line1\nnew\nline3\nline4",
            false,
            false,
        );
        assert_eq!(res.unchanged_lines, 2);
        assert_eq!(res.removed_lines, 1);
        assert_eq!(res.added_lines, 2);

        let ws = diff_text("  hello   world  ", "hello world", true, false);
        assert_eq!(ws.added_lines, 0);
        assert_eq!(ws.removed_lines, 0);
        assert_eq!(ws.unchanged_lines, 1);
    }
}
