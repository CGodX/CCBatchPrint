//! 页码范围解析：`2-4,7,10-`、`-3`、`奇数`/`odd`、`偶数`/`even`，空 = 全部。页码从 1 开始。

/// 解析并返回从 0 开始的页索引（按输入顺序，去重）。
pub fn parse(spec: &str, total: usize) -> Result<Vec<usize>, String> {
    let spec = spec.trim();
    if total == 0 {
        return Ok(Vec::new());
    }
    if spec.is_empty() || spec == "全部" || spec.eq_ignore_ascii_case("all") {
        return Ok((0..total).collect());
    }
    match spec.to_lowercase().as_str() {
        "奇数" | "奇数页" | "odd" => return Ok((0..total).step_by(2).collect()),
        "偶数" | "偶数页" | "even" => return Ok((1..total).step_by(2).collect()),
        _ => {}
    }
    let mut out = Vec::new();
    let mut seen = vec![false; total];
    let normalized: String = spec
        .chars()
        .map(|c| match c {
            '，' | '；' | ';' | '、' | ' ' => ',',
            '~' | '～' | '—' | '–' | '－' | '至' | '到' => '-',
            _ => c,
        })
        .collect();
    for token in normalized.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        let (a, b) = match token.split_once('-') {
            Some((a, b)) => {
                let a = if a.trim().is_empty() { 1 } else { num(a)? };
                let b = if b.trim().is_empty() { total } else { num(b)? };
                (a, b)
            }
            None => {
                let n = num(token)?;
                (n, n)
            }
        };
        if a == 0 || b == 0 {
            return Err("页码从 1 开始".into());
        }
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        if lo > total {
            continue;
        }
        for p in lo..=hi.min(total) {
            if !seen[p - 1] {
                seen[p - 1] = true;
                out.push(p - 1);
            }
        }
    }
    if out.is_empty() {
        return Err(format!("范围内没有页面（共 {total} 页）"));
    }
    Ok(out)
}

fn num(s: &str) -> Result<usize, String> {
    s.trim().parse::<usize>().map_err(|_| format!("无法识别「{}」", s.trim()))
}

/// 只检查语法（不知道总页数时用）
pub fn validate(spec: &str) -> Result<(), String> {
    parse(spec, 100_000).map(|_| ())
}

/// 列表里显示的简短描述，如 “第 2-4 页（3/12）”
pub fn describe(spec: &str, total: Option<usize>) -> Option<String> {
    let spec = spec.trim();
    if spec.is_empty() || spec == "全部" {
        return None;
    }
    match total {
        Some(t) => match parse(spec, t) {
            Ok(v) => Some(format!("第 {} 页（{}/{}）", spec, v.len(), t)),
            Err(_) => Some(format!("第 {spec} 页（无效）")),
        },
        None => Some(format!("第 {spec} 页")),
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn ranges() {
        assert_eq!(parse("", 3).unwrap(), vec![0, 1, 2]);
        assert_eq!(parse("2-4", 10).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse("1,3,5-6", 10).unwrap(), vec![0, 2, 4, 5]);
        assert_eq!(parse("8-", 10).unwrap(), vec![7, 8, 9]);
        assert_eq!(parse("-2", 10).unwrap(), vec![0, 1]);
        assert_eq!(parse("2～3，5", 10).unwrap(), vec![1, 2, 4]);
        assert_eq!(parse("奇数", 5).unwrap(), vec![0, 2, 4]);
        assert_eq!(parse("even", 5).unwrap(), vec![1, 3]);
        assert_eq!(parse("4-2", 10).unwrap(), vec![1, 2, 3]);
        assert_eq!(parse("5-20", 6).unwrap(), vec![4, 5]);
        assert!(parse("20", 6).is_err());
        assert!(parse("abc", 6).is_err());
        assert!(parse("0", 6).is_err());
    }
}
