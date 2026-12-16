//! Windows 打印：枚举打印机、DEVMODE（方向/颜色/纸张/双面）、GDI 打印任务。

use crate::layout::Geometry;
use crate::model::{ColorMode, Duplex, PageOrient, Paper, PrintSettings};
use crate::plan::{Cell, Sheet};
use anyhow::{Result, anyhow, bail};
use image::RgbaImage;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Printing::*;
use windows::Win32::Storage::Xps::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// 打印时渲染位图的最高分辨率（DPI）。再高收益很小且假脱机文件巨大。
const MAX_RENDER_DPI: f64 = 300.0;

pub fn list_printers() -> Vec<String> {
    unsafe {
        let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
        let mut needed = 0u32;
        let mut count = 0u32;
        let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut count);
        if needed == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
        let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, needed as usize);
        if EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut needed, &mut count).is_err() {
            return Vec::new();
        }
        let infos = std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, count as usize);
        infos.iter().filter_map(|i| i.pPrinterName.to_string().ok()).collect()
    }
}

pub fn default_printer() -> Option<String> {
    unsafe {
        let mut len = 0u32;
        let _ = GetDefaultPrinterW(None, &mut len);
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if GetDefaultPrinterW(Some(PWSTR(buf.as_mut_ptr())), &mut len).as_bool() {
            let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..end]))
        } else {
            None
        }
    }
}

struct PrinterHandle(PRINTER_HANDLE);
impl PrinterHandle {
    fn open(name: &HSTRING) -> Result<Self> {
        let mut h = PRINTER_HANDLE::default();
        unsafe { OpenPrinterW(name, &mut h, None) }.map_err(|e| anyhow!("{}", crate::i18n::tf("err_printer_open", &[("err", &e.to_string())])))?;
        Ok(Self(h))
    }
}
impl Drop for PrinterHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = ClosePrinter(self.0);
        }
    }
}

/// 驱动完整的 DEVMODE（含驱动私有数据），8 字节对齐。
pub struct DevMode(Vec<u64>);

impl DevMode {
    pub fn as_ptr(&self) -> *const DEVMODEW {
        self.0.as_ptr() as *const DEVMODEW
    }

    /// 以打印机默认设置为基础，套用本文件设置与本页方向。
    pub fn build(printer: &str, s: &PrintSettings, orient: PageOrient) -> Result<Self> {
        let name = HSTRING::from(printer);
        let h = PrinterHandle::open(&name)?;
        unsafe {
            let size = DocumentPropertiesW(None, h.0, &name, None, None, 0);
            if size <= 0 {
                bail!("{}", crate::i18n::t("err_printer_settings"));
            }
            let words = (size as usize).div_ceil(8);
            let mut input = vec![0u64; words];
            let pin = input.as_mut_ptr() as *mut DEVMODEW;
            if DocumentPropertiesW(None, h.0, &name, Some(pin), None, DM_OUT_BUFFER.0) < 0 {
                bail!("{}", crate::i18n::t("err_printer_settings"));
            }
            let dm = &mut *pin;
            let mut fields = dm.dmFields.0;

            dm.Anonymous1.Anonymous1.dmOrientation =
                if orient == PageOrient::Landscape { DMORIENT_LANDSCAPE } else { DMORIENT_PORTRAIT } as i16;
            fields |= DM_ORIENTATION.0;

            let paper = match s.paper {
                Paper::PrinterDefault => None,
                Paper::A4 => Some(DMPAPER_A4),
                Paper::A3 => Some(DMPAPER_A3),
                Paper::A5 => Some(DMPAPER_A5),
                Paper::Letter => Some(DMPAPER_LETTER),
            };
            if let Some(p) = paper {
                dm.Anonymous1.Anonymous1.dmPaperSize = p as i16;
                fields |= DM_PAPERSIZE.0;
            }

            dm.dmColor = if s.color == ColorMode::Mono { DMCOLOR_MONOCHROME } else { DMCOLOR_COLOR };
            fields |= DM_COLOR.0;

            dm.dmDuplex = match s.duplex {
                Duplex::Simplex => DMDUP_SIMPLEX,
                Duplex::LongEdge => DMDUP_VERTICAL,
                Duplex::ShortEdge => DMDUP_HORIZONTAL,
            };
            fields |= DM_DUPLEX.0;

            // 份数由程序自己循环输出，驱动设为 1 份最稳定
            dm.Anonymous1.Anonymous1.dmCopies = 1;
            fields |= DM_COPIES.0;
            dm.dmFields = DEVMODE_FIELD_FLAGS(fields);

            // 交给驱动合并/校验（同步驱动私有数据）
            let mut output = vec![0u64; words];
            let pout = output.as_mut_ptr() as *mut DEVMODEW;
            let r = DocumentPropertiesW(None, h.0, &name, Some(pout), Some(pin), (DM_IN_BUFFER | DM_OUT_BUFFER).0);
            Ok(DevMode(if r < 0 { input } else { output }))
        }
    }
}

fn geometry_of(hdc: HDC) -> Geometry {
    unsafe {
        let cap = |i| GetDeviceCaps(Some(hdc), i) as f64;
        Geometry {
            dpi_x: cap(LOGPIXELSX).max(1.0),
            dpi_y: cap(LOGPIXELSY).max(1.0),
            phys_w: cap(PHYSICALWIDTH),
            phys_h: cap(PHYSICALHEIGHT),
            off_x: cap(PHYSICALOFFSETX),
            off_y: cap(PHYSICALOFFSETY),
            print_w: cap(HORZRES),
            print_h: cap(VERTRES),
        }
    }
}

/// 查询打印机在该设置 + 方向下的纸张几何
pub fn query_geometry(printer: &str, s: &PrintSettings, orient: PageOrient) -> Result<Geometry> {
    let dm = DevMode::build(printer, s, orient)?;
    unsafe {
        let hdc = CreateICW(w!("WINSPOOL"), &HSTRING::from(printer), PCWSTR::null(), Some(dm.as_ptr()));
        if hdc.is_invalid() {
            bail!("{}", crate::i18n::t("err_printer_info"));
        }
        let g = geometry_of(hdc);
        let _ = DeleteDC(hdc);
        if g.phys_w <= 0.0 || g.print_w <= 0.0 {
            bail!("{}", crate::i18n::t("err_printer_paper_invalid"));
        }
        Ok(g)
    }
}

struct DcGuard {
    hdc: HDC,
    in_doc: bool,
}
impl Drop for DcGuard {
    fn drop(&mut self) {
        unsafe {
            if self.in_doc {
                AbortDoc(self.hdc);
            }
            let _ = DeleteDC(self.hdc);
        }
    }
}

/// 以一个打印任务输出一组纸张。`render(cell, w, h)` 把格子内容渲染到指定像素尺寸（已处理旋转）。
pub fn print_sheets(
    printer: &str,
    doc_name: &str,
    output_file: Option<&str>,
    s: &PrintSettings,
    sheets: &[Sheet],
    mut render: impl FnMut(&Cell, u32, u32) -> Result<RgbaImage>,
    cancel: &AtomicBool,
) -> Result<()> {
    if sheets.is_empty() {
        bail!("{}", crate::i18n::t("err_no_printable_pages"));
    }
    let mut dm_portrait = None;
    let mut dm_landscape = None;
    let mut devmode = |o: PageOrient| -> Result<*const DEVMODEW> {
        let slot = if o == PageOrient::Portrait { &mut dm_portrait } else { &mut dm_landscape };
        if slot.is_none() {
            *slot = Some(DevMode::build(printer, s, o)?);
        }
        Ok(slot.as_ref().unwrap().as_ptr())
    };

    // 纸张序列：份数循环；双面且张数为奇数时在份与份之间插空白页，避免下一份印到背面
    let n = sheets.len();
    let copies = s.copies.max(1) as usize;
    let mut seq: Vec<Option<usize>> = Vec::new();
    for c in 0..copies {
        seq.extend((0..n).map(Some));
        if s.duplex != Duplex::Simplex && n % 2 == 1 && c + 1 < copies {
            seq.push(None);
        }
    }

    unsafe {
        let mut cur = sheets[0].orient;
        let hdc = CreateDCW(w!("WINSPOOL"), &HSTRING::from(printer), PCWSTR::null(), Some(devmode(cur)?));
        if hdc.is_invalid() {
            bail!("{}", crate::i18n::t("err_printer_connect"));
        }
        let mut guard = DcGuard { hdc, in_doc: false };
        let name = HSTRING::from(doc_name);
        let output = output_file.map(HSTRING::from);
        let di = DOCINFOW {
            cbSize: std::mem::size_of::<DOCINFOW>() as i32,
            lpszDocName: PCWSTR(name.as_ptr()),
            lpszOutput: output.as_ref().map(|o| PCWSTR(o.as_ptr())).unwrap_or(PCWSTR::null()),
            ..Default::default()
        };
        if StartDocW(hdc, &di) <= 0 {
            bail!("{}", crate::i18n::t("err_printer_start_doc"));
        }
        guard.in_doc = true;

        for item in seq {
            if cancel.load(Ordering::Relaxed) {
                bail!("{}", crate::i18n::t("err_printer_cancelled"));
            }
            let orient = item.map(|i| sheets[i].orient).unwrap_or(cur);
            if orient != cur {
                let r = ResetDCW(hdc, devmode(orient)?);
                if r.is_invalid() {
                    bail!("{}", crate::i18n::t("err_printer_orient"));
                }
                cur = orient;
            }
            if StartPage(hdc) <= 0 {
                bail!("{}", crate::i18n::t("err_printer_start_page"));
            }
            if let Some(i) = item {
                let g = geometry_of(hdc);
                let k = (MAX_RENDER_DPI / g.dpi_x).min(1.0);
                for cell in &sheets[i].cells {
                    if cancel.load(Ordering::Relaxed) {
                        bail!("{}", crate::i18n::t("err_printer_cancelled"));
                    }
                    let rect = cell.rect.scale(g.phys_w, g.phys_h);
                    let rw = (rect.w * k).round().max(1.0) as u32;
                    let rh = (rect.h * k).round().max(1.0) as u32;
                    let img = render(cell, rw, rh)?;
                    if cancel.load(Ordering::Relaxed) { bail!("{}", crate::i18n::t("err_printer_cancelled")); }
                    // 打印机 DC 原点 = 可打印区域左上角
                    blit(
                        hdc,
                        &img,
                        (rect.x - g.off_x).round() as i32,
                        (rect.y - g.off_y).round() as i32,
                        rect.w.round() as i32,
                        rect.h.round() as i32,
                        s.color == ColorMode::Mono,
                    )?;
                }
            }
            if EndPage(hdc) <= 0 {
                bail!("{}", crate::i18n::t("err_printer_end_page"));
            }
        }
        if cancel.load(Ordering::Relaxed) { bail!("{}", crate::i18n::t("err_printer_cancelled")); }
        if EndDoc(hdc) <= 0 {
            bail!("{}", crate::i18n::t("err_printer_end_doc"));
        }
        guard.in_doc = false;
    }
    Ok(())
}

#[repr(C)]
struct BitmapInfo256 {
    header: BITMAPINFOHEADER,
    colors: [RGBQUAD; 256],
}

/// 把位图拉伸绘制到打印机 DC。彩色用 24 位，黑白用 8 位灰度（假脱机文件小 3 倍）。
unsafe fn blit(hdc: HDC, img: &RgbaImage, x: i32, y: i32, w: i32, h: i32, mono: bool) -> Result<()> {
    // 彩色文件若内容本身就是灰度（如文本、黑白扫描件），也用 8 位输出以缩小假脱机文件
    let mono = mono || img.pixels().all(|p| p[0] == p[1] && p[1] == p[2]);
    let (iw, ih) = (img.width() as usize, img.height() as usize);
    let bpp = if mono { 1 } else { 3 };
    let stride = (iw * bpp).div_ceil(4) * 4;
    let mut data = vec![0u8; stride * ih];
    for (row, src) in img.as_raw().chunks_exact(iw * 4).enumerate() {
        let dst = &mut data[row * stride..row * stride + iw * bpp];
        if mono {
            for (d, p) in dst.iter_mut().zip(src.chunks_exact(4)) {
                *d = ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8;
            }
        } else {
            for (d, p) in dst.chunks_exact_mut(3).zip(src.chunks_exact(4)) {
                d[0] = p[2];
                d[1] = p[1];
                d[2] = p[0];
            }
        }
    }
    let mut info = BitmapInfo256 {
        header: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: iw as i32,
            biHeight: -(ih as i32),
            biPlanes: 1,
            biBitCount: (bpp * 8) as u16,
            biCompression: BI_RGB.0,
            biClrUsed: if mono { 256 } else { 0 },
            ..Default::default()
        },
        colors: [RGBQUAD::default(); 256],
    };
    for (i, c) in info.colors.iter_mut().enumerate() {
        let v = i as u8;
        *c = RGBQUAD { rgbBlue: v, rgbGreen: v, rgbRed: v, rgbReserved: 0 };
    }
    unsafe {
        SetStretchBltMode(hdc, HALFTONE);
        let _ = SetBrushOrgEx(hdc, 0, 0, None);
        let r = StretchDIBits(
            hdc,
            x,
            y,
            w,
            h,
            0,
            0,
            iw as i32,
            ih as i32,
            Some(data.as_ptr() as *const _),
            &info as *const BitmapInfo256 as *const BITMAPINFO,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        if r == 0 {
            bail!("{}", crate::i18n::t("err_printer_output"));
        }
    }
    Ok(())
}
