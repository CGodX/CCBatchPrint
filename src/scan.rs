//! 文件 / 文件夹扫描：把用户给的路径展开为可打印文件列表。

use crate::model::FileKind;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

fn is_junk(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.starts_with("~$") || n.starts_with('.') || n.eq_ignore_ascii_case("thumbs.db"))
        .unwrap_or(false)
}

fn natural_cmp(a: &Path, b: &Path) -> std::cmp::Ordering {
    let a = a.to_string_lossy().to_lowercase();
    let b = b.to_string_lossy().to_lowercase();
    natord::compare(&a, &b)
}

/// 展开路径：文件直接加入（若支持）；文件夹按 `recursive` 决定是否进入子目录。
/// 结果按“自然排序”（1, 2, 10）排列，文件夹内部顺序稳定。
pub fn expand(paths: &[PathBuf], recursive: bool) -> Vec<(PathBuf, FileKind)> {
    let mut out = Vec::new();
    for p in paths {
        if p.is_file() {
            if let Some(k) = FileKind::from_path(p) {
                out.push((p.clone(), k));
            }
        } else if p.is_dir() {
            let mut found: Vec<(PathBuf, FileKind)> = WalkDir::new(p)
                .max_depth(if recursive { usize::MAX } else { 1 })
                .into_iter()
                .filter_entry(|e| e.depth() == 0 || !is_junk(e.path()))
                .filter_map(|e| e.ok())
                .filter(|e| e.file_type().is_file())
                .filter_map(|e| {
                    let k = FileKind::from_path(e.path())?;
                    Some((e.into_path(), k))
                })
                .collect();
            found.sort_by(|a, b| natural_cmp(&a.0, &b.0));
            out.extend(found);
        }
    }
    out
}
