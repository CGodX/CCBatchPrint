//! 后台工作线程：独占 PDFium，负责页数、排版、预览、打印、导出 PDF。
//! PDFium 不是线程安全的，所有文档操作都在这一个线程里完成。

use crate::export::PdfWriter;
use crate::layout::{self, Geometry};
use crate::model::{ColorMode, FileKind, JobStatus, Nup, PageOrient, Paper, PrintSettings};
use crate::pagerange;
use crate::plan::{self, Sheet, SrcPage};
use crate::printer;
use crate::render::{self, Doc};
use anyhow::{Result, anyhow, bail};
use image::{Rgba, RgbaImage};
use pdfium_render::prelude::Pdfium;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

/// 预览图长边像素
const PREVIEW_LONG_EDGE: f64 = 1400.0;
const DOC_CACHE: usize = 24;

/// 参与排版的一个文件
#[derive(Clone, Debug, PartialEq)]
pub struct PlanItem {
    pub path: PathBuf,
    pub kind: FileKind,
    pub range: String,
    pub columns: u8,
    pub cuts: crate::columns::Cuts,
}

/// 一个打印任务（普通模式下每个文件一个；拼版模式下所有文件一个）
#[derive(Clone, Debug)]
pub struct Group {
    pub ids: Vec<u64>,
    pub name: String,
    pub items: Vec<PlanItem>,
    pub settings: PrintSettings,
}

pub enum Request {
    Guide {
        id: u64,
        item: PlanItem,
        page: usize,
    },
    Inspect {
        id: u64,
        path: PathBuf,
        kind: FileKind,
    },
    Preview {
        generation: u64,
        items: Vec<PlanItem>,
        settings: PrintSettings,
        sheet: usize,
        printer: Option<String>,
        long_edge: u32,
    },
    Print {
        groups: Vec<Group>,
        printer: String,
        cancel: Arc<AtomicBool>,
    },
    Export {
        groups: Vec<Group>,
        path: PathBuf,
        printer: Option<String>,
        preserve: bool,
    },
    Retain(Vec<PathBuf>),
}

pub enum Event {
    Guide { id: u64, page: usize, result: Result<(RgbaImage, Vec<u32>, Vec<u32>), String> },
    Inspected { id: u64, result: Result<usize, String> },
    Preview { generation: u64, image: RgbaImage, sheet: usize, sheets: usize, info: String, warning: String },
    PreviewFailed { generation: u64, message: String },
    PrintStatus { ids: Vec<u64>, status: JobStatus, done: usize, total: usize },
    PrintFinished { ok: usize, failed: usize, cancelled: bool },
    ExportFinished { result: Result<(PathBuf, usize), String> },
}

#[derive(Clone)]
pub struct Worker {
    tx: Sender<Request>,
}

impl Worker {
    pub fn spawn(on_event: impl Fn(Event) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));

        std::thread::Builder::new()
            .name("render-worker".into())
            .spawn(move || State::new(cancel).run(rx, on_event))
            .expect("spawn worker");
        Self { tx }
    }

    pub fn send(&self, r: Request) {
        let _ = self.tx.send(r);
    }
}

fn bind_pdfium() -> Option<&'static Pdfium> {
    let dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let bindings = Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(&dir))
        .or_else(|_| Pdfium::bind_to_system_library())
        .ok()?;
    Some(Box::leak(Box::new(Pdfium::new(bindings))))
}

type Stamp = (u64, std::time::SystemTime);

pub fn stamp(path: &Path) -> std::io::Result<Stamp> {
    let m = std::fs::metadata(path)?;
    Ok((m.len(), m.modified()?))
}

struct OpenDoc {
    path: PathBuf,
    stamp: Stamp,
    doc: Doc,
    auto_columns: HashMap<(usize, u8), Vec<crate::columns::Column>>,
    bytes: usize,
}

pub struct DocCache {
    pdfium: Option<&'static Pdfium>,
    docs: Vec<OpenDoc>,
}

impl DocCache {
    // 一张纸用到的文档在导出期间必须同时存活，写完再回收。
    fn trim(&mut self, minimum: usize) {
        let mut bytes = 0;
        let n = self
            .docs
            .iter()
            .take(DOC_CACHE)
            .take_while(|d| {
                bytes += d.bytes;
                bytes <= 192 * 1024 * 1024
            })
            .count();
        self.docs.truncate(n.max(minimum));
    }

    fn load(&mut self, path: &Path, kind: FileKind) -> Result<()> {
        let version = stamp(path)?;
        if let Some(pos) = self.docs.iter().position(|d| d.path == path) {
            let entry = self.docs.remove(pos);
            if entry.stamp == version {
                self.docs.insert(0, entry);
                return Ok(());
            }
        }
        let doc = Doc::open(self.pdfium, path, kind)?;
        let bytes = match &doc {
            Doc::Image(img) => img.as_bytes().len(),
            _ => version.0 as usize,
        };
        self.docs.insert(0, OpenDoc { path: path.to_owned(), stamp: version, doc, auto_columns: HashMap::new(), bytes });
        Ok(())
    }

    fn get(&mut self, path: &Path, kind: FileKind) -> Result<&Doc> {
        self.load(path, kind)?;
        self.trim(1);
        Ok(&self.docs[0].doc)
    }

    fn peek(&self, path: &Path) -> Option<&Doc> {
        self.docs.iter().find(|d| d.path == path).map(|d| &d.doc)
    }
}

struct State {
    cache: DocCache,
    geom: HashMap<(String, Paper, PageOrient), Geometry>,
    /// 最近一次排版结果（翻页时复用）
    last_plan: Option<(Vec<PlanItem>, PrintSettings, Option<String>, Vec<Sheet>, Vec<Stamp>, bool)>,
    cancel: Arc<AtomicBool>,
}

impl State {
    fn new(cancel: Arc<AtomicBool>) -> Self {
        Self { cache: DocCache { pdfium: bind_pdfium(), docs: Vec::new() }, geom: HashMap::new(), last_plan: None, cancel }
    }

    fn run(mut self, rx: Receiver<Request>, on_event: impl Fn(Event)) {
        let mut backlog = std::collections::VecDeque::new();
        while let Some(first) = backlog.pop_front().or_else(|| rx.recv().ok()) {
            // 合并积压请求：预览只保留最后一个
            let mut batch = vec![first];
            while batch.len() < 16 && !backlog.is_empty() {
                batch.push(backlog.pop_front().unwrap());
            }
            while let Ok(r) = rx.try_recv() {
                batch.push(r);
            }
            // 每批最多检查一小组文档，优先处理最新预览。
            batch.sort_by_key(|r| matches!(r, Request::Inspect { .. }));
            if batch.len() > 16 {
                for r in batch.split_off(16).into_iter().rev() {
                    backlog.push_front(r);
                }
            }
            let last_preview = batch.iter().rposition(|r| matches!(r, Request::Preview { .. }));
            for (i, req) in batch.into_iter().enumerate() {
                match req {
                    Request::Guide { id, item, page } => {
                        let result = (|| -> Result<_> {
                            let doc = self.cache.get(&item.path, item.kind)?;
                            let guide = doc.guide(page)?;
                            let original = if let Doc::Image(img) = doc { img } else { &guide };
                            let auto = crate::columns::lines(&crate::columns::split(original, item.columns)?);
                            let lines = crate::columns::manual(&item.cuts, page, item.columns, original.width())
                                .map(|v| crate::columns::lines(&v))
                                .unwrap_or_else(|| auto.clone());
                            Ok((guide.into_rgba8(), lines, auto))
                        })()
                        .map_err(|e| e.to_string());
                        on_event(Event::Guide { id, page, result });
                    }
                    Request::Inspect { id, path, kind } => {
                        // 图片固定 1 页，只读文件头校验，不完整解码
                        let result = if kind == FileKind::Image {
                            image::image_dimensions(&path).map(|_| 1).map_err(|e| crate::i18n::tf("err_image_read", &[("err", &e.to_string())]))
                        } else {
                            self.cache.get(&path, kind).map(|d| d.page_count()).map_err(|e| e.to_string())
                        };
                        on_event(Event::Inspected { id, result });
                    }
                    Request::Preview { generation, items, settings, sheet, printer, long_edge } => {
                        if Some(i) != last_preview {
                            continue;
                        }
                        match self.preview(&items, &settings, sheet, printer.as_deref(), long_edge) {
                            Ok((image, sheet, sheets, info, warning)) => {
                                on_event(Event::Preview { generation, image, sheet, sheets, info, warning })
                            }
                            Err(e) => on_event(Event::PreviewFailed { generation, message: e.to_string() }),
                        }
                    }
                    Request::Print { groups, printer, cancel } => {
                        self.cancel = cancel;
                        self.print(groups, &printer, &on_event);
                    }
                    Request::Retain(paths) => {
                        let paths: std::collections::HashSet<_> = paths.into_iter().collect();
                        self.cache.docs.retain(|d| paths.contains(&d.path));
                        self.last_plan = None;
                    }
                    Request::Export { groups, path, printer, preserve } => {
                        let result =
                            self.export(&groups, &path, printer.as_deref(), preserve).map(|n| (path, n)).map_err(|e| e.to_string());
                        on_event(Event::ExportFinished { result });
                    }
                }
                self.cache.trim(0);
            }
        }
    }

    fn geometry(&mut self, printer: Option<&str>, s: &PrintSettings, o: PageOrient) -> (Geometry, bool) {
        if let Some(p) = printer {
            let key = (p.to_string(), s.paper, o);
            if let Some(g) = self.geom.get(&key) {
                return (*g, true);
            }
            if let Ok(g) = printer::query_geometry(p, s, o) {
                self.geom.insert(key, g);
                return (g, true);
            }
        }
        (Geometry::fallback(s.paper, o), false)
    }

    /// 收集源页面（应用页码范围）
    fn sources(&mut self, items: &[PlanItem]) -> Result<Vec<SrcPage>> {
        let mut pages = Vec::new();
        for (idx, it) in items.iter().enumerate() {
            let name = it.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            self.cache.load(&it.path, it.kind).map_err(|e| anyhow!("{name}：{e}"))?;
            self.cache.trim(1);
            let entry = &mut self.cache.docs[0];
            let doc = &entry.doc;
            let n = if it.kind == FileKind::Text { 1 } else { it.columns.clamp(1, 4) } as usize;
            let total = doc.page_count() * n;
            let selected = pagerange::parse(&it.range, total).map_err(|e| anyhow!("{}", crate::i18n::tf("pr_file_error", &[("name", &name), ("err", &e)])))?;
            let mut splits = HashMap::new();
            for logical in selected {
                let page = logical / n;
                let mut size_in = doc.page_size_in(page)?;
                let mut column = None;
                if n > 1 {
                    let parts = match splits.entry(page) {
                        std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                        std::collections::hash_map::Entry::Vacant(e) => {
                            let width = match doc {
                                Doc::Image(img) => img.width(),
                                _ => 10000,
                            };
                            let parts = if let Some(parts) = crate::columns::manual(&it.cuts, page, n as u8, width) {
                                parts
                            } else if let Some(parts) = entry.auto_columns.get(&(page, n as u8)) {
                                parts.clone()
                            } else {
                                let parts = if let Doc::Image(img) = doc {
                                    crate::columns::split(img, n as u8)?
                                } else {
                                    crate::columns::split(&doc.guide(page)?, n as u8)?
                                };
                                // Keep only boundaries, not bitmaps. Reloading the document drops these.
                                entry.auto_columns.insert((page, n as u8), parts.clone());
                                parts
                            };
                            e.insert(parts)
                        }
                    };
                    let c = parts[logical % n];
                    size_in.0 *= c.width as f64 / c.total as f64;
                    column = Some(c);
                }
                pages.push(SrcPage { item: idx, page, column, size_in });
            }
        }
        Ok(pages)
    }

    /// 排版；`printer` 为 None 时用模拟几何（导出 PDF）
    fn plan(&mut self, items: &[PlanItem], s: &PrintSettings, printer: Option<&str>) -> Result<(Vec<Sheet>, bool)> {
        let pages = self.sources(items)?;
        if pages.is_empty() {
            bail!("{}", crate::i18n::t("err_no_printable_pages"));
        }
        let mut real = true;
        let printer = printer.map(str::to_string);
        let mut geom_fn = |o: PageOrient| {
            let (g, r) = self.geometry(printer.as_deref(), s, o);
            real &= r;
            g
        };
        let sheets = plan::plan(&pages, s, &mut geom_fn);
        Ok((sheets, real))
    }

    #[allow(clippy::type_complexity)]
    fn preview(
        &mut self,
        items: &[PlanItem],
        s: &PrintSettings,
        sheet: usize,
        printer: Option<&str>,
        long_edge: u32,
    ) -> Result<(RgbaImage, usize, usize, String, String)> {
        let printer_s = printer.map(str::to_string);
        let versions = items.iter().map(|it| stamp(&it.path)).collect::<std::io::Result<Vec<_>>>()?;
        let cached = self
            .last_plan
            .as_ref()
            .filter(|(i, st, p, _, v, _)| i == items && st == s && *p == printer_s && *v == versions)
            .map(|(_, _, _, sh, _, real)| (sh.clone(), *real));
        let (sheets, real) = match cached {
            Some(hit) => hit,
            None => {
                let (sh, real) = self.plan(items, s, printer)?;
                self.last_plan = Some((items.to_vec(), *s, printer_s, sh.clone(), versions, real));
                (sh, real)
            }
        };
        let total = sheets.len();
        let idx = sheet.min(total - 1);
        let sh = &sheets[idx];
        let edge = (long_edge as f64).clamp(PREVIEW_LONG_EDGE, 2400.0);
        let canvas = self.compose(sh, items, s, edge)?;

        let g = &sh.geom;
        let (wmm, hmm) = g.paper_size_mm();
        let orient_label = if sh.orient == PageOrient::Landscape { crate::i18n::t("orient_landscape") } else { crate::i18n::t("orient_portrait") };
        let mut info = format!("{} {} · {}", layout::paper_name(wmm, hmm), orient_label, s.color.label());
        if items.len() == 1 && items[0].columns > 1 && s.nup == Nup::One {
            let src = &sh.cells[0].src;
            if let Some(c) = src.column {
                info.push_str(" · ");
                info.push_str(&crate::i18n::tf("split_info", &[("p", &(src.page+1).to_string()), ("c", &(c.index+1).to_string())]));
            }
        }
        if s.nup != Nup::One {
            info.push_str(&format!(" · {}", s.nup.label()));
        }
        if !real {
            info.push_str(crate::i18n::t("preview_simulated_margin"));
        }
        let warning =
            if sh.overflow { crate::i18n::t("preview_overflow_warning").to_string() } else { String::new() };
        Ok((canvas, idx, total, info, warning))
    }

    /// 合成预览：白纸 + 可打印区域虚线框 + 各格内容；超出可打印区域的部分染红
    fn compose(&mut self, sh: &Sheet, items: &[PlanItem], s: &PrintSettings, long_edge: f64) -> Result<RgbaImage> {
        let g = &sh.geom;
        let scale = long_edge / g.phys_w.max(g.phys_h);
        let (w, h) = ((g.phys_w * scale).round().max(1.0) as u32, (g.phys_h * scale).round().max(1.0) as u32);
        let mut canvas = RgbaImage::from_pixel(w, h, Rgba([255, 255, 255, 255]));
        let pr = sh.printable().scale(w as f64, h as f64);
        let (px, py, pr_, pb) = (pr.x as i64, pr.y as i64, (pr.x + pr.w) as i64, (pr.y + pr.h) as i64);

        for cell in &sh.cells {
            let it = &items[cell.src.item];
            let r = cell.rect.scale(w as f64, h as f64);
            let doc = self.cache.get(&it.path, it.kind)?;
            let mut img = doc.render_cell(&cell.src, r.w.round().max(1.0) as u32, r.h.round().max(1.0) as u32, cell.rotate)?;
            if s.color == ColorMode::Mono {
                render::to_grayscale(&mut img);
            }
            let (ox, oy) = (r.x.round() as i64, r.y.round() as i64);
            for (cx, cy, p) in img.enumerate_pixels() {
                let (x, y) = (ox + cx as i64, oy + cy as i64);
                if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
                    continue;
                }
                let mut c = *p;
                if !(x >= px && x < pr_ && y >= py && y < pb) {
                    c = Rgba([
                        ((c[0] as u32 * 55 + 255 * 45) / 100) as u8,
                        ((c[1] as u32 * 55 + 60 * 45) / 100) as u8,
                        ((c[2] as u32 * 55 + 60 * 45) / 100) as u8,
                        255,
                    ]);
                }
                canvas.put_pixel(x as u32, y as u32, c);
            }
        }

        // 可打印区域虚线框
        let dash = |i: i64| (i / 6) % 2 == 0;
        let line = Rgba([120, 160, 220, 255]);
        for x in px.max(0)..pr_.min(w as i64) {
            if dash(x) {
                for y in [py, pb - 1] {
                    if y >= 0 && y < h as i64 {
                        canvas.put_pixel(x as u32, y as u32, line);
                    }
                }
            }
        }
        for y in py.max(0)..pb.min(h as i64) {
            if dash(y) {
                for x in [px, pr_ - 1] {
                    if x >= 0 && x < w as i64 {
                        canvas.put_pixel(x as u32, y as u32, line);
                    }
                }
            }
        }
        Ok(canvas)
    }

    fn print(&mut self, groups: Vec<Group>, printer: &str, on_event: &impl Fn(Event)) {
        self.geom.clear();
        self.last_plan = None;
        let total: usize = groups.iter().map(|g| g.ids.len()).sum();
        let (mut ok, mut failed, mut done) = (0, 0, 0);
        for group in groups {
            if self.cancel.load(Ordering::Relaxed) {
                on_event(Event::PrintFinished { ok, failed, cancelled: true });
                return;
            }
            on_event(Event::PrintStatus { ids: group.ids.clone(), status: JobStatus::Printing, done, total });
            let n = group.ids.len();
            let status = match self.print_group(&group, printer, None) {
                Ok(()) => {
                    ok += n;
                    JobStatus::Done
                }
                Err(_) if self.cancel.load(Ordering::Relaxed) => JobStatus::Pending,
                Err(e) => {
                    failed += n;
                    JobStatus::Failed(e.to_string())
                }
            };
            done += n;
            on_event(Event::PrintStatus { ids: group.ids, status, done, total });
        }
        let cancelled = self.cancel.load(Ordering::Relaxed);
        on_event(Event::PrintFinished { ok, failed, cancelled });
    }

    fn print_group(&mut self, group: &Group, printer: &str, output: Option<&str>) -> Result<()> {
        let (sheets, _) = self.plan(&group.items, &group.settings, Some(printer))?;
        let cancel = self.cancel.clone();
        let cache = &mut self.cache;
        let items = &group.items;
        printer::print_sheets(
            printer,
            &group.name,
            output,
            &group.settings,
            &sheets,
            |cell, w, h| {
                let it = &items[cell.src.item];
                cache.get(&it.path, it.kind)?.render_cell(&cell.src, w, h, cell.rotate)
            },
            &cancel,
        )
    }

    /// 所有组按顺序合并导出为一个 PDF
    fn export(&mut self, groups: &[Group], path: &Path, printer: Option<&str>, preserve: bool) -> Result<usize> {
        let pdfium = self.cache.pdfium.ok_or_else(|| anyhow!("{}", crate::i18n::t("err_pdfium_export")))?;
        let mut out = PdfWriter::new(pdfium)?;
        for group in groups {
            let s = &group.settings;
            let mono = s.color == ColorMode::Mono;
            let (sheets, _) = self.plan(&group.items, s, printer)?;
            for sheet in &sheets {
                // 1 版且非黑白：PDF 页面原样复制
                if preserve && s.nup == Nup::One && !mono && sheet.cells[0].src.column.is_none() {
                    let cell = &sheet.cells[0];
                    let it = &group.items[cell.src.item];
                    if let Doc::Pdf(src) = self.cache.get(&it.path, it.kind)? {
                        out.copy_page(src, cell.src.page)?;
                        continue;
                    }
                }
                // 先确保本张纸用到的文档都已打开，再只读访问
                for cell in &sheet.cells {
                    let it = &group.items[cell.src.item];
                    self.cache.load(&it.path, it.kind)?;
                }
                let cache = &self.cache;
                out.write_sheet(sheet, mono, |cell| {
                    let it = &group.items[cell.src.item];
                    cache.peek(&it.path).ok_or_else(|| anyhow!("{}", crate::i18n::t("err_doc_not_open")))
                })?;
                self.cache.trim(0);
            }
        }
        let tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
        out.save(tmp.path())?;
        tmp.persist(path)?;
        Ok(out.page_count())
    }
}

/// 开发自测：同步生成预览 / 打印到文件 / 导出（仅用于命令行 --dev-*）
pub mod dev {
    use super::*;

    fn item(path: PathBuf, range: &str) -> Result<PlanItem> {
        let kind = FileKind::from_path(&path).ok_or_else(|| anyhow!("{}", crate::i18n::t("err_unsupported_file")))?;
        if kind == FileKind::Office {
            bail!("自测命令不支持 Office，请先转换");
        }
        Ok(PlanItem { path, kind, columns: 1, cuts: Default::default(), range: range.to_string() })
    }

    pub fn preview(
        paths: Vec<PathBuf>,
        range: &str,
        sheet: usize,
        s: PrintSettings,
        printer: Option<&str>,
    ) -> Result<(RgbaImage, usize, String, String)> {
        let items = paths.into_iter().map(|p| item(p, range)).collect::<Result<Vec<_>>>()?;
        let mut st = State::new(Arc::new(AtomicBool::new(false)));
        let (img, _, sheets, info, warn) = st.preview(&items, &s, sheet, printer, PREVIEW_LONG_EDGE as u32)?;
        Ok((img, sheets, info, warn))
    }

    pub fn print_to_file(paths: Vec<PathBuf>, range: &str, s: PrintSettings, printer: &str, output: &str) -> Result<()> {
        let items = paths.into_iter().map(|p| item(p, range)).collect::<Result<Vec<_>>>()?;
        let mut st = State::new(Arc::new(AtomicBool::new(false)));
        let group = Group { ids: vec![0], name: "dev".into(), items, settings: s };
        st.print_group(&group, printer, Some(output))
    }

    pub fn export(paths: Vec<PathBuf>, range: &str, s: PrintSettings, output: &Path, columns: u8) -> Result<usize> {
        let mut items = paths.into_iter().map(|p| item(p, range)).collect::<Result<Vec<_>>>()?;
        for it in &mut items {
            it.columns = columns;
        }
        let mut st = State::new(Arc::new(AtomicBool::new(false)));
        let group = Group { ids: vec![0], name: "dev".into(), items, settings: s };
        st.export(&[group], output, None, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reload_image_replaced_at_same_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.png");
        let mut cache = DocCache { pdfium: None, docs: vec![] };
        for width in [16, 256] {
            RgbaImage::new(width, 100).save(&path).unwrap();
            let Doc::Image(img) = cache.get(&path, FileKind::Image).unwrap() else { panic!() };
            assert_eq!(img.width(), width);
            assert_eq!(cache.docs.len(), 1);
        }
    }

    #[test]
    fn split_pages_obey_range_order_and_crop_after_decoding() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("three.png");
        RgbaImage::from_fn(90, 60, |x, _| image::Rgba([(x / 30 * 50) as u8, 0, 0, 255])).save(&path).unwrap();
        let mut state = State {
            cache: DocCache { pdfium: None, docs: vec![] },
            geom: HashMap::new(),
            last_plan: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let item =
            PlanItem { path: path.clone(), kind: FileKind::Image, columns: 3, cuts: Default::default(), range: "3,1".into() };
        let pages = state.sources(&[item]).unwrap();
        assert_eq!(pages.len(), 2);
        let doc = state.cache.peek(&path).unwrap();
        for (page, red) in pages.iter().zip([100, 0]) {
            assert_eq!(page.size_in, (30. / 96., 60. / 96.));
            let frame = doc.render_cell(page, 30, 60, false).unwrap();
            assert!(frame.pixels().all(|p| p[0] == red));
        }
    }

    #[test]
    fn cancellation_before_dispatch_prevents_submission() {
        let state = State {
            cache: DocCache { pdfium: None, docs: vec![] },
            geom: HashMap::new(),
            last_plan: None,
            cancel: Arc::new(AtomicBool::new(false)),
        };
        let (tx, rx) = channel();
        let token = Arc::new(AtomicBool::new(false));
        tx.send(Request::Print {
            groups: vec![Group { ids: vec![1], name: "cancel".into(), items: vec![], settings: PrintSettings::default() }],
            printer: String::new(),
            cancel: token.clone(),
        })
        .unwrap();
        token.store(true, Ordering::Relaxed);
        drop(tx);
        let finished = std::cell::Cell::new(false);
        state.run(rx, |e| {
            assert!(matches!(e, Event::PrintFinished { ok: 0, failed: 0, cancelled: true }));
            finished.set(true);
        });
        assert!(finished.get());
    }
}
