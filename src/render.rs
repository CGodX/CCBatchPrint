//! 文档加载与页面渲染（PDF / 图片 / 文本），输出 RGBA 位图。

use crate::i18n::{t, tf};
use crate::model::FileKind;
use anyhow::{Context, Result, anyhow, bail};
use image::{DynamicImage, ImageDecoder, RgbaImage, imageops::FilterType};
use pdfium_render::prelude::*;
use std::path::Path;

pub enum Doc {
    Pdf(PdfDocument<'static>),
    Image(DynamicImage),
    Text(TextDoc),
}

impl Doc {
    pub fn open(pdfium: Option<&'static Pdfium>, path: &Path, kind: FileKind) -> Result<Doc> {
        match kind {
            FileKind::Pdf => {
                let pdfium = pdfium.ok_or_else(|| anyhow!("{}", t("err_pdfium_missing")))?;
                let doc = pdfium
                    .load_pdf_from_file(path, None)
                    .map_err(|e| anyhow!("{}", tf("err_pdf_open", &[("err", &e.to_string())])))?;
                Ok(Doc::Pdf(doc))
            }
            FileKind::Image => {
                let mut dec = image::ImageReader::open(path)?
                    .with_guessed_format()?
                    .into_decoder()
                    .context(t("err_image_decode"))?;
                let orient = dec.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
                let mut img = DynamicImage::from_decoder(dec).context(t("err_image_decode"))?;
                img.apply_orientation(orient);
                Ok(Doc::Image(img))
            }
            FileKind::Text => Ok(Doc::Text(TextDoc::load(path)?)),
            FileKind::Office => bail!("{}", t("err_office_not_converted")),
        }
    }

    /// 渲染一个格子的内容：目标尺寸 w×h（已旋转后的尺寸），rotate = 逆时针旋转 90°
    pub fn render_cell(&self, src: &crate::plan::SrcPage, w: u32, h: u32, rotate: bool) -> Result<RgbaImage> {
        if rotate {
            Ok(image::imageops::rotate270(&self.render(src, h, w)?))
        } else {
            self.render(src, w, h)
        }
    }

    pub fn page_count(&self) -> usize {
        match self {
            Doc::Pdf(d) => d.pages().len().max(0) as usize,
            Doc::Image(_) => 1,
            Doc::Text(t) => t.pages.len().max(1),
        }
    }

    /// 页面物理尺寸（英寸）
    pub fn page_size_in(&self, i: usize) -> Result<(f64, f64)> {
        match self {
            Doc::Pdf(d) => {
                let page = d.pages().get(i as _).map_err(|e| anyhow!("{e}"))?;
                Ok((page.width().value as f64 / 72.0, page.height().value as f64 / 72.0))
            }
            // 图片按 96 DPI 计算“实际大小”
            Doc::Image(img) => Ok((img.width() as f64 / 96.0, img.height() as f64 / 96.0)),
            Doc::Text(_) => Ok((TextDoc::PAGE_W_PT / 72.0, TextDoc::PAGE_H_PT / 72.0)),
        }
    }

    // Split detection and the interactive editor use the same unscaled page coordinates.
    pub fn guide(&self,i:usize)->Result<DynamicImage>{
        let size=self.page_size_in(i)?;
        let scale=1600./size.0.max(size.1);
        let src=crate::plan::SrcPage{item:0,page:i,column:None,size_in:size};
        Ok(DynamicImage::ImageRgba8(self.render(&src,(size.0*scale).round() as u32,(size.1*scale).round() as u32)?))
    }

    /// 把第 i 页渲染为 w×h 的 RGBA 位图（白底）。
    fn render(&self, src: &crate::plan::SrcPage, w: u32, h: u32) -> Result<RgbaImage> {
        let i=src.page;
        let (w, h) = (w.max(1), h.max(1));
        match self {
            Doc::Pdf(d) => {
                let page = d.pages().get(i as _).map_err(|e| anyhow!("{e}"))?;
                if let Some(col)=src.column{
                    // Render only this strip at output resolution, including PDF form fields.
                    let full=(w as f64*col.total as f64/col.width as f64).round();
                    anyhow::ensure!(full<=i32::MAX as f64,"分栏过窄");
                    let left=(full*col.x as f64/col.total as f64).round() as i32;
                    let cfg=PdfRenderConfig::new().set_target_size(full as _,h as _).render_form_data(true).set_origin(-left,0);
                    let mut bmp=PdfBitmap::empty(w as _,h as _,PdfBitmapFormat::BGRA).map_err(|e|anyhow!("{e}"))?;
                    page.render_into_bitmap_with_config(&mut bmp,&cfg).map_err(|e|anyhow!("PDF 分栏渲染失败：{e}"))?;
                    return Ok(flatten_white(bmp.as_image().map_err(|e|anyhow!("{e}"))?.into_rgba8()))
                }
                let cfg = PdfRenderConfig::new().set_target_size(w as _, h as _).render_form_data(true);
                let bmp = page.render_with_config(&cfg).map_err(|e| anyhow!("{}", tf("err_pdf_render", &[("err", &e.to_string())])))?;
                let img = bmp.as_image().map_err(|e| anyhow!("{e}"))?;
                Ok(flatten_white(img.into_rgba8()))
            }
            Doc::Image(img) => {
                let cropped;
                let image=if let Some(col)=src.column{
                    anyhow::ensure!(col.x+col.width<=img.width(),"图片已经变化，请刷新预览");
                    cropped=img.crop_imm(col.x,0,col.width,img.height());
                    &cropped
                }else{img};
                Ok(flatten_white(image.resize_exact(w,h,FilterType::Triangle).into_rgba8()))
            },
            Doc::Text(t) => t.render(i, w, h),
        }
    }
}

/// 把透明像素合成到白底上
fn flatten_white(mut img: RgbaImage) -> RgbaImage {
    for p in img.pixels_mut() {
        let a = p[3] as u32;
        if a < 255 {
            for c in 0..3 {
                p[c] = ((p[c] as u32 * a + 255 * (255 - a)) / 255) as u8;
            }
            p[3] = 255;
        }
    }
    img
}

pub fn to_grayscale(img: &mut RgbaImage) {
    for p in img.pixels_mut() {
        let y = (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000;
        let y = y as u8;
        p[0] = y;
        p[1] = y;
        p[2] = y;
    }
}

// ───────────────────────────── 文本 ─────────────────────────────

/// 文本按虚拟 A4 纵向页面排版分页，渲染时按目标尺寸缩放。
pub struct TextDoc {
    pages: Vec<Vec<String>>,
}

impl TextDoc {
    pub const PAGE_W_PT: f64 = 595.0;
    pub const PAGE_H_PT: f64 = 842.0;
    const MARGIN_PT: f64 = 54.0;
    const FONT_PT: f64 = 10.5;
    const LINE_FACTOR: f64 = 1.45;
    const FONT_FACE: &'static str = "Microsoft YaHei";
    const MAX_BYTES: u64 = 8 * 1024 * 1024;

    pub fn load(path: &Path) -> Result<Self> {
        let len = std::fs::metadata(path)?.len();
        if len > Self::MAX_BYTES {
            bail!("{}", t("err_text_too_large"));
        }
        let bytes = std::fs::read(path)?;
        let text = decode_text(&bytes);
        let pages = gdi::paginate(&text)?;
        Ok(Self { pages })
    }

    fn render(&self, i: usize, w: u32, h: u32) -> Result<RgbaImage> {
        let empty = Vec::new();
        let lines = self.pages.get(i).unwrap_or(&empty);
        gdi::render_lines(lines, w, h)
    }
}

/// 自动识别编码：BOM → UTF-8 → GBK
fn decode_text(bytes: &[u8]) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[bom_len..]).0.into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::GBK.decode(bytes).0.into_owned(),
    }
}

mod gdi {
    use super::TextDoc;
    use anyhow::{Result, bail};
    use image::RgbaImage;
    use windows::Win32::Foundation::{COLORREF, SIZE};
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::HSTRING;

    /// 一个白底 32 位 DIB 绘图表面
    struct Surface {
        dc: HDC,
        bmp: HBITMAP,
        old: HGDIOBJ,
        bits: *mut u8,
        w: i32,
        h: i32,
    }

    impl Surface {
        fn new(w: i32, h: i32) -> Result<Self> {
            unsafe {
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w,
                        biHeight: -h,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let dc = CreateCompatibleDC(None);
                if dc.is_invalid() {
                    bail!("{}", crate::i18n::t("err_gdi_dc"));
                }
                let mut bits = std::ptr::null_mut();
                let bmp = match CreateDIBSection(Some(dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) {
                    Ok(b) => b,
                    Err(e) => {
                        let _ = DeleteDC(dc);
                        bail!("{}", crate::i18n::tf("err_gdi_dib", &[("err", &e.to_string())]));
                    }
                };
                let old = SelectObject(dc, bmp.into());
                let _ = PatBlt(dc, 0, 0, w, h, WHITENESS);
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, COLORREF(0));
                Ok(Self { dc, bmp, old, bits: bits as *mut u8, w, h })
            }
        }

        fn to_rgba(&self) -> RgbaImage {
            let n = (self.w * self.h * 4) as usize;
            let src = unsafe { std::slice::from_raw_parts(self.bits, n) };
            let mut out = RgbaImage::new(self.w as u32, self.h as u32);
            for (d, s) in out.as_mut().chunks_exact_mut(4).zip(src.chunks_exact(4)) {
                d[0] = s[2];
                d[1] = s[1];
                d[2] = s[0];
                d[3] = 255;
            }
            out
        }
    }

    impl Drop for Surface {
        fn drop(&mut self) {
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
                let _ = DeleteDC(self.dc);
            }
        }
    }

    struct Font(HFONT);
    impl Font {
        fn new(height_px: i32) -> Self {
            unsafe {
                Font(CreateFontW(
                    -height_px.max(1),
                    0,
                    0,
                    0,
                    FW_NORMAL.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    0,
                    &HSTRING::from(TextDoc::FONT_FACE),
                ))
            }
        }
    }
    impl Drop for Font {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(self.0.into());
            }
        }
    }

    /// 在 4 倍（288 DPI）精度下测量并分页
    pub fn paginate(text: &str) -> Result<Vec<Vec<String>>> {
        const K: f64 = 4.0;
        let surf = Surface::new(8, 8)?;
        let font = Font::new((TextDoc::FONT_PT * K).round() as i32);
        let max_w = ((TextDoc::PAGE_W_PT - 2.0 * TextDoc::MARGIN_PT) * K) as i32;
        let line_h = TextDoc::FONT_PT * TextDoc::LINE_FACTOR;
        let per_page = (((TextDoc::PAGE_H_PT - 2.0 * TextDoc::MARGIN_PT) / line_h).floor() as usize).max(1);

        let mut lines = Vec::new();
        unsafe {
            let old = SelectObject(surf.dc, font.0.into());
            for raw in text.lines() {
                let expanded = raw.replace('\t', "    ");
                let mut rest: Vec<u16> = expanded.encode_utf16().collect();
                if rest.is_empty() {
                    lines.push(String::new());
                    continue;
                }
                while !rest.is_empty() {
                    let mut fit = 0i32;
                    let mut sz = SIZE::default();
                    let s = String::from_utf16_lossy(&rest);
                    let _ = GetTextExtentExPointW(surf.dc, &HSTRING::from(s.as_str()), rest.len() as i32, max_w, Some(&mut fit), None, &mut sz);
                    let mut fit = (fit.max(1) as usize).min(rest.len());
                    // 尽量在空格处断行（英文）
                    if fit < rest.len() {
                        if let Some(sp) = rest[..fit].iter().rposition(|&c| c == b' ' as u16) {
                            if sp > fit / 2 {
                                fit = sp + 1;
                            }
                        }
                        // 不要把代理对拆开
                        if (0xD800..0xDC00).contains(&rest[fit - 1]) && fit > 1 {
                            fit -= 1;
                        }
                    }
                    lines.push(String::from_utf16_lossy(&rest[..fit]));
                    rest.drain(..fit);
                }
            }
            SelectObject(surf.dc, old);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        Ok(lines.chunks(per_page).map(|c| c.to_vec()).collect())
    }

    pub fn render_lines(lines: &[String], w: u32, h: u32) -> Result<RgbaImage> {
        let surf = Surface::new(w as i32, h as i32)?;
        let s = w as f64 / TextDoc::PAGE_W_PT;
        let font = Font::new((TextDoc::FONT_PT * s).round() as i32);
        let line_h = TextDoc::FONT_PT * TextDoc::LINE_FACTOR * s;
        let x = (TextDoc::MARGIN_PT * s).round() as i32;
        unsafe {
            let old = SelectObject(surf.dc, font.0.into());
            for (i, line) in lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let y = (TextDoc::MARGIN_PT * s + i as f64 * line_h).round() as i32;
                let wide: Vec<u16> = line.encode_utf16().collect();
                let _ = TextOutW(surf.dc, x, y, &wide);
            }
            SelectObject(surf.dc, old);
        }
        Ok(surf.to_rgba())
    }
}
