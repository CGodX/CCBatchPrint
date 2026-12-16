//! 页码范围解析：`2-4,7,10-`、`-3`、`奇数`/`odd`、`偶数`/`even`，空 = 全部。页码从 1 开始。

use crate::i18n::{self, Lang, t, tf};

/// 不展开虚拟页数。空格可分隔单页，但范围分隔符两边的空格不改变含义。
fn ranges(spec: &str, total: Option<usize>) -> Result<Vec<(usize, usize)>, String> {
    let normalized: String = spec
        .chars()
        .map(|c| match c {
            '，' | '；' | ';' | '、' => ',',
            '~' | '～' | '—' | '–' | '－' | '至' | '到' => '-',
            _ => c,
        })
        .collect();
    let mut compact = String::new();
    let mut space = false;
    for c in normalized.chars() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        if space && c.is_ascii_digit() && compact.ends_with(|c: char| c.is_ascii_digit()) {
            compact.push(',');
        }
        compact.push(c);
        space = false;
    }
    let mut result = vec![];
    for token in compact.split(',') {
        if token.is_empty() || token == "-" {
            return Err(t("pr_incomplete").into());
        }
        let num = |s: &str| -> Result<usize, String> {
            let n = s.parse::<usize>().map_err(|_| tf("pr_invalid_token", &[("token", s)]))?;
            if n == 0 {
                return Err(t("pr_starts_at_1").into());
            }
            if let Some(t) = total
                && n > t
            {
                return Err(tf("pr_out_of_range", &[("page", &n.to_string()), ("total", &t.to_string())]));
            }
            Ok(n)
        };
        let (a, b) = if let Some((a, b)) = token.split_once('-') {
            (if a.is_empty() { 1 } else { num(a)? }, if b.is_empty() { total.unwrap_or(usize::MAX) } else { num(b)? })
        } else {
            let n = num(token)?;
            (n, n)
        };
        result.push((a.min(b), a.max(b)));
    }
    Ok(result)
}

fn keyword(spec: &str) -> Option<(usize, usize)> {
    let low = spec.trim().to_lowercase();
    match low.as_str() {
        "" | "全部" | "all" => return Some((0, 1)),
        "奇数" | "奇数页" | "奇數" | "奇數頁" | "odd" => return Some((0, 2)),
        "偶数" | "偶数页" | "偶數" | "偶數頁" | "even" => return Some((1, 2)),
        _ => {}
    }
    for &lang in Lang::ALL {
        if low == i18n::t_for(lang, "pr_odd_pages").to_lowercase() {
            return Some((0, 2));
        }
        if low == i18n::t_for(lang, "pr_even_pages").to_lowercase() {
            return Some((1, 2));
        }
        if low == i18n::t_for(lang, "pr_all_pages").to_lowercase() {
            return Some((0, 1));
        }
    }
    None
}

pub fn validate(spec: &str, total: Option<usize>) -> Result<(), String> {
    if let Some((start, _)) = keyword(spec) {
        if total.is_some_and(|n| start >= n) {
            return Err(t("pr_no_pages").into());
        }
        Ok(())
    } else {
        ranges(spec, total).map(|_| ())
    }
}

pub fn parse(spec: &str, total: usize) -> Result<Vec<usize>, String> {
    if let Some((start, step)) = keyword(spec) {
        validate(spec, Some(total))?;
        return Ok((start..total).step_by(step).collect());
    }
    let mut seen = vec![false; total];
    let mut out = vec![];
    for (a, b) in ranges(spec, Some(total))? {
        for p in a - 1..b {
            if !seen[p] {
                seen[p] = true;
                out.push(p);
            }
        }
    }
    Ok(out)
}

/// 列表里显示的简短描述，如 “第 2-4 页（3/12）”
pub fn describe(spec: &str, total: Option<usize>) -> Option<String> {
    let spec = spec.trim();
    if spec.is_empty() || spec == "全部" {
        return None;
    }
    let label = match keyword(spec) {
        Some((0, 1)) => return None,
        Some((0, 2)) => t("pr_odd_pages").to_string(),
        Some((1, 2)) => t("pr_even_pages").to_string(),
        _ => tf("pr_desc_pending", &[("spec", spec)]),
    };
    match total {
        Some(t) => match parse(spec, t) {
            Ok(v) => Some(format!("{label} ({}/{})", v.len(), t)),
            Err(_) => Some(tf("pr_invalid_suffix", &[("label", &label)])),
        },
        None => Some(label),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn ranges() {
        crate::i18n::init(Some("zh-CN"));
        assert_eq!(super::describe("奇数页", Some(5)).as_deref(), Some("奇数页 (3/5)"));
        assert_eq!(parse("奇数页", 5).unwrap(), vec![0, 2, 4]);
        assert_eq!(parse("偶数页", 5).unwrap(), vec![1, 3]);
        assert_eq!(parse("", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse("2-4", 10).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse("1,3,5-6", 10).unwrap(), vec![0, 2, 4, 5]);
        assert_eq!(parse("8-", 10).unwrap(), vec![7, 8, 9]);
        assert_eq!(parse("-2", 10).unwrap(), vec![0, 1]);
        assert_eq!(parse("2～3，5", 10).unwrap(), vec![1, 2, 4]);
        assert_eq!(parse("奇数", 5).unwrap(), vec![0, 2, 4]);
        assert_eq!(parse("even", 5).unwrap(), vec![1, 3]);
        assert_eq!(parse("4-2", 10).unwrap(), vec![1, 2, 3]);
        assert!(parse("5-20", 6).is_err());
        assert!(parse("8-", 5).is_err());
        assert!(parse("偶数页", 1).is_err());
        assert_eq!(parse("2 - 4", 5).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse("1， 3 至 4", 5).unwrap(), vec![0, 2, 3]);
        assert!(parse("-", 5).is_err());
        assert!(parse("20", 6).is_err());
        assert!(parse("abc", 6).is_err());
        assert!(parse("0", 6).is_err());
    }
}
