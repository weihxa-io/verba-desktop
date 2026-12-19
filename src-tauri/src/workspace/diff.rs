//! 逐行差异（LCS）与 unified diff。移植自 TextDiff.swift。

use crate::i18n::t;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffOp {
    Equal,
    Delete,
    Insert,
}

#[derive(Debug, Clone)]
pub struct DiffLine {
    pub op: DiffOp,
    pub text: String,
}

pub fn diff(old: &str, new: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = old.split('\n').collect();
    let b: Vec<&str> = new.split('\n').collect();
    if a.len() * b.len() > 1_000_000 {
        return fallback(&a, &b);
    }
    let n = a.len();
    let m = b.len();
    let mut dp = vec![vec![0usize; m + 1]; n + 1];
    let mut i = n;
    while i > 0 {
        i -= 1;
        let mut j = m;
        while j > 0 {
            j -= 1;
            dp[i][j] = if a[i] == b[j] {
                dp[i + 1][j + 1] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut result = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if a[i] == b[j] {
            result.push(DiffLine {
                op: DiffOp::Equal,
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            result.push(DiffLine {
                op: DiffOp::Delete,
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            result.push(DiffLine {
                op: DiffOp::Insert,
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < n {
        result.push(DiffLine {
            op: DiffOp::Delete,
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < m {
        result.push(DiffLine {
            op: DiffOp::Insert,
            text: b[j].to_string(),
        });
        j += 1;
    }
    result
}

fn fallback(a: &[&str], b: &[&str]) -> Vec<DiffLine> {
    let mut result: Vec<DiffLine> = a
        .iter()
        .map(|s| DiffLine {
            op: DiffOp::Delete,
            text: s.to_string(),
        })
        .collect();
    result.extend(b.iter().map(|s| DiffLine {
        op: DiffOp::Insert,
        text: s.to_string(),
    }));
    result
}

/// 生成带 +/- 前缀与行号的文本 diff（上下文折叠、超长截断）。
pub fn unified(old: &str, new: &str) -> String {
    unified_with(old, new, 3, 400)
}

pub fn unified_with(old: &str, new: &str, context: usize, max_lines: usize) -> String {
    let lines = diff(old, new);
    let mut keep = vec![false; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        if line.op != DiffOp::Equal {
            let lo = index.saturating_sub(context);
            let hi = (index + context).min(lines.len().saturating_sub(1));
            for k in lo..=hi {
                keep[k] = true;
            }
        }
    }
    let mut out: Vec<String> = Vec::new();
    let mut last_kept: isize = -2;
    let mut old_no = 1usize;
    let mut new_no = 1usize;
    for (index, line) in lines.iter().enumerate() {
        if keep[index] {
            if last_kept != -2 && (index as isize) - last_kept > 1 {
                out.push("@@ …".to_string());
            }
            match line.op {
                DiffOp::Equal => out.push(format!("  {:>5}  {}", new_no, line.text)),
                DiffOp::Delete => out.push(format!("- {:>5}  {}", old_no, line.text)),
                DiffOp::Insert => out.push(format!("+ {:>5}  {}", new_no, line.text)),
            }
            last_kept = index as isize;
            if out.len() >= max_lines {
                out.push("…（差异过长，已截断）".to_string());
                break;
            }
        }
        match line.op {
            DiffOp::Equal => {
                old_no += 1;
                new_no += 1;
            }
            DiffOp::Delete => old_no += 1,
            DiffOp::Insert => new_no += 1,
        }
    }
    if out.is_empty() {
        t("（无变化）", "(no changes)").to_string()
    } else {
        out.join("\n")
    }
}

pub fn summary(old: &str, new: &str) -> (usize, usize) {
    let lines = diff(old, new);
    let mut added = 0;
    let mut removed = 0;
    for line in lines {
        if line.op == DiffOp::Insert {
            added += 1;
        }
        if line.op == DiffOp::Delete {
            removed += 1;
        }
    }
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_basic() {
        let d = unified("a\nb\nc", "a\nB\nc");
        assert!(d.contains("- "));
        assert!(d.contains("+ "));
    }

    #[test]
    fn summary_counts() {
        let (a, r) = summary("x\ny", "x\nz");
        assert_eq!(a, 1);
        assert_eq!(r, 1);
    }
}
