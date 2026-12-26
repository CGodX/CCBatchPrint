use super::*;

// ───────────────────────── 文件加入与排序 ─────────────────────────

pub(crate) fn import_transfer(ui: &AppWindow, paths: Vec<PathBuf>, failed: usize) {
    if paths.is_empty() {
        ui.set_status_text(if failed > 0 {
            t("split_clip_failed").into()
        } else {
            t("status_no_printable_input").into()
        });
    } else {
        enqueue(ui, paths, failed);
    }
}

/// 加入文件/文件夹（自动去重）
pub(super) fn add_paths(ui: &AppWindow, paths: &[PathBuf]) {
    enqueue(ui, paths.to_vec(), 0);
}
type Found = Vec<(PathBuf, FileKind, u64, std::time::SystemTime)>;
pub(super) fn scan_files(paths: &[PathBuf], recursive: bool) -> Found {
    scan::expand(paths, recursive)
        .into_iter()
        .map(|(path, k)| {
            let (size, modified) = crate::worker::stamp(&path).unwrap_or((0, std::time::UNIX_EPOCH));
            (path, k, size, modified)
        })
        .collect()
}
fn enqueue(ui: &AppWindow, paths: Vec<PathBuf>, failed: usize) {
    with_app(|a| a.scans.push_back((paths, ui.get_recursive(), failed)));
    if !ui.get_scanning() {
        scan_next(ui);
    }
}
fn scan_next(ui: &AppWindow) {
    let w = ui.as_weak();
    if ui.get_waiting() || ui.get_printing() || ui.get_exporting() {
        ui.set_scanning(true);
        slint::Timer::single_shot(std::time::Duration::from_millis(300), move || {
            if let Some(ui) = w.upgrade() {
                scan_next(&ui)
            }
        });
        return;
    }
    let Some((paths, recursive, failed)) = with_app(|a| a.scans.pop_front()) else {
        ui.set_scanning(false);
        return;
    };
    ui.set_scanning(true);
    ui.set_status_text(t("status_scanning").into());
    std::thread::spawn(move || {
        let found = scan_files(&paths, recursive);
        let _ = w.upgrade_in_event_loop(move |ui| {
            finish_scan(&ui, found, failed);
            scan_next(&ui);
        });
    });
}
pub(super) fn finish_scan(ui: &AppWindow, found: Found, failed: usize) {
    let added = with_app(|a| {
        let mut added = 0usize;
        let first_new = a.jobs.len();
        let mut seen: HashSet<_> = a.jobs.iter().map(|j| j.path.clone()).collect();
        for (path, kind, size, modified) in found {
            if !seen.insert(path.clone()) {
                continue;
            }
            let id = a.next_id;
            a.next_id += 1;
            if kind == FileKind::Office {
                a.office.submit(id, path.clone());
            } else {
                a.worker.send(Request::Inspect { id, path: path.clone(), kind });
            }
            if added == 0 {
                remember(a);
                a.claimed = true;
            }
            a.jobs.push(Job {
                id,
                path,
                kind,
                pdf: None,
                pages: None,
                error: None,
                settings: a.config.defaults,
                group: None,
                before_group: None,
                page_range: String::new(),
                columns: 1,
                cuts: Default::default(),
                selected: false,
                status: JobStatus::Pending,
                modified,
                size,
            });
            added += 1;
        }
        let screenshot = added == 1
            && crate::transfer::is_attachment(&a.jobs[first_new].path)
            && file_name(&a.jobs[first_new].path).starts_with("剪贴板截图 ");
        if screenshot {
            for j in &mut a.jobs {
                j.selected = false;
            }
        }
        if added > 0 && (a.current.is_none() || screenshot) {
            a.current = Some(first_new);
            a.anchor = Some(first_new);
            a.jobs[first_new].selected = true;
            a.sheet = 0;
        }
        apply_sort(a);
        added
    });

    if added > 0 {
        ui.set_status_text(tf("status_files_added", &[("count", &added.to_string())]).into());
    } else {
        ui.set_status_text(t("status_no_new_files").into());
    }
    if failed > 0 {
        let cur = ui.get_status_text().to_string();
        ui.set_status_text(tf("status_failed_attachments", &[("msg", &cur), ("failed", &failed.to_string())]).into());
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
pub(super) fn apply_sort(a: &mut App) {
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
pub(super) fn move_selected(ui: &AppWindow, up: bool) {
    let target = with_app(|a| {
        let cur = a.current?;
        if !a.jobs.get(cur)?.selected {
            return None;
        }
        let to = if up { cur.checked_sub(1)? } else { (cur + 2).min(a.jobs.len()) };
        Some((cur, to))
    });
    if let Some((from, to)) = target {
        reorder_drag(ui, from, to);
    }
}
