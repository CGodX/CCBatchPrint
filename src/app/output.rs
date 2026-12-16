use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[derive(Clone, Copy)]
pub(super) enum Action {
    Print,
    Export(bool),
}

pub(super) fn output_jobs(jobs: &[Job], selected: bool) -> Vec<&Job> {
    let groups: HashSet<_> = jobs.iter().filter(|j| j.selected).filter_map(|j| j.group).collect();
    jobs.iter().filter(|j| !selected || j.selected || j.group.is_some_and(|g| groups.contains(&g))).collect()
}

#[derive(Default)]
struct Batch {
    groups: Vec<Group>,
    skipped: Vec<String>,
    pages: usize,
    sheets: usize,
    extra: usize,
    copies: usize,
}

fn plan(jobs: &[Job], selected: bool) -> Result<Batch, String> {
    let chosen = output_jobs(jobs, selected);
    let mut b = Batch::default();
    let numbers = display_group_numbers(jobs);
    for unit in chosen.chunk_by(|a, b| a.group.is_some() && a.group == b.group) {
        let first = unit[0];
        if unit.iter().any(|j| j.error.is_some() || j.doc_ref().is_none()) {
            for j in unit {
                b.skipped.push(format!("{} · {}", file_name(&j.path), j.error.as_deref().unwrap_or(t("output_group_member_err"))));
            }
            continue;
        }
        let mut pages = 0;
        for j in unit {
            pages +=
                pagerange::parse(&j.page_range, j.pages.unwrap_or(0)).map_err(|e| format!("{} · {e}", file_name(&j.path)))?.len();
            if selected && !j.selected {
                b.extra += 1;
            }
        }
        let s = first.settings;
        let (x, y) = s.nup.grids()[0];
        let sides = if s.duplex == Duplex::Simplex { 1 } else { 2 };
        b.pages += pages;
        b.copies += s.copies as usize;
        b.sheets += pages.div_ceil(x * y).div_ceil(sides) * s.copies as usize;
        b.groups.push(Group {
            ids: unit.iter().map(|j| j.id).collect(),
            name: first
                .group
                .map(|g| tf("spool_group_name", &[("n", &numbers[&g].to_string()), ("count", &unit.len().to_string())]))
                .unwrap_or_else(|| file_name(&first.path)),
            items: unit.iter().filter_map(|j| plan_item(j)).collect(),
            settings: s,
        });
    }
    Ok(b)
}

fn confirm(text: String) -> bool {
    rfd::MessageDialog::new().set_title(t("dlg_confirm_output")).set_description(text).set_buttons(rfd::MessageButtons::YesNo).show()
        == rfd::MessageDialogResult::Yes
}

pub(super) fn submit(ui: &AppWindow, selected: bool, action: Action) {
    if ui.get_printing() || ui.get_exporting() || ui.get_scanning() && !ui.get_waiting() {
        return;
    }
    ui.set_waiting(false);
    let mut changed = false;
    let pending = with_app(|a| {
        a.waiting = None;
        let ids: HashSet<_> = output_jobs(&a.jobs, selected).iter().map(|j| j.id).collect();
        changed = recheck(a, &ids, false);
        let pending = output_jobs(&a.jobs, selected).iter().any(|j| j.pages.is_none() && j.error.is_none());
        if pending && !changed {
            a.waiting = Some((selected, action));
        }
        pending
    });
    if changed {
        refresh(ui);
        ui.set_status_text(t("status_source_changed").into());
        return;
    }
    if pending {
        ui.set_waiting(true);
        ui.set_status_text(t("status_waiting_ready").into());
        return;
    }
    let b = match with_app(|a| Some(plan(&a.jobs, selected))).unwrap() {
        Ok(b) => b,
        Err(e) => {
            ui.set_status_text(tf("status_invalid_page_range", &[("err", &e)]).into());
            return;
        }
    };
    let count: usize = b.groups.iter().map(|g| g.ids.len()).sum();
    let skipped = b.skipped.len();
    let details = b.skipped.iter().take(10).cloned().collect::<Vec<_>>().join("\n");
    if count == 0 {
        ui.set_status_text(t("status_no_ready_files").into());
        if skipped > 0 {
            rfd::MessageDialog::new().set_title(t("dlg_cannot_output")).set_description(details).show();
        }
        return;
    }
    let printer = with_app(|a| a.printers.get(ui.get_printer_index() as usize).cloned());
    let print = matches!(action, Action::Print);
    if print && printer.is_none() {
        ui.set_status_text(t("status_select_printer").into());
        return;
    }
    if skipped > 0 || b.extra > 0 || print && (count >= 10 || b.sheets >= 10 || b.copies >= 10) {
        let mut msg = tf("confirm_pages_summary", &[("files", &count.to_string()), ("pages", &b.pages.to_string())]);
        if print {
            msg += &tf(
                "confirm_print_plan",
                &[
                    ("printer", printer.as_deref().unwrap()),
                    ("jobs", &b.groups.len().to_string()),
                    ("copies", &b.copies.to_string()),
                    ("sheets", &b.sheets.to_string()),
                ],
            );
        }
        if b.extra > 0 {
            msg += &tf("confirm_extra_group", &[("extra", &b.extra.to_string())]);
        }
        if skipped > 0 {
            msg += &tf("confirm_skipped_list", &[("skipped", &skipped.to_string()), ("details", &details)]);
        }
        let prompt_key = if print { "confirm_continue_print" } else { "confirm_continue_export" };
        if !confirm(tf(prompt_key, &[("msg", &msg)])) {
            ui.set_status_text(t("status_output_cancelled").into());
            return;
        }
    }
    let groups = b.groups;
    match action {
        Action::Print => {
            let printer = printer.unwrap();
            let cancel = Arc::new(AtomicBool::new(false));
            ui.set_printing(true);
            ui.set_progress(0.);
            ui.set_status_text(tf("status_sending_print", &[("count", &count.to_string()), ("printer", &printer)]).into());
            with_app(|a| {
                let ids: HashSet<_> = groups.iter().flat_map(|g| g.ids.iter().copied()).collect();
                for j in &mut a.jobs {
                    if ids.contains(&j.id) {
                        j.status = JobStatus::Pending;
                    }
                }
                a.cancel = Some(cancel.clone());
                a.worker.send(Request::Print { groups, printer, cancel });
            });
        }
        Action::Export(preserve) => {
            let Some(path) = rfd::FileDialog::new()
                .set_title(t("dlg_export_pdf"))
                .add_filter("PDF", &["pdf"])
                .set_file_name(t("dlg_export_default_name"))
                .save_file()
            else {
                ui.set_status_text(t("status_export_cancelled").into());
                return;
            };
            if let Ok(dest) = path.canonicalize()
                && with_app(|a| {
                    a.jobs.iter().any(|j| {
                        j.path.canonicalize().ok().as_ref() == Some(&dest)
                            || j.pdf.as_ref().and_then(|p| p.canonicalize().ok()).as_ref() == Some(&dest)
                    })
                })
            {
                ui.set_status_text(t("status_cannot_overwrite_source").into());
                return;
            }
            ui.set_exporting(true);
            ui.set_status_text(tf("status_exporting", &[("count", &count.to_string())]).into());
            with_app(|a| a.worker.send(Request::Export { groups, path, printer, preserve }));
        }
    }
    with_app(|a| a.skipped = skipped);
    update_rows(ui);
}

pub(super) fn cancel(ui: &AppWindow) {
    if ui.get_waiting() {
        with_app(|a| a.waiting = None);
        ui.set_waiting(false);
        ui.set_status_text(t("status_cancel_wait").into());
    } else {
        with_app(|a| {
            if let Some(c) = &a.cancel {
                c.store(true, Ordering::Relaxed)
            }
        });
        ui.set_status_text(t("status_cancelling_print").into());
    }
}

pub(super) fn retry(ui: &AppWindow) {
    with_app(|a| {
        let ids = a.jobs.iter().filter(|j| j.error.is_some()).map(|j| j.id).collect();
        for j in &mut a.jobs {
            j.selected = j.error.is_some() || matches!(j.status, JobStatus::Failed(_));
        }
        recheck(a, &ids, true);
        a.current = a.jobs.iter().position(|j| j.selected);
        a.anchor = a.current;
        a.sheet = 0;
    });
    load_panel(ui);
    refresh(ui);
    ui.set_status_text(t("status_retry_selected").into());
}

#[cfg(test)]
mod tests {
    use super::super::group_tests::job;
    use super::*;
    #[test]
    fn selection_includes_all_group_members_and_counts_copies() {
        let mut jobs = [job(1, Some(1), false), job(2, Some(1), true), job(3, None, false)];
        let b = plan(&jobs, true).unwrap();
        assert_eq!(b.groups[0].ids, [1, 2]);
        assert_eq!((b.pages, b.extra, b.sheets), (6, 1, 6));
        for j in &mut jobs {
            j.settings.duplex = Duplex::LongEdge;
        }
        assert_eq!(plan(&jobs, true).unwrap().sheets, 3);
    }
    #[test]
    fn failed_member_blocks_the_whole_group() {
        let mut jobs = [job(1, Some(1), false), job(2, Some(1), true), job(3, None, true)];
        jobs[0].error = Some("bad pdf".into());
        let b = plan(&jobs, true).unwrap();
        assert_eq!(b.skipped.len(), 2);
        assert_eq!(b.groups.len(), 1);
        assert_eq!(b.groups[0].ids, [3]);
        jobs[2].page_range = "8-".into();
        assert!(plan(&jobs, true).is_err());
    }
}
