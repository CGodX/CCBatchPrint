//! 导出合并 PDF：PDF/Office 页面以矢量方式写入（1 版时原样复制页面，N 合 1 时作为 XObject 缩放放入格子），
//! 图片与文本以位图写入；选择“黑白”时整张纸栅格化为灰度图，保证输出确实是黑白。

use crate::i18n::tf;
use crate::plan::{Cell, Sheet};
use crate::render::{self, Doc};
use anyhow::{Result, anyhow};
use image::{DynamicImage, Rgba, RgbaImage};
use pdfium_render::prelude::*;

/// 位图内容的导出分辨率
const RASTER_DPI: f64 = 220.0;
/// 黑白整页栅格化分辨率
const MONO_DPI: f64 = 200.0;

pub struct PdfWriter {
    doc: PdfDocument<'static>,
}

fn pt(v: f64) -> PdfPoints {
    PdfPoints::new(v as f32)
}

impl PdfWriter {
    pub fn new(pdfium: &'static Pdfium) -> Result<Self> {
        Ok(Self { doc: pdfium.create_new_pdf().map_err(|e| anyhow!("{}", tf("err_pdf_create", &[("err", &e.to_string())])))? })
    }

    pub fn page_count(&self) -> usize {
        self.doc.pages().len().max(0) as usize
    }

    /// 原样复制一页（保留矢量、链接、批注）
    pub fn copy_page(&mut self, src: &PdfDocument<'static>, page: usize) -> Result<()> {
        let idx = self.doc.pages().len();
        self.doc
            .pages_mut()
            .copy_page_range_from_document(src, (page as PdfPageIndex)..=(page as PdfPageIndex), idx)
            .map_err(|e| anyhow!("{}", tf("err_pdf_copy", &[("err", &e.to_string())])))
    }

    /// 写入一张排好版的纸。`doc_of(cell)` 返回格子对应的文档。
    pub fn write_sheet<'d>(&mut self, sheet: &Sheet, mono: bool, mut doc_of: impl FnMut(&Cell) -> Result<&'d Doc>) -> Result<()> {
        let g = &sheet.geom;
        let (w_pt, h_pt) = (g.phys_w / g.dpi_x * 72.0, g.phys_h / g.dpi_y * 72.0);
        let mut page = self
            .doc
            .pages_mut()
            .create_page_at_end(PdfPagePaperSize::new_custom(pt(w_pt), pt(h_pt)))
            .map_err(|e| anyhow!("{e}"))?;

        if mono {
            // 整张纸栅格化为灰度
            let k = MONO_DPI / 72.0;
            let (cw, ch) = ((w_pt * k).round() as u32, (h_pt * k).round() as u32);
            let mut canvas = RgbaImage::from_pixel(cw, ch, Rgba([255, 255, 255, 255]));
            for cell in &sheet.cells {
                let r = cell.rect.scale(cw as f64, ch as f64);
                let img = doc_of(cell)?.render_cell(&cell.src, r.w.round().max(1.0) as u32, r.h.round().max(1.0) as u32, cell.rotate)?;
                image::imageops::overlay(&mut canvas, &img, r.x.round() as i64, r.y.round() as i64);
            }
            render::to_grayscale(&mut canvas);
            let gray = DynamicImage::ImageLuma8(DynamicImage::ImageRgba8(canvas).into_luma8());
            let mut obj = PdfPageImageObject::new(&self.doc, &gray).map_err(|e| anyhow!("{e}"))?;
            obj.apply_matrix(PdfMatrix::new(w_pt as f32, 0.0, 0.0, h_pt as f32, 0.0, 0.0)).map_err(|e| anyhow!("{e}"))?;
            page.objects_mut().add_image_object(obj).map_err(|e| anyhow!("{e}"))?;
            return Ok(());
        }

        for cell in &sheet.cells {
            let r = cell.rect.scale(w_pt, h_pt);
            let (x0, y0) = (r.x, h_pt - (r.y + r.h));
            let doc = doc_of(cell)?;
            // PDF 页面：作为 XObject 矢量放入（带页面旋转属性的页面退回位图）
            if let Doc::Pdf(src) = doc {
                let mut src_page = src.pages().get(cell.src.page as PdfPageIndex).map_err(|e| anyhow!("{e}"))?;
                let unrotated = matches!(src_page.rotation(), Ok(PdfPageRenderRotation::None));
                if unrotated && cell.src.column.is_none() {
                    let (sw, sh) = (src_page.width().value as f64, src_page.height().value as f64);
                    // objects_mut() 的生命周期与文档一致，才能把 XObject 放入另一个文档
                    let mut obj = src_page.objects_mut().copy_into_x_object_form_object(&mut self.doc).map_err(|e| anyhow!("{e}"))?;
                    obj.apply_matrix(matrix(x0, y0, r.w, r.h, sw, sh, cell.rotate)).map_err(|e| anyhow!("{e}"))?;
                    page.objects_mut().add_object(obj).map_err(|e| anyhow!("{e}"))?;
                    continue;
                }
            }
            let k = RASTER_DPI / 72.0;
            let img = doc.render_cell(&cell.src, (r.w * k).round().max(1.0) as u32, (r.h * k).round().max(1.0) as u32, cell.rotate)?;
            let rgb = DynamicImage::ImageRgb8(DynamicImage::ImageRgba8(img).into_rgb8());
            let mut obj = PdfPageImageObject::new(&self.doc, &rgb).map_err(|e| anyhow!("{e}"))?;
            obj.apply_matrix(matrix(x0, y0, r.w, r.h, 1.0, 1.0, false)).map_err(|e| anyhow!("{e}"))?;
            page.objects_mut().add_image_object(obj).map_err(|e| anyhow!("{e}"))?;
        }
        Ok(())
    }

    pub fn save(&self, path: &std::path::Path) -> Result<()> {
        self.doc.save_to_file(path).map_err(|e| anyhow!("{}", tf("err_pdf_save", &[("err", &e.to_string())])))
    }
}

/// 把尺寸为 sw×sh 的对象放入 (x0, y0, w, h)（PDF 坐标，原点左下）；rotate = 逆时针 90°
fn matrix(x0: f64, y0: f64, w: f64, h: f64, sw: f64, sh: f64, rotate: bool) -> PdfMatrix {
    let f = |v: f64| v as f32;
    if rotate {
        PdfMatrix::new(0.0, f(h / sw), f(-w / sh), 0.0, f(x0 + w), f(y0))
    } else {
        PdfMatrix::new(f(w / sw), 0.0, 0.0, f(h / sh), f(x0), f(y0))
    }
}
