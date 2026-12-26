//! 排版引擎：把“源页面序列”排成“纸张序列”。预览、打印、导出 PDF 共用同一份结果。
//!
//! - 1 版：每页一张纸，按页面宽高自动选方向，支持适应/铺满/实际大小
//! - N 合 1：按首页比例自动选择纸张方向和网格（如横版发票 2 合 1 → 纵向 A4 上下两格），
//!   格内自动旋转 90° 以最大化利用
//!
//! 坐标统一用“相对纸张的比例”（0..1），与设备分辨率无关。

use crate::layout::{self, Geometry, Rect};
use crate::model::{Nup, Orientation, PageOrient, PrintSettings};

/// 格与格之间的间距
const GAP_MM: f64 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct SrcPage {
    /// 属于第几个输入项
    pub item: usize,
    /// 该项内的页索引
    pub page: usize,
    pub column: Option<crate::columns::Column>,
    /// 页面物理尺寸（英寸）
    pub size_in: (f64, f64),
}

/// 相对纸张的矩形（0..1）
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl NRect {
    fn from_px(r: &Rect, g: &Geometry) -> Self {
        Self { x: r.x / g.phys_w, y: r.y / g.phys_h, w: r.w / g.phys_w, h: r.h / g.phys_h }
    }
    /// 换算到给定尺寸的画布
    pub fn scale(&self, w: f64, h: f64) -> Rect {
        Rect { x: self.x * w, y: self.y * h, w: self.w * w, h: self.h * h }
    }
}

#[derive(Clone, Debug)]
pub struct Cell {
    pub src: SrcPage,
    pub rect: NRect,
    /// 逆时针旋转 90° 放入
    pub rotate: bool,
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub orient: PageOrient,
    pub geom: Geometry,
    pub cells: Vec<Cell>,
    /// 内容超出可打印区域
    pub overflow: bool,
}

impl Sheet {
    pub fn printable(&self) -> NRect {
        NRect::from_px(&self.geom.printable(), &self.geom)
    }
}

/// `geom(orient)` 返回该方向下的纸张几何（打印机真实值或模拟值）
pub fn plan(pages: &[SrcPage], s: &PrintSettings, geom: &mut dyn FnMut(PageOrient) -> Geometry) -> Vec<Sheet> {
    if pages.is_empty() {
        return Vec::new();
    }
    if s.nup == Nup::One {
        return pages
            .iter()
            .map(|p| {
                let orient = s.resolve_orient(p.size_in.0 > p.size_in.1);
                let g = geom(orient);
                let rect = layout::place(&g, p.size_in, s.fit);
                let overflow = !g.printable().contains_rect(&rect);
                Sheet { orient, geom: g, cells: vec![Cell { src: *p, rect: NRect::from_px(&rect, &g), rotate: false }], overflow }
            })
            .collect();
    }

    let (orient, rows, cols, g) = choose_grid(pages[0].size_in, s, geom);
    let n = rows * cols;
    let gap_x = GAP_MM / 25.4 * g.dpi_x;
    let gap_y = GAP_MM / 25.4 * g.dpi_y;
    let cell_w = (g.print_w - gap_x * (cols as f64 - 1.0)) / cols as f64;
    let cell_h = (g.print_h - gap_y * (rows as f64 - 1.0)) / rows as f64;

    pages
        .chunks(n)
        .map(|chunk| {
            let cells = chunk
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let (r, c) = (i / cols, i % cols);
                    let cx = g.off_x + c as f64 * (cell_w + gap_x);
                    let cy = g.off_y + r as f64 * (cell_h + gap_y);
                    let (pw, ph) = (p.size_in.0 * g.dpi_x, p.size_in.1 * g.dpi_y);
                    let (scale, rotate) = fit_cell(pw, ph, cell_w, cell_h);
                    let (w, h) = if rotate { (ph * scale, pw * scale) } else { (pw * scale, ph * scale) };
                    let rect = Rect { x: cx + (cell_w - w) / 2.0, y: cy + (cell_h - h) / 2.0, w, h };
                    Cell { src: *p, rect: NRect::from_px(&rect, &g), rotate }
                })
                .collect();
            Sheet { orient, geom: g, cells, overflow: false }
        })
        .collect()
}

/// 内容放进格子的缩放比例，以及是否需要旋转 90°
fn fit_cell(pw: f64, ph: f64, cw: f64, ch: f64) -> (f64, bool) {
    let straight = (cw / pw).min(ch / ph);
    let rotated = (cw / ph).min(ch / pw);
    if rotated > straight * 1.02 { (rotated, true) } else { (straight, false) }
}

fn choose_grid(first: (f64, f64), s: &PrintSettings, geom: &mut dyn FnMut(PageOrient) -> Geometry) -> (PageOrient, usize, usize, Geometry) {
    let orients: &[PageOrient] = match s.orientation {
        Orientation::Auto => &[PageOrient::Portrait, PageOrient::Landscape],
        Orientation::Portrait => &[PageOrient::Portrait],
        Orientation::Landscape => &[PageOrient::Landscape],
    };
    let mut best: Option<(f64, PageOrient, usize, usize, Geometry)> = None;
    for &o in orients {
        let g = geom(o);
        for &(rows, cols) in s.nup.grids() {
            let gap_x = GAP_MM / 25.4 * g.dpi_x;
            let gap_y = GAP_MM / 25.4 * g.dpi_y;
            let cw = (g.print_w - gap_x * (cols as f64 - 1.0)) / cols as f64;
            let ch = (g.print_h - gap_y * (rows as f64 - 1.0)) / rows as f64;
            let (scale, rotate) = fit_cell(first.0 * g.dpi_x, first.1 * g.dpi_y, cw, ch);
            // 同等利用率下优先不旋转（更符合阅读习惯）
            let scale = if rotate { scale * 0.97 } else { scale };
            if best.as_ref().is_none_or(|b| scale > b.0 * 1.001) {
                best = Some((scale, o, rows, cols, g));
            }
        }
    }
    let (_, o, r, c, g) = best.expect("至少一种布局");
    (o, r, c, g)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Paper;

    fn geom(o: PageOrient) -> Geometry {
        Geometry::fallback(Paper::A4, o)
    }

    #[test]
    fn invoices_two_up_on_portrait() {
        // 电子发票约 A5 横版（210×140mm）
        let inv = (210.0 / 25.4, 140.0 / 25.4);
        let pages: Vec<SrcPage> = (0..3).map(|i| SrcPage { column: None, item: i, page: 0, size_in: inv }).collect();
        let s = PrintSettings { nup: Nup::Two, ..Default::default() };
        let sheets = plan(&pages, &s, &mut geom);
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[0].orient, PageOrient::Portrait);
        assert_eq!(sheets[0].cells.len(), 2);
        assert!(!sheets[0].cells[0].rotate);
        assert!(sheets[0].cells[1].rect.y > sheets[0].cells[0].rect.y);
        assert_eq!(sheets[1].cells.len(), 1);
    }

    #[test]
    fn portrait_pages_two_up_go_landscape() {
        let a4 = (8.27, 11.69);
        let pages: Vec<SrcPage> = (0..2).map(|i| SrcPage { column: None, item: 0, page: i, size_in: a4 }).collect();
        let s = PrintSettings { nup: Nup::Two, ..Default::default() };
        let sheets = plan(&pages, &s, &mut geom);
        assert_eq!(sheets[0].orient, PageOrient::Landscape);
        assert!(sheets[0].cells[1].rect.x > sheets[0].cells[0].rect.x);
    }

    #[test]
    fn rotate_into_cell() {
        // 横版页面强制放进纵向纸张 4 合 1 以外的竖格时应旋转
        let land = (11.69, 8.27);
        let pages = vec![SrcPage { column: None, item: 0, page: 0, size_in: land }; 2];
        let s = PrintSettings { nup: Nup::Two, orientation: Orientation::Landscape, ..Default::default() };
        let sheets = plan(&pages, &s, &mut geom);
        assert!(sheets[0].cells[0].rotate);
    }

    #[test]
    fn single_page_auto_orientation() {
        let pages = vec![
            SrcPage { column: None, item: 0, page: 0, size_in: (8.27, 11.69) },
            SrcPage { column: None, item: 0, page: 1, size_in: (11.69, 8.27) },
        ];
        let sheets = plan(&pages, &PrintSettings::default(), &mut geom);
        assert_eq!(sheets[0].orient, PageOrient::Portrait);
        assert_eq!(sheets[1].orient, PageOrient::Landscape);
    }
}
