use super::*;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    settings: PrintSettings,
    before_group: Option<PrintSettings>,
    group: Option<u32>,
    page_range: String,
    #[serde(default)]
    columns: u8,
    #[serde(default)]
    cuts: crate::columns::Cuts,
    selected: bool,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Snapshot {
    entries: Vec<Entry>,
    current: Option<usize>,
    sort: SortKey,
    desc: bool,
}
fn capture(a: &App) -> Snapshot {
    Snapshot {
        current: a.current,
        sort: a.config.sort,
        desc: a.config.sort_desc,
        entries: a
            .jobs
            .iter()
            .map(|j| Entry {
                path: j.path.clone(),
                settings: j.settings,
                before_group: j.before_group,
                group: j.group,
                page_range: j.page_range.clone(),
                columns: j.columns,
                cuts: j.cuts.clone(),
                selected: j.selected,
            })
            .collect(),
    }
}
pub(super) fn remember(a: &mut App) {
    if a.history.len() >= 10 {
        a.history.remove(0);
    }
    a.history.push(capture(a));
}

fn inspect(a: &App, j: &Job) {
    if j.kind == FileKind::Office {
        a.office.submit(j.id, j.path.clone());
    } else {
        a.worker.send(Request::Inspect { id: j.id, path: j.path.clone(), kind: j.kind });
    }
}

pub(super) fn recheck(a: &mut App, ids: &HashSet<u64>, force: bool) -> bool {
    let mut changed = false;
    for i in 0..a.jobs.len() {
        let j = &mut a.jobs[i];
        if !ids.contains(&j.id) {
            continue;
        }
        let version = crate::worker::stamp(&j.path).ok();
        if !force
            && (version == Some((j.size, j.modified)) && j.pdf.as_ref().is_none_or(|p| p.exists() || j.error.is_some())
                || version.is_none() && j.error.is_some())
        {
            continue;
        }
        changed = true;
        j.id = a.next_id;
        a.next_id += 1;
        if force && let Some(pdf) = &j.pdf {
            office::invalidate(&j.path, pdf);
        }
        j.pdf = None;
        j.pages = None;
        j.status = JobStatus::Pending;
        j.error = None;
        if let Some((size, modified)) = version {
            j.size = size;
            j.modified = modified;
            inspect(a, &a.jobs[i]);
        } else {
            j.error = Some(t("err_source_unreadable").into());
            j.modified = std::time::UNIX_EPOCH;
            j.size = 0;
        }
    }
    if changed {
        a.image_previews = ImagePreviews::default();
        a.sheet = 0;
    }
    changed
}

fn restore(ui: &AppWindow, s: Snapshot) {
    with_app(|a| {
        a.config.sort = s.sort;
        a.config.sort_desc = s.desc;
        a.config.save();
        ui.set_sort_index(s.sort.index());
        ui.set_sort_desc(s.desc);
        a.jobs.clear();
        a.image_previews = ImagePreviews::default();
        a.worker.send(Request::Retain(vec![]));
        for e in s.entries {
            let Some(kind) = FileKind::from_path(&e.path) else { continue };
            let (size, modified) = crate::worker::stamp(&e.path).unwrap_or((0, std::time::UNIX_EPOCH));
            let mut settings = e.settings;
            settings.copies = settings.copies.clamp(1, 999);
            let j = Job {
                id: a.next_id,
                path: e.path,
                settings,
                kind,
                modified,
                size,
                pdf: None,
                pages: None,
                error: None,
                group: e.group,
                before_group: e.before_group,
                page_range: e.page_range,
                cuts: e.cuts,
                columns: if kind != FileKind::Text { e.columns.clamp(1, 4) } else { 1 },
                selected: e.selected,
                status: JobStatus::Pending,
            };
            a.next_id += 1;
            a.next_group = a.next_group.max(j.group.unwrap_or(0).saturating_add(1));
            inspect(a, &j);
            a.jobs.push(j);
        }
        cleanup_groups(&mut a.jobs);
        compact_groups(&mut a.jobs);
        a.current = s.current.filter(|i| *i < a.jobs.len()).or_else(|| a.jobs.iter().position(|j| j.selected));
        a.anchor = a.current;
        a.sheet = 0;
    });
    load_panel(ui);
    refresh(ui);
    ui.set_status_text(t("status_queue_restored").into());
}

fn duplicate(ui: &AppWindow) {
    with_app(|a| {
        let mut copies: Vec<_> = output_jobs(&a.jobs, true).into_iter().cloned().collect();
        if copies.is_empty() {
            return;
        }
        remember(a);
        let mut groups = HashMap::new();
        for j in &mut a.jobs {
            j.selected = false;
        }
        a.current = Some(a.jobs.len());
        a.anchor = a.current;
        a.sheet = 0;
        for j in &mut copies {
            j.selected = true;
            j.id = a.next_id;
            a.next_id += 1;
            j.status = JobStatus::Pending;
            if let Some(g) = j.group {
                j.group = Some(*groups.entry(g).or_insert_with(|| {
                    let n = a.next_group;
                    a.next_group += 1;
                    n
                }));
            }
            if j.pages.is_none() {
                j.error = None;
                inspect(a, j);
            }
        }
        a.jobs.extend(copies);
        apply_sort(a);
    });
    load_panel(ui);
    refresh(ui);
    ui.set_status_text(t("status_duplicated").into());
}

pub(super) fn location() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "CCBatchPrint").map(|d| d.data_local_dir().join("workspace"))
}
pub(super) fn save() -> Result<()> {
    let Some(mut s) = with_app(|a| if a.jobs.is_empty() && !a.claimed { None } else { Some(capture(a)) }) else { return Ok(()) };
    let dir = location().context(t("err_queue_dir"))?;
    std::fs::create_dir_all(&dir)?;
    let previous = read();
    let mut files = HashMap::new();
    let mut dirs = vec![];
    for e in &mut s.entries {
        if crate::transfer::is_attachment(&e.path) {
            if !files.contains_key(&e.path) {
                let sub = tempfile::Builder::new().prefix("attachment-").tempdir_in(&dir)?;
                let path = sub.path().join(e.path.file_name().context(t("err_attachment_name"))?);
                std::fs::copy(&e.path, &path)?;
                files.insert(e.path.clone(), path);
                dirs.push(sub);
            }
            e.path = files[&e.path].clone();
        }
    }
    let mut file = tempfile::NamedTempFile::new_in(&dir)?;
    serde_json::to_writer(file.as_file_mut(), &s)?;
    file.as_file().sync_all()?;
    file.persist(dir.join("queue.json"))?;
    for d in dirs {
        let _ = d.keep();
    }
    // 只清理旧快照实际引用的缓存附件，保留目录中的其他文件。
    if let Some(previous) = previous {
        for entry in previous.entries {
            if let Some(sub) = entry.path.parent()
                && sub.parent() == Some(dir.as_path())
                && sub.file_name().is_some_and(|n| n.to_string_lossy().starts_with("attachment-"))
                && !s.entries.iter().any(|e| e.path == entry.path)
                && sub.symlink_metadata().is_ok_and(|m| m.is_dir() && !m.is_symlink())
            {
                let _ = std::fs::remove_file(entry.path.as_path());
                let _ = std::fs::remove_dir(sub);
            }
        }
    }
    Ok(())
}
fn read() -> Option<Snapshot> {
    let s: Snapshot = serde_json::from_slice(&std::fs::read(location()?.join("queue.json")).ok()?).ok()?;
    (!s.entries.is_empty()).then_some(s)
}
pub(super) fn wire(ui: &AppWindow, live: bool) {
    let w = ui.as_weak();
    ui.on_duplicate(move || duplicate(&w.unwrap()));
    let w = ui.as_weak();
    ui.on_undo(move || {
        if let Some(s) = with_app(|a| a.history.pop()) {
            restore(&w.unwrap(), s)
        }
    });
    let w = ui.as_weak();
    ui.on_restore(move || {
        if let Some(s) = read() {
            let ui = w.unwrap();
            with_app(|a| {
                remember(a);
                a.claimed = true;
            });
            ui.set_can_restore(false);
            restore(&ui, s);
        }
    });
    if live && read().is_some() {
        ui.set_can_restore(true);
        if std::env::var_os("CCBP_RESTORE").is_some() {
            ui.invoke_restore();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn image_columns_persist_and_old_entries_use_whole_image() {
        let entry = Entry {
            path: "scan.png".into(),
            settings: PrintSettings::default(),
            before_group: None,
            group: None,
            page_range: "1,3".into(),
            columns: 3,
            cuts: crate::columns::Cuts::from([(1, vec![3100, 6900])]),
            selected: true,
        };
        let mut saved = serde_json::to_value(&entry).unwrap();
        assert_eq!(serde_json::from_value::<Entry>(saved.clone()).unwrap().columns, 3);
        assert_eq!(serde_json::from_value::<Entry>(saved.clone()).unwrap().cuts, entry.cuts);
        saved.as_object_mut().unwrap().remove("cuts");
        saved.as_object_mut().unwrap().remove("columns");
        assert_eq!(serde_json::from_value::<Entry>(saved).unwrap().columns.clamp(1, 4), 1);
    }

    #[test]
    fn queue_roundtrip_preserves_original_and_group_settings() {
        let s = Snapshot {
            entries: vec![Entry {
                path: "文档.pdf".into(),
                settings: PrintSettings { nup: Nup::Four, ..Default::default() },
                before_group: Some(PrintSettings::default()),
                group: Some(8),
                page_range: "奇数页".into(),
                columns: 1,
                cuts: Default::default(),
                selected: true,
            }],
            current: Some(0),
            sort: SortKey::Manual,
            desc: false,
        };
        let saved: Snapshot = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let entry = &saved.entries[0];
        assert_eq!(entry.before_group.unwrap().nup, Nup::One);
        assert_eq!(entry.settings.nup, Nup::Four);
        assert_eq!(entry.page_range, "奇数页");
        assert_eq!(entry.group, Some(8));
        assert!(entry.selected);
    }
}
