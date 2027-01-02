//! 图像在 EXIF 方向校正后按从左到右的顺序拆页。每列使用半开区间，保留全部像素。
use anyhow::{Result, ensure};
use image::{DynamicImage, GenericImageView};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub total: u32,
    pub index: usize,
    pub x: u32,
    pub width: u32,
}

pub fn split(img: &DynamicImage, count: u8) -> Result<Vec<Column>> {
    let (w, h) = img.dimensions();
    ensure!((2..=4).contains(&count) && w >= count as u32, "图片宽度不足，无法分栏");
    let n = count as u32;
    let target = w / n;
    let mut from = 0;
    let mut columns = Vec::with_capacity(count as usize);
    for i in 1..n {
        let center = (w as u64 * i as u64 / n as u64) as u32;
        let cut = gutter(img, center, target, h);
        columns.push(Column { total: w, index: columns.len(), x: from, width: cut - from });
        from = cut;
    }
    columns.push(Column { total: w, index: columns.len(), x: from, width: w - from });
    Ok(columns)
}

// 在等分线附近寻找连续的留白，忽略页边框、少量扫描噪点和页脚。
// 无明显栏间空隙时按等宽拆分，避免在照片或深色背景中任意偏移。
fn gutter(img: &DynamicImage, center: u32, target: u32, h: u32) -> u32 {
    let radius = target / 5;
    let left = center - radius;
    let right = center + radius;
    // 页眉、页脚的彩色通栏边框会让所有列都有墨迹，只统计中间的正文。
    let margin = h / 16;
    let rows = (margin..h - margin).step_by(h.div_ceil(1200).max(1) as usize);
    let tolerance = rows.len() / 200;
    let rule_height = rows.len().div_ceil(4).max(1);
    let min_gap = (target / 100).max(3);
    let max_rule_width = (target / 100).max(1);
    let mut previous = None;
    let mut peak = 0;
    let mut start = left;
    let mut best = (0, center);
    let mut consider = |width: u32, cut: u32| {
        let score = (width.min(target / 12) * 8).saturating_sub(cut.abs_diff(center));
        if score > best.0 {
            best = (score, cut);
        }
    };
    for x in left..=right {
        // 仅在可能紧邻留白时测量竖线高度，连续深色区域可提前停止采样。
        let width = x - start;
        let limit = if width >= min_gap || previous.is_some() { rule_height } else { tolerance + 1 };
        let ink = rows
            .clone()
            .filter(|&y| {
                let [r, g, b, a] = img.get_pixel(x, y).0;
                a > 64 && r.min(g).min(b) < 220
            })
            .take(limit)
            .count();
        if ink <= tolerance {
            continue;
        }
        if width >= min_gap && start > left {
            consider(width, start + width / 2);
            // 两段留白之间仅有窄而高的实线或虚线时，合并计分并沿该线切分。
            if let Some((prev_start, prev_end)) = previous
                && peak >= rule_height
            {
                consider(x - prev_start, prev_end + (start - prev_end) / 2);
            }
            previous = Some((start, x));
        } else if width > 0 || previous.is_some_and(|(_, end)| x - end >= max_rule_width) {
            previous = None;
        }
        peak = if width > 0 { ink } else { peak.max(ink) };
        start = x + 1;
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn follows_offset_gutters_without_losing_pixels() {
        let img = DynamicImage::ImageRgba8(RgbaImage::from_fn(1158, 100, |x, _| {
            if (409..441).contains(&x) || (780..794).contains(&x) { Rgba([255; 4]) } else { Rgba([0, 0, 0, 255]) }
        }));
        assert_eq!(
            split(&img, 3).unwrap(),
            [
                Column { total: 1158, index: 0, x: 0, width: 425 },
                Column { total: 1158, index: 1, x: 425, width: 362 },
                Column { total: 1158, index: 2, x: 787, width: 371 }
            ]
        );
    }

    #[test]
    fn follows_dotted_rules_inside_bordered_pages_with_alternating_margins() {
        for rules in [[588, 1067], [531, 1010]] {
            let img = DynamicImage::ImageRgba8(RgbaImage::from_fn(1600, 1132, |x, y| {
                if !(60..1072).contains(&y) {
                    return Rgba([190, 240, 210, 255]);
                }
                let in_gap = rules.iter().any(|&r| x.abs_diff(r) <= 15);
                let rule = rules.contains(&x) && y % 4 < 2;
                if rule || (!in_gap && y % 20 < 5) {
                    Rgba([0, 0, 0, 255])
                } else {
                    Rgba([255; 4])
                }
            }));
            let parts = split(&img, 3).unwrap();
            assert_eq!([parts[1].x, parts[2].x], rules);
        }
    }

    #[test]
    fn uniform_background_uses_equal_width_and_keeps_remainder() {
        let img = DynamicImage::new_rgb8(101, 25);
        let parts = split(&img, 3).unwrap();
        assert_eq!(parts.iter().map(|c| c.width).collect::<Vec<_>>(), [33, 34, 34]);
        assert!(split(&DynamicImage::new_rgb8(2, 7), 3).is_err());
    }
}

// Key 0 is the document default. One-based page overrides take precedence.
// Positions are stored in ten-thousandths of the original page width.
pub type Cuts = std::collections::BTreeMap<usize, Vec<u32>>;
pub fn manual(cuts: &Cuts, page: usize, count: u8, w: u32) -> Option<Vec<Column>> {
    let lines = cuts.get(&(page + 1)).or_else(|| cuts.get(&0))?;
    if lines.len() + 1 != count as usize || lines.is_empty() {
        return None;
    }
    let mut from = 0;
    let mut parts = Vec::new();
    for &v in lines.iter().chain([10000].iter()) {
        if v > 10000 {
            return None;
        }
        let to = ((v as u64 * w as u64 + 5000) / 10000) as u32;
        if to <= from {
            return None;
        }
        parts.push(Column { total: w, index: parts.len(), x: from, width: to - from });
        from = to;
    }
    Some(parts)
}
pub fn lines(parts: &[Column]) -> Vec<u32> {
    parts.iter().skip(1).map(|c| ((c.x as u64 * 10000 + c.total as u64 / 2) / c.total as u64) as u32).collect()
}
#[test]
fn page_override_wins_and_invalid_cuts_fall_back() {
    let mut cuts = Cuts::from([(0, vec![3200, 6700]), (2, vec![4000, 7000])]);
    assert_eq!(manual(&cuts, 0, 3, 100).unwrap()[0].width, 32);
    assert_eq!(manual(&cuts, 1, 3, 200).unwrap()[0].width, 80);
    cuts.insert(2, vec![7200, 7000]);
    assert!(manual(&cuts, 1, 3, 100).is_none());
}
