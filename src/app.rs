//! 界面状态与交互逻辑（UI 线程）。

use crate::config::Config;
use crate::model::*;
use crate::worker::{Event, Group, PlanItem, Request, Worker};
use crate::{ipc, office, pagerange, printer, scan, shell};
use slint::{ComponentHandle, Model, ModelRc, SharedPixelBuffer, SharedString, VecModel};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

slint::include_modules!();
mod groups;
use groups::*;
mod queue;
pub(crate) use queue::import_transfer;
use queue::*;
mod preview;
use preview::*;
mod output;
mod workspace;
use output::*;
use workspace::*;
pub(crate) fn save_for_update() -> anyhow::Result<()> {
    workspace::save()
}
pub(crate) fn upgrading() {
    with_app(|a| a.upgrading = true);
}

// 单张图片只有一页。队列 ID 单调递增，删除并重新加入同一路径也不会复用旧预览。
#[derive(Clone, Copy, PartialEq, Eq)]
struct ImageKey {
    id: u64,
    settings: PrintSettings,
    printer: i32,
    long_edge: u32,
}

#[derive(Clone)]
struct Frame {
    image: slint::Image,
    sheet: usize,
    sheets: usize,
    info: SharedString,
    warning: SharedString,
}

impl Frame {
    fn show(self, ui: &AppWindow) {
        ui.set_preview(self.image);
        ui.set_has_preview(true);
        ui.set_preview_page(self.sheet as i32 + 1);
        ui.set_preview_pages(self.sheets as i32);
        ui.set_preview_page_text((self.sheet + 1).to_string().into());
        ui.set_preview_info(self.info);
        ui.set_preview_warning(self.warning);
    }
}

#[derive(Default)]
struct ImagePreviews {
    pending: Option<ImageKey>,
    // 最近显示的排在最前。Slint Image 克隆只增加引用，不复制像素。
    frames: Vec<(ImageKey, Frame, usize)>,
}

impl ImagePreviews {
    fn get(&mut self, key: ImageKey) -> Option<Frame> {
        let pos = self.frames.iter().position(|entry| entry.0 == key)?;
        self.frames[..=pos].rotate_right(1);
        Some(self.frames[0].1.clone())
    }

    fn insert(&mut self, key: ImageKey, frame: Frame, bytes: usize) {
        const BUDGET: usize = 48 * 1024 * 1024;
        self.frames.insert(0, (key, frame, bytes));
        let mut used = 0;
        let count = self
            .frames
            .iter()
            .take_while(|entry| {
                used += entry.2;
                used <= BUDGET
            })
            .count();
        self.frames.truncate(count);
    }
}

/// UI 线程上的全部状态
struct App {
    history: Vec<Snapshot>,
    claimed: bool,
    upgrading: bool,
    waiting: Option<(bool, Action)>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    skipped: usize,
    scheduled: bool,
    needs_preview: bool,
    scans: std::collections::VecDeque<(Vec<PathBuf>, bool, usize)>,
    worker: Worker,
    office: office::Converter,
    config: Config,
    printers: Vec<String>,
    jobs: Vec<Job>,
    next_id: u64,
    next_group: u32,
    current: Option<usize>,
    anchor: Option<usize>,
    sheet: usize,
    preview_gen: u64,
    image_previews: ImagePreviews,
    last_rendered_edge: u32,
    last_wheel: Option<std::time::Instant>,
    rows: Rc<VecModel<FileRow>>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

fn with_app<R: Default>(f: impl FnOnce(&mut App) -> R) -> R {
    APP.with(|a| a.borrow_mut().as_mut().map(f).unwrap_or_default())
}

fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn strs(v: Vec<&str>) -> ModelRc<SharedString> {
    ModelRc::new(VecModel::from(v.into_iter().map(SharedString::from).collect::<Vec<_>>()))
}

pub fn run(initial: Vec<PathBuf>, listen: bool, snapshot: Option<String>) -> anyhow::Result<()> {
    let transfers = crate::transfer::Transfers::new();
    let ui = AppWindow::new()?;
    ui.set_app_version(env!("CARGO_PKG_VERSION").into());
    let config = Config::load();

    // 打印机：上次使用 > 系统默认 > 第一个
    let printers = printer::list_printers();
    let preferred = config.printer.clone().or_else(printer::default_printer);
    let printer_index = preferred.and_then(|p| printers.iter().position(|x| *x == p)).unwrap_or(0);

    let weak = ui.as_weak();
    let worker = Worker::spawn(move |ev| {
        let _ = weak.upgrade_in_event_loop(move |ui| on_worker_event(&ui, ev));
    });
    let weak = ui.as_weak();
    let office = office::Converter::spawn(move |done| {
        let _ = weak.upgrade_in_event_loop(move |ui| on_office_done(&ui, done));
    });

    ui.set_orientation_options(strs(Orientation::labels()));
    ui.set_color_options(strs(ColorMode::labels()));
    ui.set_paper_options(strs(Paper::labels()));
    ui.set_duplex_options(strs(Duplex::labels()));
    ui.set_fit_options(strs(Fit::labels()));
    ui.set_nup_options(strs(Nup::labels()));
    ui.set_sort_options(strs(SortKey::labels()));
    ui.set_sort_index(config.sort.index());
    ui.set_sort_desc(config.sort_desc);
    ui.set_printers(ModelRc::new(VecModel::from(printers.iter().map(SharedString::from).collect::<Vec<_>>())));
    ui.set_printer_index(printer_index as i32);
    ui.set_recursive(config.recursive);
    ui.set_menu_installed(shell::is_installed());
    if printers.is_empty() {
        ui.set_status_text("未检测到打印机，可以预览和导出 PDF，但无法打印".into());
    }

    let rows = Rc::new(VecModel::<FileRow>::default());
    ui.set_files(ModelRc::from(rows.clone()));

    APP.with(|a| {
        *a.borrow_mut() = Some(App {
            history: vec![],
            claimed: false,
            upgrading: false,
            waiting: None,
            cancel: None,
            skipped: 0,
            scheduled: false,
            needs_preview: false,
            scans: Default::default(),
            worker,
            office,
            config,
            printers,
            jobs: Vec::new(),
            next_id: 1,
            next_group: 1,
            current: None,
            anchor: None,
            sheet: 0,
            preview_gen: 0,
            image_previews: ImagePreviews::default(),
            last_rendered_edge: 1400,
            last_wheel: None,
            rows,
        })
    });
    load_panel(&ui);
    refresh(&ui);
    wire_callbacks(&ui);
    workspace::wire(&ui, snapshot.is_none());

    if listen {
        let weak = ui.as_weak();
        ipc::listen(move |paths| {
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.window().set_minimized(false);
                add_paths(&ui, &paths);
            });
        });
    }

    if !initial.is_empty() {
        if snapshot.is_some() { finish_scan(&ui, scan_files(&initial, ui.get_recursive()), 0) } else { add_paths(&ui, &initial) }
    }

    // 安装版（位于 Program Files 且勾选了右键菜单）首次启动：为当前用户自动注册右键菜单
    let auto_menu =
        snapshot.is_none() && shell::should_auto_install_menu() && !with_app(|a| a.config.menu_auto_done) && !shell::is_installed();
    if auto_menu {
        with_app(|a| {
            a.config.menu_auto_done = true;
            a.config.save();
        });
        ui.set_status_text("正在为当前用户注册右键菜单…".into());
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let msg = match shell::install() {
                Ok(r) if r.modern_menu.is_ok() => "已注册右键菜单：在资源管理器中右键文件或文件夹即可批量打印".to_string(),
                Ok(r) => format!("已注册经典右键菜单；Win11 一级菜单未注册：{}", r.modern_menu.unwrap_err()),
                Err(e) => format!("右键菜单注册失败：{e}"),
            };
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_status_text(msg.into());
                ui.set_menu_installed(shell::is_installed());
            });
        });
    }

    let check_updates = snapshot.is_none();
    if let Some(out) = snapshot {
        if out.ends_with("_odd.png") {
            ui.set_page_range("奇数页".into());
            ui.invoke_page_range_edited("奇数页".into());
        }
        if out.ends_with("_grouped.png") {
            // 自测截图：把第 2、3 个文件合并为拼版组，展示分组条与拼版按钮
            with_app(|a| {
                if a.jobs.len() >= 3 {
                    a.jobs.iter_mut().for_each(|j| j.selected = false);
                    a.jobs[1].selected = true;
                    a.jobs[2].selected = true;
                    a.current = Some(1);
                }
            });
            merge_selected(&ui);
            with_app(|a| {
                if a.jobs.len() >= 3 {
                    a.jobs[0].selected = true; // 同时选中独立文件+拼版组，使「合并拼版」与「取消拼版」都显示
                }
            });
            update_rows(&ui);
        }
        let w = ui.as_weak();
        slint::Timer::single_shot(std::time::Duration::from_secs(5), move || {
            let ui = w.unwrap();
            let msg = match ui.window().take_snapshot() {
                Ok(buf) => image::RgbaImage::from_raw(buf.width(), buf.height(), buf.as_bytes().to_vec())
                    .map(|img| {
                        img.save(&out)
                            .map(|_| format!("OK {}x{} preview={}", buf.width(), buf.height(), ui.get_has_preview()))
                            .unwrap_or_else(|e| e.to_string())
                    })
                    .unwrap_or_else(|| "bad buffer".into()),
                Err(e) => format!("ERR {e}"),
            };
            let _ = std::fs::write("dev-result.txt", msg);
            let _ = slint::quit_event_loop();
        });
    }

    let w = ui.as_weak();
    ui.window().on_close_requested(move || {
        let ui = w.unwrap();
        if ui.get_printing() || ui.get_exporting() || ui.get_downloading() || ui.get_scanning() || ui.get_transferring() {
            if ui.get_downloading() {
                ui.set_update_open(true);
            }
            ui.set_status_text("任务仍在进行，请先取消或等待完成后再退出".into());
            slint::CloseRequestResponse::KeepWindowShown
        } else {
            slint::CloseRequestResponse::HideWindow
        }
    });
    ui.show()?;
    transfers.attach(&ui);
    if check_updates {
        crate::update::attach(&ui);
    }
    slint::run_event_loop()?;
    if check_updates
        && !with_app(|a| a.upgrading)
        && let Err(e) = workspace::save()
    {
        rfd::MessageDialog::new().set_title("无法保存队列").set_description(e.to_string()).show();
    }
    drop(transfers);
    ui.hide()?;
    Ok(())
}

fn apply_field(dst: &mut PrintSettings, src: &PrintSettings, field: i32) {
    match field {
        0 => dst.nup = src.nup,
        1 => dst.orientation = src.orientation,
        2 => dst.color = src.color,
        3 => dst.paper = src.paper,
        4 => dst.fit = src.fit,
        5 => dst.duplex = src.duplex,
        6 => dst.copies = src.copies,
        _ => {}
    }
}

fn wire_callbacks(ui: &AppWindow) {
    let w = ui.as_weak();
    ui.on_add_files(move || {
        let ui = w.unwrap();
        if let Some(files) = rfd::FileDialog::new()
            .set_title("选择要打印的文件")
            .add_filter("可打印文件", FileKind::EXTENSIONS)
            .add_filter("所有文件", &["*"])
            .pick_files()
        {
            add_paths(&ui, &files);
        }
    });

    let w = ui.as_weak();
    ui.on_add_folder(move || {
        let ui = w.unwrap();
        if let Some(dirs) = rfd::FileDialog::new().set_title("选择文件夹").pick_folders() {
            add_paths(&ui, &dirs);
        }
    });

    ui.on_recursive_toggled(move |on| {
        with_app(|a| {
            a.config.recursive = on;
            a.config.save();
        });
    });

    let w = ui.as_weak();
    ui.on_remove_selected(move || {
        let ui = w.unwrap();
        if !ui.get_has_selection() {
            return;
        }
        with_app(|a| {
            let cur_id = a.current.and_then(|i| a.jobs.get(i)).map(|j| j.id);
            remember(a);
            a.jobs.retain(|j| !j.selected);
            a.image_previews.frames.retain(|(key, _, _)| a.jobs.iter().any(|j| j.id == key.id));
            cleanup_groups(&mut a.jobs);
            a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
            if a.current.is_none() && !a.jobs.is_empty() {
                a.current = Some(0);
                a.jobs[0].selected = true;
            }
            a.anchor = a.current;
            a.sheet = 0;
        });
        with_app(|a| a.worker.send(Request::Retain(a.jobs.iter().filter_map(|j| j.doc_ref().map(|r| r.0)).collect())));
        ui.set_status_text("已移除选中文件".into());
        load_panel(&ui);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_remove_at(move |i| {
        let ui = w.unwrap();
        let i = i as usize;
        with_app(|a| {
            if i >= a.jobs.len() {
                return;
            }
            let cur_id = a.current.and_then(|c| a.jobs.get(c)).map(|j| j.id);
            remember(a);
            let removed = a.jobs.remove(i);
            a.image_previews.frames.retain(|(key, _, _)| key.id != removed.id);
            cleanup_groups(&mut a.jobs);
            a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
            if a.current.is_none() && !a.jobs.is_empty() {
                let next = i.min(a.jobs.len() - 1);
                a.current = Some(next);
                a.jobs[next].selected = true;
            }
            a.anchor = a.current;
            a.sheet = 0;
        });
        with_app(|a| a.worker.send(Request::Retain(a.jobs.iter().filter_map(|j| j.doc_ref().map(|r| r.0)).collect())));
        ui.set_status_text("已移除文件".into());
        load_panel(&ui);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_clear_all(move || {
        let ui = w.unwrap();
        with_app(|a| {
            remember(a);
            a.jobs.clear();
            a.image_previews = ImagePreviews::default();
            a.current = None;
            a.anchor = None;
            a.sheet = 0;
            a.next_group = 1;
        });
        with_app(|a| a.worker.send(Request::Retain(a.jobs.iter().filter_map(|j| j.doc_ref().map(|r| r.0)).collect())));
        ui.set_status_text("已清空队列".into());
        load_panel(&ui);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_select_all(move || {
        let ui = w.unwrap();
        with_app(|a| {
            a.jobs.iter_mut().for_each(|j| j.selected = true);
            if a.current.is_none() && !a.jobs.is_empty() {
                a.current = Some(0);
            }
        });
        load_panel(&ui);
        update_rows(&ui);
    });

    let w = ui.as_weak();
    ui.on_clear_selection(move || {
        let ui = w.unwrap();
        with_app(|a| {
            // 保留预览位置，取消选择后不再沿用上一次 Shift 多选的起点。
            a.jobs.iter_mut().for_each(|j| j.selected = false);
            a.anchor = None;
        });
        load_panel(&ui);
        update_rows(&ui);
    });

    let w = ui.as_weak();
    ui.on_row_pressed(move |i, ctrl, shift| {
        if w.unwrap().get_waiting() {
            return;
        }
        let ui = w.unwrap();
        let i = i as usize;
        let need_preview = with_app(|a| {
            if i >= a.jobs.len() {
                return false;
            }
            let prev_key = a.current.and_then(|c| a.jobs.get(c)).map(|j| (j.group, j.id));
            if shift {
                let from = a.anchor.unwrap_or(i);
                let (lo, hi) = if from <= i { (from, i) } else { (i, from) };
                if !ctrl {
                    a.jobs.iter_mut().for_each(|j| j.selected = false);
                }
                a.jobs[lo..=hi].iter_mut().for_each(|j| j.selected = true);
            } else if ctrl {
                a.jobs[i].selected = !a.jobs[i].selected;
                a.anchor = Some(i);
            } else {
                a.jobs.iter_mut().for_each(|j| j.selected = false);
                a.jobs[i].selected = true;
                a.anchor = Some(i);
            }
            let focus = if a.jobs[i].selected { i } else { a.jobs.iter().position(|j| j.selected).unwrap_or(i) };
            a.current = Some(focus);
            let new_key = (a.jobs[focus].group, a.jobs[focus].id);
            let same_preview = match (prev_key, new_key) {
                (Some((Some(g1), _)), (Some(g2), _)) => g1 == g2,
                (Some((None, id1)), (None, id2)) => id1 == id2,
                _ => false,
            };
            if !same_preview {
                a.sheet = 0;
            }
            !same_preview
        });
        load_panel(&ui);
        if need_preview {
            refresh(&ui);
        } else {
            update_rows(&ui);
        }
    });

    ui.on_open_file(move |i| {
        if let Some(p) = with_app(|a| a.jobs.get(i as usize).map(|j| j.path.clone())) {
            let _ = std::process::Command::new("explorer").arg(p).spawn();
        }
    });

    let w = ui.as_weak();
    ui.on_sort_changed(move |i| {
        let ui = w.unwrap();
        with_app(|a| {
            remember(a);
            a.config.sort = SortKey::from_index(i);
            a.config.save();
            apply_sort(a);
        });
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_toggle_sort_order(move || {
        let ui = w.unwrap();
        let desc = with_app(|a| {
            remember(a);
            a.config.sort_desc = !a.config.sort_desc;
            a.config.save();
            apply_sort(a);
            a.config.sort_desc
        });
        ui.set_sort_desc(desc);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_move_up(move || move_selected(&w.unwrap(), true));
    let w = ui.as_weak();
    ui.on_move_down(move || move_selected(&w.unwrap(), false));

    let w = ui.as_weak();
    ui.on_reorder(move |from, to| reorder_drag(&w.unwrap(), from as usize, to as usize));

    let w = ui.as_weak();
    ui.on_merge_selected(move || merge_selected(&w.unwrap()));
    let w = ui.as_weak();
    ui.on_unmerge_selected(move || unmerge_selected(&w.unwrap()));

    let w = ui.as_weak();
    ui.on_printer_changed(move |i| {
        let ui = w.unwrap();
        with_app(|a| {
            a.config.printer = a.printers.get(i as usize).cloned();
            a.config.save();
        });
        request_preview(&ui);
    });

    let w = ui.as_weak();
    ui.on_settings_changed(move |field| {
        let ui = w.unwrap();
        let s = PrintSettings {
            orientation: Orientation::from_index(ui.get_orientation_index()),
            color: ColorMode::from_index(ui.get_color_index()),
            paper: Paper::from_index(ui.get_paper_index()),
            duplex: Duplex::from_index(ui.get_duplex_index()),
            fit: Fit::from_index(ui.get_fit_index()),
            copies: ui.get_copies().clamp(1, 999) as u32,
            nup: Nup::from_index(ui.get_nup_index()),
        };
        with_app(|a| {
            // 同步更新所有选中项，以及选中项所属拼版组的全部成员
            let touched_groups: HashSet<u32> = a.jobs.iter().filter(|j| j.selected).filter_map(|j| j.group).collect();
            for j in &mut a.jobs {
                if j.selected || j.group.is_some_and(|g| touched_groups.contains(&g)) {
                    apply_field(&mut j.settings, &s, field);
                }
            }
            a.sheet = 0;
        });
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_page_range_edited(move |text| {
        let ui = w.unwrap();
        ui.set_mixed_range(false);
        let text = text.trim().to_string();
        with_app(|a| {
            for j in a.jobs.iter_mut().filter(|j| j.selected && j.kind.paged()) {
                j.page_range = text.clone();
            }
            a.sheet = 0;
        });
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_save_defaults(move || {
        let ui = w.unwrap();
        with_app(|a| {
            if let Some(j) = a.current.and_then(|i| a.jobs.get(i)) {
                a.config.defaults = j.settings;
                a.config.save();
            }
        });
        ui.set_status_text("已保存为新文件的默认设置".into());
    });

    let w = ui.as_weak();
    ui.on_prev_page(move || step_page(&w.unwrap(), -1));

    let w = ui.as_weak();
    ui.on_next_page(move || step_page(&w.unwrap(), 1));

    let w = ui.as_weak();
    ui.on_jump_page(move |text| {
        let ui = w.unwrap();
        let total = ui.get_preview_pages().max(1) as usize;
        if let Ok(n) = text.trim().parse::<usize>() {
            let target = n.clamp(1, total) - 1;
            let changed = with_app(|a| {
                let c = a.sheet != target;
                a.sheet = target;
                c
            });
            ui.set_preview_page_text((target + 1).to_string().into());
            if changed {
                ui.set_pan_x(0.0);
                ui.set_pan_y(0.0);
                request_preview(&ui);
            }
        } else {
            ui.set_preview_page_text(ui.get_preview_page().max(1).to_string().into());
        }
    });

    let w = ui.as_weak();
    ui.on_preview_scroll(move |dy| {
        let ui = w.unwrap();
        if dy.abs() < 0.1 {
            return;
        }
        if ctrl_down() {
            let step = if dy > 0.0 { 0.25 } else { -0.25 };
            set_zoom(&ui, ui.get_zoom() + step);
        } else if ui.get_zoom() <= 1.01 {
            // 适应模式下滚轮直接翻页（140ms 防抖避免滚轮一次跳多张）
            let allow = with_app(|a| {
                let now = std::time::Instant::now();
                let ok = a.last_wheel.is_none_or(|t| now.duration_since(t).as_millis() >= 140);
                if ok {
                    a.last_wheel = Some(now);
                }
                ok
            });
            if allow {
                step_page(&ui, if dy > 0.0 { -1 } else { 1 });
            }
        } else {
            ui.set_pan_y(ui.get_pan_y() + dy * 1.4);
        }
    });

    let w = ui.as_weak();
    ui.on_zoom_in(move || {
        let ui = w.unwrap();
        set_zoom(&ui, ui.get_zoom() + 0.25);
    });

    let w = ui.as_weak();
    ui.on_zoom_out(move || {
        let ui = w.unwrap();
        set_zoom(&ui, ui.get_zoom() - 0.25);
    });

    let w = ui.as_weak();
    ui.on_zoom_reset(move || set_zoom(&w.unwrap(), 1.0));

    let w = ui.as_weak();
    ui.on_print_all(move || submit(&w.unwrap(), false, Action::Print));
    let w = ui.as_weak();
    ui.on_print_selected(move || submit(&w.unwrap(), true, Action::Print));
    let w = ui.as_weak();
    ui.on_export_pdf(move |selected, preserve| submit(&w.unwrap(), selected, Action::Export(preserve)));
    let w = ui.as_weak();
    ui.on_cancel_print(move || cancel(&w.unwrap()));
    let w = ui.as_weak();
    ui.on_retry_failed(move || retry(&w.unwrap()));

    let w = ui.as_weak();
    ui.on_toggle_menu(move || {
        let ui = w.unwrap();
        if shell::is_installed() {
            match shell::uninstall() {
                Ok(()) => ui.set_status_text("已移除右键菜单和「发送到」".into()),
                Err(e) => ui.set_status_text(format!("移除失败：{e}").into()),
            }
        } else {
            match shell::install() {
                Ok(r) => ui.set_status_text(
                    match r.modern_menu {
                        Ok(()) => {
                            "已安装：Win11 一级右键菜单、经典菜单和「发送到」。若未立即出现，请重新打开资源管理器窗口".to_string()
                        }
                        Err(e) => format!("已安装经典右键菜单和「发送到」；Win11 一级菜单未安装：{e}"),
                    }
                    .into(),
                ),
                Err(e) => ui.set_status_text(format!("安装失败：{e}").into()),
            }
        }
        ui.set_menu_installed(shell::is_installed());
    });
}

// ───────────────────────── 界面刷新与预览 ─────────────────────────

fn load_panel(ui: &AppWindow) {
    let (s, range) = with_app(|a| {
        let cur = a.current.and_then(|i| a.jobs.get(i));
        let s = cur.map(|j| j.settings).unwrap_or(a.config.defaults);
        (
            s,
            cur.filter(|j| j.selected && j.kind.paged())
                .or_else(|| a.jobs.iter().find(|j| j.selected && j.kind.paged()))
                .map(|j| j.page_range.clone())
                .unwrap_or_default(),
        )
    });
    ui.set_orientation_index(s.orientation.index());
    ui.set_color_index(s.color.index());
    ui.set_paper_index(s.paper.index());
    ui.set_duplex_index(s.duplex.index());
    ui.set_fit_index(s.fit.index());
    ui.set_nup_index(s.nup.index());
    ui.set_copies(s.copies as i32);
    let mixed = with_app(|a| a.jobs.iter().any(|j| j.selected && j.kind.paged() && j.page_range != range));
    ui.set_mixed_range(mixed);
    ui.set_page_range(if mixed { "".into() } else { range.into() });
    update_validation(ui);
}

fn refresh(ui: &AppWindow) {
    update_rows(ui);
    request_preview(ui);
}

fn job_pages_text(j: &Job) -> String {
    match (&j.error, j.pages) {
        (Some(_), _) => "无法处理".into(),
        (None, Some(n)) => format!("{n} 页"),
        (None, None) if j.kind == FileKind::Office && j.pdf.is_none() => "转换中…".into(),
        (None, None) => "…".into(),
    }
}

/// 给当前存在的拼版组分配从 1 开始的连续显示序号
fn display_group_numbers(jobs: &[Job]) -> HashMap<u32, i32> {
    let mut map = HashMap::new();
    let mut next = 1i32;
    for j in jobs {
        if let Some(g) = j.group {
            map.entry(g).or_insert_with(|| {
                let n = next;
                next += 1;
                n
            });
        }
    }
    map
}

fn update_validation(ui: &AppWindow) {
    let error = with_app(|a| {
        a.jobs.iter().filter(|j| j.selected && j.kind.paged()).find_map(|j| {
            pagerange::validate(&j.page_range, j.pages)
                .err()
                .map(|e| if a.jobs.iter().filter(|j| j.selected).count() > 1 { format!("{} · {e}", file_name(&j.path)) } else { e })
        })
    });
    ui.set_page_range_error(error.unwrap_or_default().into());
}

fn update_rows(ui: &AppWindow) {
    update_validation(ui);
    let (summary, selected, paged, can_merge, can_unmerge, editing_group, target) = with_app(|a| {
        let gnums = display_group_numbers(&a.jobs);
        let rows: Vec<FileRow> = a
            .jobs
            .iter()
            .enumerate()
            .map(|(i, j)| {
                let range = pagerange::describe(&j.page_range, j.pages);
                let summary = match range {
                    Some(r) => format!("{r} · {}", j.settings.summary()),
                    None => j.settings.summary(),
                };
                let gnum = j.group.and_then(|g| gnums.get(&g).copied()).unwrap_or(0);
                FileRow {
                    id: j.id as i32,
                    name: file_name(&j.path).into(),
                    folder: j.path.parent().map(|p| p.display().to_string()).unwrap_or_default().into(),
                    kind_id: j.kind.kind_id(),
                    pages: job_pages_text(j).into(),
                    summary: summary.into(),
                    status: match (&j.error, &j.status) {
                        (Some(e), _) => e.clone().into(),
                        (None, JobStatus::Pending) => SharedString::new(),
                        (None, s) => s.label().into(),
                    },
                    failed: j.error.is_some() || matches!(j.status, JobStatus::Failed(_)),
                    selected: j.selected,
                    current: j.selected && a.current == Some(i),
                    group_id: gnum,
                    group_label: if gnum > 0 { format!("拼版 {gnum}").into() } else { SharedString::new() },
                }
            })
            .collect();
        if a.rows.row_count() == rows.len() {
            for (i, r) in rows.into_iter().enumerate() {
                if a.rows.row_data(i).as_ref() != Some(&r) {
                    a.rows.set_row_data(i, r);
                }
            }
        } else {
            a.rows.set_vec(rows);
        }

        let selected = a.jobs.iter().filter(|j| j.selected).count();
        let paged = a.jobs.iter().any(|j| j.selected && j.kind.paged());
        let selected_groups: HashSet<Option<u32>> = a.jobs.iter().filter(|j| j.selected).map(|j| j.group).collect();
        // 选中 ≥2 个文件，且并非已经全部属于同一个拼版组时，允许「合并拼版」
        let all_same_group = selected_groups.len() == 1 && selected_groups.iter().next().is_some_and(|g| g.is_some());
        let can_merge = selected >= 2 && !all_same_group;
        let can_unmerge = a.jobs.iter().any(|j| j.selected && j.group.is_some());

        let cur_group = a.current.and_then(|i| a.jobs.get(i)).filter(|j| j.selected).and_then(|j| j.group);
        let editing_group = cur_group.is_some();

        let total_pages: usize = a.jobs.iter().filter_map(|j| j.pages).sum();
        let ranged = a.jobs.iter().any(|j| !j.page_range.is_empty());
        let actual: usize = a
            .jobs
            .iter()
            .filter_map(|j| {
                if j.page_range.is_empty() { j.pages } else { pagerange::parse(&j.page_range, j.pages?).ok().map(|v| v.len()) }
            })
            .sum();
        let summary = if a.jobs.is_empty() {
            "0 个文件".to_string()
        } else if ranged {
            format!("{} 个文件 · {actual}/{total_pages} 页", a.jobs.len())
        } else {
            format!("{} 个文件 · {} 页", a.jobs.len(), total_pages)
        };
        let target = if selected > 1 && !all_same_group {
            format!("批量修改 {} 个文件", output_jobs(&a.jobs, true).len())
        } else if let Some(g) = cur_group {
            let gnum = gnums.get(&g).copied().unwrap_or(1);
            let cnt = a.jobs.iter().filter(|j| j.group == Some(g)).count();
            format!("拼版 {gnum}（共 {cnt} 个文件共用此设置）")
        } else {
            match selected {
                0 => "未选择文件".to_string(),
                1 => a.jobs.iter().find(|j| j.selected).map(|j| file_name(&j.path)).unwrap_or_default(),
                n => format!("修改将应用到 {n} 个选中文件"),
            }
        };
        (summary, selected, paged, can_merge, can_unmerge, editing_group, target)
    });
    ui.set_list_summary(summary.into());
    ui.set_can_restore(ui.get_can_restore() && !with_app(|a| a.claimed));
    ui.set_can_undo(with_app(|a| !a.history.is_empty()));
    ui.set_selected_count(selected as i32);
    ui.set_output_count(with_app(|a| output_jobs(&a.jobs, true).len()) as i32);
    ui.set_can_retry(with_app(|a| a.jobs.iter().any(|j| j.error.is_some() || matches!(j.status, JobStatus::Failed(_)))));
    ui.set_has_selection(selected > 0);
    ui.set_has_paged_selection(paged);
    ui.set_can_merge(can_merge);
    ui.set_can_unmerge(can_unmerge);
    ui.set_editing_group(editing_group);
    ui.set_settings_target(target.into());
}

// ───────────────────────── 后台回调 ─────────────────────────

fn schedule(ui: &AppWindow, preview: bool) {
    if with_app(|a| {
        a.needs_preview |= preview;
        std::mem::replace(&mut a.scheduled, true)
    }) {
        return;
    }
    let w = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(35), move || {
        if let Some(ui) = w.upgrade() {
            let (preview, waiting) = with_app(|a| {
                a.scheduled = false;
                if a.config.sort == SortKey::Pages {
                    apply_sort(a);
                    a.needs_preview = true;
                }
                (
                    std::mem::take(&mut a.needs_preview),
                    a.waiting.filter(|(selected, _)| {
                        output_jobs(&a.jobs, *selected).iter().all(|j| j.pages.is_some() || j.error.is_some())
                    }),
                )
            });
            update_rows(&ui);
            if preview {
                request_preview(&ui);
            }
            if let Some((selected, action)) = waiting {
                submit(&ui, selected, action);
            }
        }
    });
}
fn on_office_done(ui: &AppWindow, done: office::Done) {
    let need_preview = with_app(|a| {
        let mut done_group = None;
        if let Some(j) = a.jobs.iter_mut().find(|j| j.id == done.id) {
            done_group = j.group;
            match done.result {
                Ok(pdf) => {
                    a.worker.send(Request::Inspect { id: j.id, path: pdf.clone(), kind: FileKind::Pdf });
                    j.pdf = Some(pdf);
                }
                Err(e) => j.error = Some(e),
            }
        }
        let cur = a.current.and_then(|i| a.jobs.get(i));
        cur.is_some_and(|c| c.id == done.id || (done_group.is_some() && c.group == done_group))
    });
    schedule(ui, need_preview);
}

fn on_worker_event(ui: &AppWindow, ev: Event) {
    match ev {
        Event::Inspected { id, result } => {
            let need_preview = with_app(|a| {
                let mut hit_group = None;
                if let Some(j) = a.jobs.iter_mut().find(|j| j.id == id) {
                    hit_group = j.group;
                    match result {
                        Ok(n) => j.pages = Some(n),
                        Err(e) => j.error = Some(e),
                    }
                }
                let cur = a.current.and_then(|i| a.jobs.get(i));
                cur.is_some_and(|c| c.id == id || (hit_group.is_some() && c.group == hit_group))
            });
            schedule(ui, need_preview);
        }
        Event::Preview { generation, image, sheet, sheets, info, warning } => {
            if generation != with_app(|a| a.preview_gen) {
                return;
            }
            let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(image.as_raw(), image.width(), image.height());
            let frame = Frame { image: slint::Image::from_rgba8(buf), sheet, sheets, info: info.into(), warning: warning.into() };
            with_app(|a| {
                a.sheet = sheet;
                if let Some(key) = a.image_previews.pending.take() {
                    a.image_previews.insert(key, frame.clone(), image.as_raw().len());
                }
            });
            frame.show(ui);
        }
        Event::PreviewFailed { generation, message } => {
            if generation != with_app(|a| a.preview_gen) {
                return;
            }
            with_app(|a| a.image_previews.pending = None);
            ui.set_has_preview(false);
            ui.set_preview_info("".into());
            ui.set_preview_warning("".into());
            ui.set_preview_message(format!("无法预览：{message}").into());
        }
        Event::PrintStatus { ids, status, done, total } => {
            with_app(|a| {
                for j in a.jobs.iter_mut().filter(|j| ids.contains(&j.id)) {
                    j.status = status.clone();
                }
            });
            ui.set_progress(if total > 0 { done as f32 / total as f32 } else { 0.0 });
            ui.set_status_text(format!("正在打印 {done}/{total}…").into());
            update_rows(ui);
        }
        Event::PrintFinished { ok, failed, cancelled } => {
            with_app(|a| a.cancel = None);
            ui.set_printing(false);
            ui.set_progress(1.0);
            let mut msg = format!("完成：{ok} 个文件已发送到打印队列");
            let skipped = with_app(|a| a.skipped);
            if skipped > 0 {
                msg.push_str(&format!("，跳过 {skipped} 个"));
            }
            if failed > 0 {
                msg.push_str(&format!("，{failed} 个失败（见列表）"));
            }
            if cancelled {
                msg.push_str("，已取消剩余任务");
            }
            ui.set_status_text(msg.into());
            update_rows(ui);
        }
        Event::ExportFinished { result } => {
            ui.set_exporting(false);
            match result {
                Ok((path, pages)) => {
                    ui.set_status_text(
                        format!("已导出 {pages} 页，跳过 {} 个文件：{}", with_app(|a| a.skipped), path.display()).into(),
                    );
                    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                }
                Err(e) => ui.set_status_text(format!("导出失败：{e}").into()),
            }
        }
    }
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    fn key(id: u64) -> ImageKey {
        ImageKey { id, settings: PrintSettings::default(), printer: 0, long_edge: 1400 }
    }

    fn frame() -> Frame {
        Frame { image: slint::Image::default(), sheet: 0, sheets: 1, info: "A4".into(), warning: SharedString::new() }
    }

    #[test]
    fn image_preview_matches_only_the_same_job_and_render_settings() {
        let mut cache = ImagePreviews::default();
        cache.insert(key(1), frame(), 1024);
        let mut mono = key(1);
        mono.settings.color = ColorMode::Mono;
        assert!(cache.get(mono).is_none());
        assert!(cache.get(ImageKey { printer: 1, ..key(1) }).is_none());
        assert!(cache.get(ImageKey { long_edge: 2400, ..key(1) }).is_none());
        assert!(cache.get(key(2)).is_none());
        assert!(cache.get(key(1)).is_some());
    }

    #[test]
    fn preview_budget_evicts_least_recently_used_image() {
        let mut cache = ImagePreviews::default();
        let size = 18 * 1024 * 1024;
        cache.insert(key(1), frame(), size);
        cache.insert(key(2), frame(), size);
        assert!(cache.get(key(1)).is_some());
        cache.insert(key(3), frame(), size);
        assert!(cache.get(key(2)).is_none());
        assert!(cache.get(key(1)).is_some());
        assert!(cache.get(key(3)).is_some());
    }
}

#[cfg(test)]
mod group_tests {
    use super::*;

    pub(super) fn job(id: u64, group: Option<u32>, selected: bool) -> Job {
        Job {
            id,
            path: format!("{id}.pdf").into(),
            kind: FileKind::Pdf,
            pdf: None,
            pages: Some(5),
            error: None,
            group,
            selected,
            before_group: None,
            settings: PrintSettings { nup: Nup::Four, copies: 3, color: ColorMode::Mono, ..Default::default() },
            page_range: "2-4".into(),
            status: JobStatus::Pending,
            modified: std::time::UNIX_EPOCH,
            size: 0,
        }
    }

    #[test]
    fn unmerge_resets_selected_and_last_member_only_to_one_up() {
        let mut jobs = [job(1, Some(1), true), job(2, Some(1), false), job(3, None, true)];
        let expected = PrintSettings { nup: Nup::One, ..jobs[0].settings };
        assert!(detach_selected(&mut jobs));
        for j in &jobs[..2] {
            assert_eq!(j.group, None);
            assert_eq!(j.settings, expected);
            assert_eq!(j.page_range, "2-4");
        }
        assert_eq!(jobs[2].settings.nup, Nup::Four);
        assert!(!detach_selected(&mut jobs));
    }

    #[test]
    fn partial_unmerge_keeps_remaining_group_until_it_becomes_a_singleton() {
        let mut jobs = [job(1, Some(1), true), job(2, Some(1), false), job(3, Some(1), false)];
        assert!(detach_selected(&mut jobs));
        assert_eq!(jobs[0].settings.nup, Nup::One);
        for j in &jobs[1..] {
            assert_eq!(j.group, Some(1));
            assert_eq!(j.settings.nup, Nup::Four);
        }
        cleanup_groups(&mut jobs[..2]);
        assert_eq!(jobs[1].group, None);
        assert_eq!(jobs[1].settings.nup, Nup::One);
    }

    #[test]
    fn detach_middle_restores_original_settings_and_keeps_queue_order() {
        let mut jobs = [job(1, Some(1), false), job(2, Some(1), true), job(3, Some(1), false)];
        jobs[1].before_group = Some(PrintSettings::default());
        detach_selected(&mut jobs);
        assert_eq!(jobs.each_ref().map(|j| j.id), [1, 3, 2]);
        assert_eq!(jobs[2].settings, PrintSettings::default());
        assert_eq!(jobs[2].page_range, "2-4");
    }
    #[test]
    fn changing_copies_keeps_other_fields() {
        let mut settings = job(1, None, true).settings;
        let original = settings;
        apply_field(&mut settings, &PrintSettings::default(), 6);
        assert_eq!(settings, PrintSettings { copies: 1, ..original });
    }
}
