//! 页面几何与排版：预览和打印共用同一套计算，保证“所见即所得”。

use crate::model::{Fit, PageOrient, Paper};

/// 打印机在某纸张 + 方向下的几何信息（单位：设备像素）。
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub dpi_x: f64,
    pub dpi_y: f64,
    /// 物理纸张尺寸
    pub phys_w: f64,
    pub phys_h: f64,
    /// 可打印区域相对纸张左上角的偏移
    pub off_x: f64,
    pub off_y: f64,
    /// 可打印区域尺寸
    pub print_w: f64,
    pub print_h: f64,
}

impl Geometry {
    /// 没有打印机时的模拟几何：600 DPI，四周 4.2mm 不可打印边距。
    pub fn fallback(paper: Paper, orient: PageOrient) -> Self {
        let (mut w_mm, mut h_mm) = paper_mm(paper);
        if orient == PageOrient::Landscape {
            std::mem::swap(&mut w_mm, &mut h_mm);
        }
        let dpi = 600.0;
        let px = |mm: f64| mm / 25.4 * dpi;
        let margin = px(4.2);
        Self {
            dpi_x: dpi,
            dpi_y: dpi,
            phys_w: px(w_mm),
            phys_h: px(h_mm),
            off_x: margin,
            off_y: margin,
            print_w: px(w_mm) - 2.0 * margin,
            print_h: px(h_mm) - 2.0 * margin,
        }
    }

    pub fn paper_size_mm(&self) -> (f64, f64) {
        (self.phys_w / self.dpi_x * 25.4, self.phys_h / self.dpi_y * 25.4)
    }

    pub fn printable(&self) -> Rect {
        Rect { x: self.off_x, y: self.off_y, w: self.print_w, h: self.print_h }
    }
}

pub fn paper_mm(paper: Paper) -> (f64, f64) {
    match paper {
        Paper::A3 => (297.0, 420.0),
        Paper::A5 => (148.0, 210.0),
        Paper::Letter => (215.9, 279.4),
        Paper::A4 | Paper::PrinterDefault => (210.0, 297.0),
    }
}

/// 常见纸张名称（用于预览提示）
pub fn paper_name(w_mm: f64, h_mm: f64) -> String {
    let (a, b) = if w_mm < h_mm { (w_mm, h_mm) } else { (h_mm, w_mm) };
    let known = [("A3", 297.0, 420.0), ("A4", 210.0, 297.0), ("A5", 148.0, 210.0), ("Letter", 215.9, 279.4), ("Legal", 215.9, 355.6), ("B5", 182.0, 257.0)];
    for (name, kw, kh) in known {
        if (a - kw).abs() < 3.0 && (b - kh).abs() < 3.0 {
            return name.to_string();
        }
    }
    format!("{:.0}×{:.0}mm", w_mm, h_mm)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains_rect(&self, o: &Rect) -> bool {
        let e = 0.5;
        o.x >= self.x - e && o.y >= self.y - e && o.x + o.w <= self.x + self.w + e && o.y + o.h <= self.y + self.h + e
    }
}

/// 计算内容在纸张上的位置（相对纸张物理左上角，设备像素）。
/// `content_in`：内容的物理尺寸（英寸）。
pub fn place(g: &Geometry, content_in: (f64, f64), fit: Fit) -> Rect {
    let (cw_in, ch_in) = (content_in.0.max(0.01), content_in.1.max(0.01));
    let cw = cw_in * g.dpi_x;
    let ch = ch_in * g.dpi_y;
    match fit {
        Fit::Fit | Fit::Fill => {
            let sx = g.print_w / cw;
            let sy = g.print_h / ch;
            let s = if fit == Fit::Fit { sx.min(sy) } else { sx.max(sy) };
            let (w, h) = (cw * s, ch * s);
            Rect { x: g.off_x + (g.print_w - w) / 2.0, y: g.off_y + (g.print_h - h) / 2.0, w, h }
        }
        Fit::Actual => Rect { x: (g.phys_w - cw) / 2.0, y: (g.phys_h - ch) / 2.0, w: cw, h: ch },
    }
}
