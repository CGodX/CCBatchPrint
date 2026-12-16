use super::*;

// ───────────────────────── 拼版分组 ─────────────────────────

/// 同组成员连续显示，保持组内相对顺序。
pub(super) fn compact_groups(jobs: &mut [Job]) {
    let mut first = HashMap::new();
    let mut positions = HashMap::new();
    for (i, j) in jobs.iter().enumerate() {
        positions.insert(j.id, j.group.map(|g| *first.entry(g).or_insert(i)).unwrap_or(i));
    }
    jobs.sort_by_key(|j| positions[&j.id]);
}

fn leave_group(job: &mut Job) {
    job.group = None;
    if let Some(previous) = job.before_group.take() {
        job.settings = previous;
    }
    job.settings.nup = Nup::One;
}

/// 清除只剩 1 个成员的孤立拼版组
pub(super) fn cleanup_groups(jobs: &mut [Job]) {
    let mut counts: HashMap<u32, usize> = HashMap::new();
    for j in jobs.iter() {
        if let Some(g) = j.group {
            *counts.entry(g).or_default() += 1;
        }
    }
    for j in jobs {
        if let Some(g) = j.group {
            if counts.get(&g).copied().unwrap_or(0) < 2 {
                leave_group(j);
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
pub(super) fn merge_selected(ui: &AppWindow) {
    let result = with_app(|a| {
        let first = match a.jobs.iter().position(|j| j.selected) {
            Some(i) => i,
            None => return None,
        };
        let selected_count = a.jobs.iter().filter(|j| j.selected).count();
        if selected_count < 2 {
            return None;
        }
        remember(a);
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
                j.before_group.get_or_insert(j.settings);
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
        cleanup_groups(&mut a.jobs);
        compact_groups(&mut a.jobs);
        a.config.sort = SortKey::Manual;
        a.config.save();
        a.current = cur_id.and_then(|id| a.jobs.iter().position(|j| j.id == id)).or(Some(insert_at));
        a.anchor = a.current;
        a.sheet = 0;
        Some((n, nup_label))
    });
    if let Some((count, nup_label)) = result {
        ui.set_sort_index(0);
        ui.set_status_text(tf("status_merged", &[("count", &count.to_string()), ("nup", nup_label)]).into());
        load_panel(ui);
        refresh(ui);
    }
}

/// 将选中项移出拼版组（若某组剩余不足 2 个文件则自动解散）
pub(super) fn detach_selected(jobs: &mut [Job]) -> bool {
    let mut changed = false;
    for job in jobs.iter_mut().filter(|j| j.selected && j.group.is_some()) {
        leave_group(job);
        changed = true;
    }
    if changed {
        cleanup_groups(jobs);
        compact_groups(jobs);
    }
    changed
}

pub(super) fn unmerge_selected(ui: &AppWindow) {
    let changed = with_app(|a| {
        let focus = a.current.map(|i| a.jobs[i].id);
        remember(a);
        let changed = detach_selected(&mut a.jobs);
        a.current = focus.and_then(|id| a.jobs.iter().position(|j| j.id == id));
        a.anchor = a.current;
        if changed {
            a.sheet = 0;
        }
        changed
    });
    if changed {
        ui.set_status_text(t("status_unmerged_reset").into());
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
pub(super) fn reorder_drag(ui: &AppWindow, from: usize, to: usize) {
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
                remember(a);
                let item = a.jobs.remove(from);
                a.jobs.insert(target, item);
            } else {
                // 拖到组外：整组一起移动，并避免插入到其它拼版组中间
                to = snap_outside_groups(&a.jobs, to, Some(gid));
                remember(a);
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
            remember(a);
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
