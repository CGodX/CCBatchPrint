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

/// UI 线程上的全部状态
struct App {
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
    let ui = AppWindow::new()?;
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
            last_rendered_edge: 1400,
            last_wheel: None,
            rows,
        })
    });
    load_panel(&ui);
    refresh(&ui);
    wire_callbacks(&ui);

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
        add_paths(&ui, &initial);
    }

    // 安装版（位于 Program Files 且勾选了右键菜单）首次启动：为当前用户自动注册右键菜单
    let auto_menu = snapshot.is_none() && shell::should_auto_install_menu() && !with_app(|a| a.config.menu_auto_done) && !shell::is_installed();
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

    if let Some(out) = snapshot {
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
                    .map(|img| img.save(&out).map(|_| format!("OK {}x{} preview={}", buf.width(), buf.height(), ui.get_has_preview())).unwrap_or_else(|e| e.to_string()))
                    .unwrap_or_else(|| "bad buffer".into()),
                Err(e) => format!("ERR {e}"),
            };
            let _ = std::fs::write("dev-result.txt", msg);
            let _ = slint::quit_event_loop();
        });
    }

    ui.run()?;
    Ok(())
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
        with_app(|a| {
            let cur_id = a.current.and_then(|i| a.jobs.get(i)).map(|j| j.id);
            a.jobs.retain(|j| !j.selected);
            cleanup_groups(a);
            a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
            if a.current.is_none() && !a.jobs.is_empty() {
                a.current = Some(0);
                a.jobs[0].selected = true;
            }
            a.anchor = a.current;
            a.sheet = 0;
        });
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
            a.jobs.remove(i);
            cleanup_groups(a);
            a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
            if a.current.is_none() && !a.jobs.is_empty() {
                let next = i.min(a.jobs.len() - 1);
                a.current = Some(next);
                a.jobs[next].selected = true;
            }
            a.anchor = a.current;
            a.sheet = 0;
        });
        load_panel(&ui);
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_clear_all(move || {
        let ui = w.unwrap();
        with_app(|a| {
            a.jobs.clear();
            a.current = None;
            a.anchor = None;
            a.sheet = 0;
            a.next_group = 1;
        });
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
        update_rows(&ui);
    });

    let w = ui.as_weak();
    ui.on_row_pressed(move |i, ctrl, shift| {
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
            a.current = Some(i);
            let new_key = (a.jobs[i].group, a.jobs[i].id);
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
    ui.on_settings_changed(move || {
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
                    j.settings = s;
                }
            }
            a.sheet = 0;
        });
        refresh(&ui);
    });

    let w = ui.as_weak();
    ui.on_page_range_edited(move |text| {
        let ui = w.unwrap();
        let text = text.trim().to_string();
        match pagerange::validate(&text) {
            Ok(()) => {
                ui.set_page_range_error("".into());
                with_app(|a| {
                    a.jobs.iter_mut().filter(|j| j.selected && j.kind.paged()).for_each(|j| j.page_range = text.clone());
                    a.sheet = 0;
                });
                refresh(&ui);
            }
            Err(_) if text.is_empty() => {}
            Err(e) => ui.set_page_range_error(e.into()),
        }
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
    ui.on_print_all(move || start_print(&w.unwrap(), false));
    let w = ui.as_weak();
    ui.on_print_selected(move || start_print(&w.unwrap(), true));
    let w = ui.as_weak();
    ui.on_export_pdf(move || start_export(&w.unwrap()));

    ui.on_cancel_print(move || {
        with_app(|a| a.worker.cancel.store(true, std::sync::atomic::Ordering::Relaxed));
    });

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
                        Ok(()) => "已安装：Win11 一级右键菜单、经典菜单和「发送到」。若未立即出现，请重新打开资源管理器窗口".to_string(),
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

// ───────────────────────── 拼版分组 ─────────────────────────

/// 清除只剩 1 个成员的孤立拼版组
fn cleanup_groups(a: &mut App) {
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for j in &a.jobs {
        if let Some(g) = j.group {
            *counts.entry(g).or_default() += 1;
        }
    }
    for j in &mut a.jobs {
        if let Some(g) = j.group {
            if counts.get(&g).copied().unwrap_or(0) < 2 {
                j.group = None;
            }
        }
    }
}

/// 根据待拼版页数智能推荐每张版数：2→2合1，3~4→4合1，5~6→6合1，7~9→9合1，更多默认4合1
fn smart_nup(total_pages: usize) -> Nup {
    match total_pages {
        0..=2 => Nup::Two,
        3..=4 => Nup::Four,
        5..=6 => Nup::Six,
        7..=9 => Nup::Nine,
        _ => Nup::Four,
    }
}

/// 把选中的 ≥2 个文件合并为一个拼版组（聚集到第一个选中项位置，按页数智能选 2/4/6/9 合 1）
fn merge_selected(ui: &AppWindow) {
    let result = with_app(|a| {
        let first = match a.jobs.iter().position(|j| j.selected) {
            Some(i) => i,
            None => return None,
        };
        let selected_count = a.jobs.iter().filter(|j| j.selected).count();
        if selected_count < 2 {
            return None;
        }
        let total_pages: usize = a
            .jobs
            .iter()
            .filter(|j| j.selected)
            .map(|j| {
                let total = j.pages.unwrap_or(1);
                pagerange::parse(&j.page_range, total).map(|v| v.len()).unwrap_or(total).max(1)
            })
            .sum();
        let cur_id = a.current.and_then(|i| a.jobs.get(i)).map(|j| j.id);
        let mut settings = a.current.and_then(|i| a.jobs.get(i)).unwrap_or(&a.jobs[first]).settings;
        if settings.nup == Nup::One {
            settings.nup = smart_nup(total_pages);
        }
        let nup_label = settings.nup.label();
        let gid = a.next_group;
        a.next_group += 1;

        let mut picked = Vec::with_capacity(selected_count);
        let mut rest = Vec::with_capacity(a.jobs.len() - selected_count);
        let mut insert_at = 0usize;
        for (idx, mut j) in a.jobs.drain(..).enumerate() {
            if idx == first {
                insert_at = rest.len();
            }
            if j.selected {
                j.group = Some(gid);
                j.settings = settings;
                picked.push(j);
            } else {
                rest.push(j);
            }
        }
        let n = picked.len();
        rest.splice(insert_at..insert_at, picked);
        a.jobs = rest;
        cleanup_groups(a);
        a.config.sort = SortKey::Manual;
        a.config.save();
        a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id)).or(Some(insert_at));
        a.anchor = a.current;
        a.sheet = 0;
        Some((n, nup_label))
    });
    if let Some((count, nup_label)) = result {
        ui.set_sort_index(0);
        ui.set_status_text(format!("已将 {count} 个文件合并为拼版组（已智能设为 {nup_label}，右侧可随时调整）").into());
        load_panel(ui);
        refresh(ui);
    }
}

/// 将选中项移出拼版组（若某组剩余不足 2 个文件则自动解散）
fn unmerge_selected(ui: &AppWindow) {
    let changed = with_app(|a| {
        let mut any = false;
        for j in &mut a.jobs {
            if j.selected && j.group.is_some() {
                j.group = None;
                any = true;
            }
        }
        if any {
            cleanup_groups(a);
            a.sheet = 0;
        }
        any
    });
    if changed {
        ui.set_status_text("已取消拼版".into());
        load_panel(ui);
        refresh(ui);
    }
}

/// 组在列表中的连续区间 [start, end]（包含两端）
fn group_span(jobs: &[Job], gid: u32) -> Option<(usize, usize)> {
    let first = jobs.iter().position(|j| j.group == Some(gid))?;
    let last = jobs.iter().rposition(|j| j.group == Some(gid))?;
    Some((first, last))
}

/// 拖拽排序：`from` 为原索引，`to` 为目标插入缝隙（0..=len）
fn reorder_drag(ui: &AppWindow, from: usize, to: usize) {
    let moved = with_app(|a| {
        let n = a.jobs.len();
        if from >= n {
            return false;
        }
        let mut to = to.min(n);
        let cur_id = a.current.and_then(|i| a.jobs.get(i)).map(|j| j.id);
        let from_group = a.jobs[from].group;

        if let Some(gid) = from_group {
            let Some((gs, ge)) = group_span(&a.jobs, gid) else { return false };
            if to >= gs && to <= ge + 1 {
                // 组内调整顺序
                let target = if to > from { to - 1 } else { to };
                if target == from {
                    return false;
                }
                let item = a.jobs.remove(from);
                a.jobs.insert(target, item);
            } else {
                // 拖到组外：整组一起移动，并避免插入到其它拼版组中间
                to = snap_outside_groups(&a.jobs, to, Some(gid));
                let block: Vec<Job> = a.jobs.drain(gs..=ge).collect();
                let insert_at = if to > ge { to - block.len() } else { to };
                a.jobs.splice(insert_at..insert_at, block);
            }
        } else {
            to = snap_outside_groups(&a.jobs, to, None);
            let target = if to > from { to - 1 } else { to };
            if target == from {
                return false;
            }
            let item = a.jobs.remove(from);
            a.jobs.insert(target, item);
        }

        a.config.sort = SortKey::Manual;
        a.config.save();
        a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
        a.anchor = a.current;
        true
    });
    if moved {
        ui.set_sort_index(0);
        refresh(ui);
    }
}

/// 若插入缝隙落在某个拼版组内部，吸附到该组较近的边缘，保证拼版组视觉上始终连续
fn snap_outside_groups(jobs: &[Job], to: usize, ignore: Option<u32>) -> usize {
    if to == 0 || to >= jobs.len() {
        return to;
    }
    let left = jobs[to - 1].group;
    let right = jobs[to].group;
    if let Some(g) = left {
        if left == right && Some(g) != ignore {
            if let Some((gs, ge)) = group_span(jobs, g) {
                return if to - gs <= (ge + 1) - to { gs } else { ge + 1 };
            }
        }
    }
    to
}

// ───────────────────────── 文件加入与排序 ─────────────────────────

/// 加入文件/文件夹（自动去重）
fn add_paths(ui: &AppWindow, paths: &[PathBuf]) {
    let found = scan::expand(paths, ui.get_recursive());
    let added = with_app(|a| {
        let mut added = 0usize;
        let first_new = a.jobs.len();
        for (path, kind) in found {
            if a.jobs.iter().any(|j| j.path == path) {
                continue;
            }
            let id = a.next_id;
            a.next_id += 1;
            if kind == FileKind::Office {
                a.office.submit(id, path.clone());
            } else {
                a.worker.send(Request::Inspect { id, path: path.clone(), kind });
            }
            let meta = std::fs::metadata(&path).ok();
            a.jobs.push(Job {
                id,
                path,
                kind,
                pdf: None,
                pages: None,
                error: None,
                settings: a.config.defaults,
                group: None,
                page_range: String::new(),
                selected: false,
                status: JobStatus::Pending,
                modified: meta.as_ref().and_then(|m| m.modified().ok()).unwrap_or(std::time::UNIX_EPOCH),
                size: meta.map(|m| m.len()).unwrap_or(0),
            });
            added += 1;
        }
        if added > 0 && a.current.is_none() {
            a.current = Some(first_new);
            a.anchor = Some(first_new);
            a.jobs[first_new].selected = true;
            a.sheet = 0;
        }
        apply_sort(a);
        added
    });

    if added > 0 {
        ui.set_status_text(format!("已添加 {added} 个文件").into());
    } else if !paths.is_empty() {
        ui.set_status_text("没有找到新的可打印文件".into());
    }
    load_panel(ui);
    refresh(ui);
}

fn cmp_job(x: &Job, y: &Job, key: SortKey, desc: bool) -> std::cmp::Ordering {
    let name = |j: &Job| file_name(&j.path).to_lowercase();
    let o = match key {
        SortKey::Manual => std::cmp::Ordering::Equal,
        SortKey::Name => natord::compare(&name(x), &name(y)),
        SortKey::Modified => x.modified.cmp(&y.modified),
        SortKey::Kind => x.kind.label().cmp(y.kind.label()).then_with(|| natord::compare(&name(x), &name(y))),
        SortKey::Size => x.size.cmp(&y.size),
        SortKey::Pages => x.pages.unwrap_or(0).cmp(&y.pages.unwrap_or(0)),
    };
    if desc { o.reverse() } else { o }
}

/// 按当前排序方式重排，同时保持每个拼版组内部连续
fn apply_sort(a: &mut App) {
    let key = a.config.sort;
    if key == SortKey::Manual {
        return;
    }
    let desc = a.config.sort_desc;
    let cur_id = a.current.and_then(|i| a.jobs.get(i)).map(|j| j.id);

    let mut units: Vec<Vec<Job>> = Vec::new();
    let mut group_pos: HashMap<u32, usize> = HashMap::new();
    for j in a.jobs.drain(..) {
        if let Some(g) = j.group {
            if let Some(&pos) = group_pos.get(&g) {
                units[pos].push(j);
            } else {
                group_pos.insert(g, units.len());
                units.push(vec![j]);
            }
        } else {
            units.push(vec![j]);
        }
    }
    for u in &mut units {
        if u.len() > 1 {
            u.sort_by(|x, y| cmp_job(x, y, key, desc));
        }
    }
    units.sort_by(|x, y| cmp_job(&x[0], &y[0], key, desc));
    a.jobs = units.into_iter().flatten().collect();
    a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id));
    a.anchor = a.current;
}

/// Alt+↑/↓ 键盘微调顺序
fn move_selected(ui: &AppWindow, up: bool) {
    let target = with_app(|a| {
        let cur = a.current?;
        let to = if up { cur.checked_sub(1)? } else { (cur + 2).min(a.jobs.len()) };
        Some((cur, to))
    });
    if let Some((from, to)) = target {
        reorder_drag(ui, from, to);
    }
}

// ───────────────────────── 界面刷新与预览 ─────────────────────────

fn load_panel(ui: &AppWindow) {
    let (s, range) = with_app(|a| {
        let cur = a.current.and_then(|i| a.jobs.get(i));
        let s = cur.map(|j| j.settings).unwrap_or(a.config.defaults);
        (s, cur.map(|j| j.page_range.clone()).unwrap_or_default())
    });
    ui.set_orientation_index(s.orientation.index());
    ui.set_color_index(s.color.index());
    ui.set_paper_index(s.paper.index());
    ui.set_duplex_index(s.duplex.index());
    ui.set_fit_index(s.fit.index());
    ui.set_nup_index(s.nup.index());
    ui.set_copies(s.copies as i32);
    ui.set_page_range(range.into());
    ui.set_page_range_error("".into());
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

fn update_rows(ui: &AppWindow) {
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
                    current: a.current == Some(i),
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

        let cur_group = a.current.and_then(|i| a.jobs.get(i)).and_then(|j| j.group);
        let editing_group = cur_group.is_some();

        let total_pages: usize = a.jobs.iter().filter_map(|j| j.pages).sum();
        let summary = if a.jobs.is_empty() {
            "文件队列".to_string()
        } else {
            format!("{} 个文件 · {} 页", a.jobs.len(), total_pages)
        };
        let target = if let Some(g) = cur_group {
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
    ui.set_selected_count(selected as i32);
    ui.set_has_selection(selected > 0);
    ui.set_has_paged_selection(paged);
    ui.set_can_merge(can_merge);
    ui.set_can_unmerge(can_unmerge);
    ui.set_editing_group(editing_group);
    ui.set_settings_target(target.into());
}

#[cfg(windows)]
fn ctrl_down() -> bool {
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
fn ctrl_down() -> bool {
    false
}

fn desired_long_edge(zoom: f32) -> u32 {
    ((1400.0 * zoom.max(1.0)).round() as u32).clamp(1400, 2400)
}

fn step_page(ui: &AppWindow, delta: i32) {
    let total = ui.get_preview_pages().max(1) as usize;
    let changed = with_app(|a| {
        let next = if delta < 0 { a.sheet.saturating_sub((-delta) as usize) } else { (a.sheet + delta as usize).min(total - 1) };
        let c = next != a.sheet;
        a.sheet = next;
        c
    });
    if changed {
        ui.set_pan_x(0.0);
        ui.set_pan_y(0.0);
        request_preview(ui);
    }
}

fn set_zoom(ui: &AppWindow, z: f32) {
    let mut z = (z * 4.0).round() / 4.0;
    z = z.clamp(0.5, 3.0);
    if (z - 1.0).abs() < 0.02 {
        z = 1.0;
    }
    ui.set_zoom(z);
    if z <= 1.01 {
        ui.set_pan_x(0.0);
        ui.set_pan_y(0.0);
    }
    let want = desired_long_edge(z);
    let last = with_app(|a| a.last_rendered_edge);
    if (want as i32 - last as i32).abs() >= 300 {
        request_preview(ui);
    }
}

fn plan_item(j: &Job) -> Option<PlanItem> {
    j.doc_ref().map(|(path, kind)| PlanItem { path, kind, range: j.page_range.clone() })
}

fn request_preview(ui: &AppWindow) {
    let printer_index = ui.get_printer_index();
    let long_edge = desired_long_edge(ui.get_zoom());
    let message: Option<String> = with_app(|a| {
        let printer = a.printers.get(printer_index.max(0) as usize).cloned();
        let Some(job) = a.current.and_then(|i| a.jobs.get(i)) else { return Some(String::new()) };
        let (items, settings) = if let Some(gid) = job.group {
            let items: Vec<PlanItem> = a.jobs.iter().filter(|j| j.group == Some(gid)).filter_map(plan_item).collect();
            if items.is_empty() {
                return Some("等待拼版组内文件就绪…".to_string());
            }
            (items, job.settings)
        } else {
            match plan_item(job) {
                Some(it) => (vec![it], job.settings),
                None => {
                    return Some(match &job.error {
                        Some(e) => format!("无法预览：{e}"),
                        None => "正在转换 Office 文档…".to_string(),
                    });
                }
            }
        };
        a.preview_gen += 1;
        a.last_rendered_edge = long_edge;
        a.worker.send(Request::Preview { generation: a.preview_gen, items, settings, sheet: a.sheet, printer, long_edge });
        None
    });
    if let Some(msg) = message {
        ui.set_has_preview(false);
        ui.set_preview_info("".into());
        ui.set_preview_warning("".into());
        ui.set_preview_message(if msg.is_empty() { "右键文件/文件夹选择「用 CCBatchPrint 批量打印」，或点击上方「添加文件」".into() } else { msg.into() });
    }
}

// ───────────────────────── 打印与导出 ─────────────────────────

/// 按列表顺序构建打印/导出组：独立文件单独一组，同拼版组的文件按列表顺序合并为一组
fn build_groups(a: &App, only_selected: bool) -> (Vec<Group>, usize) {
    let chosen: Vec<&Job> = a.jobs.iter().filter(|j| !only_selected || j.selected).collect();
    let skipped = chosen.iter().filter(|j| j.doc_ref().is_none()).count();
    let ready: Vec<&Job> = chosen.into_iter().filter(|j| j.doc_ref().is_some()).collect();

    let mut groups = Vec::new();
    let mut emitted_groups: HashSet<u32> = HashSet::new();
    let gnums = display_group_numbers(&a.jobs);

    for j in &ready {
        if let Some(gid) = j.group {
            if !emitted_groups.insert(gid) {
                continue;
            }
            let members: Vec<&&Job> = ready.iter().filter(|m| m.group == Some(gid)).collect();
            let gnum = gnums.get(&gid).copied().unwrap_or(1);
            groups.push(Group {
                ids: members.iter().map(|m| m.id).collect(),
                name: format!("CCBatchPrint 拼版 {gnum}（{} 个文件）", members.len()),
                items: members.iter().filter_map(|m| plan_item(m)).collect(),
                settings: j.settings,
            });
        } else {
            groups.push(Group {
                ids: vec![j.id],
                name: file_name(&j.path),
                items: vec![plan_item(j).unwrap()],
                settings: j.settings,
            });
        }
    }
    (groups, skipped)
}

fn start_print(ui: &AppWindow, only_selected: bool) {
    let i = ui.get_printer_index();
    let Some(printer) = with_app(|a| a.printers.get(i.max(0) as usize).cloned()) else {
        ui.set_status_text("请先选择打印机".into());
        return;
    };
    let (count, skipped) = with_app(|a| {
        let (groups, skipped) = build_groups(a, only_selected);
        let count: usize = groups.iter().map(|g| g.ids.len()).sum();
        for g in &groups {
            for id in &g.ids {
                if let Some(j) = a.jobs.iter_mut().find(|j| j.id == *id) {
                    j.status = JobStatus::Pending;
                }
            }
        }
        if count > 0 {
            a.worker.send(Request::Print { groups, printer: printer.clone() });
        }
        (count, skipped)
    });
    if count == 0 {
        ui.set_status_text("没有可打印的文件".into());
        return;
    }
    ui.set_printing(true);
    ui.set_progress(0.0);
    let mut msg = format!("正在发送 {count} 个文件到 {printer}…");
    if skipped > 0 {
        msg.push_str(&format!("（{skipped} 个未就绪或无法处理，已跳过）"));
    }
    ui.set_status_text(msg.into());
    update_rows(ui);
}

fn start_export(ui: &AppWindow) {
    let Some(path) = rfd::FileDialog::new().set_title("导出为 PDF").add_filter("PDF", &["pdf"]).set_file_name("合并打印.pdf").save_file() else {
        return;
    };
    let (count, skipped) = with_app(|a| {
        let (groups, skipped) = build_groups(a, false);
        let count: usize = groups.iter().map(|g| g.ids.len()).sum();
        if count > 0 {
            a.worker.send(Request::Export { groups, path: path.clone() });
        }
        (count, skipped)
    });
    if count == 0 {
        ui.set_status_text("没有可导出的文件".into());
        return;
    }
    ui.set_exporting(true);
    let mut msg = format!("正在合并导出 {count} 个文件…");
    if skipped > 0 {
        msg.push_str(&format!("（{skipped} 个未就绪或无法处理，已跳过）"));
    }
    ui.set_status_text(msg.into());
}

// ───────────────────────── 后台回调 ─────────────────────────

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
    update_rows(ui);
    if need_preview {
        request_preview(ui);
    }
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
                if a.config.sort == SortKey::Pages {
                    apply_sort(a);
                }
                let cur = a.current.and_then(|i| a.jobs.get(i));
                cur.is_some_and(|c| c.id == id || (hit_group.is_some() && c.group == hit_group))
            });
            update_rows(ui);
            if need_preview {
                request_preview(ui);
            }
        }
        Event::Preview { generation, image, sheet, sheets, info, warning } => {
            if generation != with_app(|a| a.preview_gen) {
                return;
            }
            with_app(|a| a.sheet = sheet);
            let buf = SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(image.as_raw(), image.width(), image.height());
            ui.set_preview(slint::Image::from_rgba8(buf));
            ui.set_has_preview(true);
            ui.set_preview_page(sheet as i32 + 1);
            ui.set_preview_pages(sheets as i32);
            ui.set_preview_page_text((sheet + 1).to_string().into());
            ui.set_preview_info(info.into());
            ui.set_preview_warning(warning.into());
        }
        Event::PreviewFailed { generation, message } => {
            if generation != with_app(|a| a.preview_gen) {
                return;
            }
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
            ui.set_printing(false);
            ui.set_progress(1.0);
            let mut msg = format!("完成：{ok} 个文件已发送到打印队列");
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
                    ui.set_status_text(format!("已导出 {pages} 页：{}", path.display()).into());
                    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                }
                Err(e) => ui.set_status_text(format!("导出失败：{e}").into()),
            }
        }
    }
}
