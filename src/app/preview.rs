use super::*;

#[cfg(windows)]
pub(super) fn ctrl_down() -> bool {
    unsafe extern "system" {
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }
    unsafe { (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0 }
}

#[cfg(not(windows))]
pub(super) fn ctrl_down() -> bool {
    false
}

pub(super) fn desired_long_edge(zoom: f32) -> u32 {
    ((1400.0 * zoom.max(1.0)).round() as u32).clamp(1400, 2400)
}

pub(super) fn step_page(ui: &AppWindow, delta: i32) {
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

pub(super) fn set_zoom(ui: &AppWindow, z: f32) {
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

pub(super) fn plan_item(j: &Job) -> Option<PlanItem> {
    j.doc_ref().map(|(path, kind)| PlanItem { path, kind, columns: j.columns, cuts: j.cuts.clone(), range: j.page_range.clone() })
}

pub(super) fn request_preview(ui: &AppWindow) {
    if with_app(|a| {
        let Some(cur) = a.current.and_then(|i| a.jobs.get(i)) else { return false };
        let ids = a.jobs.iter().filter(|j| j.id == cur.id || cur.group.is_some() && cur.group == j.group).map(|j| j.id).collect();
        recheck(a, &ids, false)
    }) {
        update_rows(ui);
    }
    let printer_index = ui.get_printer_index();
    let long_edge = desired_long_edge(ui.get_zoom());
    let mut cached = None;
    let message: Option<String> = with_app(|a| {
        let current = a.current.and_then(|i| a.jobs.get(i));
        let key = current
            .filter(|j| j.kind == FileKind::Image && j.columns == 1 && j.group.is_none() && j.error.is_none())
            .map(|j| ImageKey { id: j.id, settings: j.settings, printer: printer_index, long_edge });
        // 文件头检查和点击可能请求同一帧，避免在首帧尚未返回时重复排队。
        if key.is_some() && key == a.image_previews.pending {
            return None;
        }
        // 命中缓存或清空队列也要废弃旧请求，防止迟到的后台结果覆盖当前画面。
        a.preview_gen += 1;
        a.image_previews.pending = None;
        if let Some(frame) = key.and_then(|k| a.image_previews.get(k)) {
            a.sheet = frame.sheet;
            a.last_rendered_edge = long_edge;
            cached = Some(frame);
            return None;
        }
        let printer = a.printers.get(printer_index.max(0) as usize).cloned();
        let Some(job) = current else { return Some(String::new()) };
        for member in a.jobs.iter().filter(|j| j.id == job.id || job.group.is_some() && j.group == job.group) {
            if let Err(e) = pagerange::validate(&member.page_range, member.pages) {
                return Some(format!("{} · {e}", file_name(&member.path)));
            }
        }
        let (items, settings) = if let Some(gid) = job.group {
            let items: Vec<PlanItem> = a.jobs.iter().filter(|j| j.group == Some(gid)).filter_map(plan_item).collect();
            if let Some(e) = a.jobs.iter().filter(|j| j.group == Some(gid)).find_map(|j| j.error.as_ref()) {
                return Some(tf("preview_group_file_err", &[("err", e)]));
            }
            if items.len() != a.jobs.iter().filter(|j| j.group == Some(gid)).count() {
                return Some(t("preview_waiting_group").to_string());
            }
            (items, job.settings)
        } else {
            match plan_item(job) {
                Some(it) => (vec![it], job.settings),
                None => {
                    return Some(match &job.error {
                        Some(e) => tf("preview_error", &[("err", e)]),
                        None => t("preview_converting_office").to_string(),
                    });
                }
            }
        };
        a.image_previews.pending = key;
        a.last_rendered_edge = long_edge;
        a.worker.send(Request::Preview { generation: a.preview_gen, items, settings, sheet: a.sheet, printer, long_edge });
        None
    });
    if let Some(frame) = cached {
        frame.show(ui);
    } else if let Some(msg) = message {
        ui.set_has_preview(false);
        ui.set_preview_pages(0);
        ui.set_preview_info("".into());
        ui.set_preview_warning("".into());
        ui.set_preview_message(if msg.is_empty() {
            t("preview_drop_hint").into()
        } else {
            msg.into()
        });
    }
}
