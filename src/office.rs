//! Office 文档转 PDF。
//!
//! 引擎优先级：Microsoft Office（COM）> WPS（COM）> LibreOffice（命令行）。
//! COM 通过 PowerShell 脚本批量调用（一个应用实例处理一批文件）；
//! 转换结果缓存在本地（按 路径+大小+修改时间 计算键），文件不变不重复转换。
//! 本机三者都没有时，只告知需要 Office 类软件，不推荐具体产品。

#[cfg(not(windows))]
use anyhow::anyhow;
use anyhow::{Result, bail};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum App {
    Word,
    Excel,
    PowerPoint,
}

pub fn app_for_ext(ext: &str) -> Option<App> {
    match ext {
        "doc" | "docx" | "docm" | "rtf" | "odt" | "wps" | "wpt" => Some(App::Word),
        "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "et" => Some(App::Excel),
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" | "dps" => Some(App::PowerPoint),
        _ => None,
    }
}

fn app_of(p: &Path) -> Option<App> {
    app_for_ext(&p.extension()?.to_str()?.to_ascii_lowercase())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Engine {
    MsOffice,
    Wps,
    LibreOffice(PathBuf),
}

/// 检测某类文档可用的引擎（按优先级）
fn engines_for(app: App) -> Vec<Engine> {
    let mut v = Vec::new();
    #[cfg(windows)]
    {
        let has_progid = |id: &str| winreg::RegKey::predef(winreg::enums::HKEY_CLASSES_ROOT).open_subkey(format!("{id}\\CLSID")).is_ok();
        let (ms, wps) = match app {
            App::Word => ("Word.Application", "KWps.Application"),
            App::Excel => ("Excel.Application", "KET.Application"),
            App::PowerPoint => ("PowerPoint.Application", "KWPP.Application"),
        };
        if has_progid(ms) {
            v.push(Engine::MsOffice);
        }
        if has_progid(wps) {
            v.push(Engine::Wps);
        }
    }
    let _ = app;
    if let Some(p) = find_soffice() {
        v.push(Engine::LibreOffice(p));
    }
    v
}

fn find_soffice() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    for base in [std::env::var_os("ProgramFiles"), std::env::var_os("ProgramFiles(x86)")].into_iter().flatten() {
        candidates.push(PathBuf::from(base).join("LibreOffice\\program\\soffice.exe"));
    }
    #[cfg(target_os = "macos")]
    candidates.push(PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice"));
    #[cfg(all(unix, not(target_os = "macos")))]
    for p in ["/usr/bin/soffice", "/usr/bin/libreoffice", "/usr/local/bin/soffice", "/opt/libreoffice/program/soffice", "/snap/bin/libreoffice"] {
        candidates.push(PathBuf::from(p));
    }
    if let Some(found) = candidates.into_iter().find(|p| p.exists()) {
        return Some(found);
    }
    // PATH 中查找
    let exe = if cfg!(windows) { "soffice.exe" } else { "soffice" };
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(exe)).find(|p| p.exists()))
}

fn cache_dir() -> PathBuf {
    directories::ProjectDirs::from("", "", "CCBatchPrint")
        .map(|d| d.cache_dir().join("office"))
        .unwrap_or_else(|| std::env::temp_dir().join("CCBatchPrint-office"))
}

/// 稳定的缓存键（FNV-1a）
fn cache_path(src: &Path) -> PathBuf {
    let meta = std::fs::metadata(src).ok();
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key = format!("{}|{}|{}", src.display(), meta.map(|m| m.len()).unwrap_or(0), mtime);
    let mut h: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let stem: String = src.file_stem().map(|s| s.to_string_lossy().chars().take(40).collect()).unwrap_or_default();
    cache_dir().join(format!("{stem}-{h:016x}.pdf"))
}

pub fn invalidate(src:&Path,cached:&Path){
    if cached==cache_path(src) {let _=std::fs::remove_file(cached);}
}

pub struct Done {
    pub id: u64,
    pub result: Result<PathBuf, String>,
}

#[derive(Clone)]
pub struct Converter {
    tx: Sender<(u64, PathBuf)>,
}

impl Converter {
    pub fn spawn(on_done: impl Fn(Done) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        std::thread::Builder::new().name("office".into()).spawn(move || run(rx, on_done)).expect("spawn office");
        Self { tx }
    }

    pub fn submit(&self, id: u64, path: PathBuf) {
        let _ = self.tx.send((id, path));
    }
}

fn run(rx: Receiver<(u64, PathBuf)>, on_done: impl Fn(Done)) {
    let _ = std::fs::create_dir_all(cache_dir());

    while let Ok(first) = rx.recv() {
        // 稍等片刻收集同一批（右键多选时文件陆续到达）
        std::thread::sleep(Duration::from_millis(300));
        let mut batch = vec![first];
        while let Ok(r) = rx.try_recv() {
            batch.push(r);
        }
        // 先处理缓存命中
        let mut pending: HashMap<App, Vec<(u64, PathBuf, PathBuf)>> = HashMap::new();
        for (id, src) in batch {
            let dst = cache_path(&src);
            if dst.exists() {
                on_done(Done { id, result: Ok(dst) });
                continue;
            }
            match app_of(&src) {
                Some(app) => pending.entry(app).or_default().push((id, src, dst)),
                None => on_done(Done { id, result: Err(crate::i18n::t("err_office_unsupported").into()) }),
            }
        }
        for (app, items) in pending {
            let engines = engines_for(app);
            if engines.is_empty() {
                for (id, _, _) in items {
                    on_done(Done { id, result: Err(crate::i18n::t("err_office_no_engine").into()) });
                }
                continue;
            }
            // 依次尝试各引擎，失败的文件交给下一个引擎
            let mut remaining = items;
            let mut last_err: HashMap<u64, String> = HashMap::new();
            for engine in &engines {
                if remaining.is_empty() {
                    break;
                }
                let results = convert_batch(engine, app, &remaining);
                let mut next = Vec::new();
                for (item, r) in remaining.into_iter().zip(results) {
                    match r {
                        Ok(()) if item.2.exists() => on_done(Done { id: item.0, result: Ok(item.2.clone()) }),
                        Ok(()) => {
                            last_err.insert(item.0, crate::i18n::t("err_office_no_pdf").into());
                            next.push(item);
                        }
                        Err(e) => {
                            last_err.insert(item.0, e);
                            next.push(item);
                        }
                    }
                }
                remaining = next;
            }
            for (id, _, _) in remaining {
                let e = last_err.remove(&id).unwrap_or_else(|| crate::i18n::t("err_office_convert_fail").into());
                on_done(Done { id, result: Err(crate::i18n::tf("err_office_convert_fail_detail", &[("err", &e)])) });
            }
        }
    }
}

fn convert_batch(engine: &Engine, app: App, items: &[(u64, PathBuf, PathBuf)]) -> Vec<Result<(), String>> {
    let r = match engine {
        Engine::LibreOffice(soffice) => return items.iter().map(|(_, s, d)| libreoffice(soffice, s, d).map_err(|e| e.to_string())).collect(),
        #[cfg(windows)]
        Engine::MsOffice | Engine::Wps => com_batch(engine == &Engine::Wps, app, items),
        #[cfg(not(windows))]
        _ => Err(anyhow!("仅 Windows 支持")),
    };
    let _ = app;
    match r {
        Ok(v) => v,
        Err(e) => items.iter().map(|_| Err(e.to_string())).collect(),
    }
}

/// LibreOffice：独立用户配置目录，避免与正在运行的 LibreOffice 冲突
fn libreoffice(soffice: &Path, src: &Path, dst: &Path) -> Result<()> {
    let outdir = cache_dir().join("lo-out");
    let profile = cache_dir().join("lo-profile");
    std::fs::create_dir_all(&outdir)?;
    let profile_url = format!("file:///{}", profile.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
    let mut cmd = std::process::Command::new(soffice);
    cmd.arg(format!("-env:UserInstallation={profile_url}"))
        .args(["--headless", "--norestore", "--convert-to", "pdf", "--outdir"])
        .arg(&outdir)
        .arg(src);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = run_with_timeout(cmd, Duration::from_secs(180))?;
    let produced = outdir.join(format!("{}.pdf", src.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default()));
    if !produced.exists() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        bail!("{}", crate::i18n::tf("err_office_lo_no_pdf", &[("err", stderr.trim())]));
    }
    std::fs::rename(&produced, dst).or_else(|_| std::fs::copy(&produced, dst).map(|_| ()))?;
    let _ = std::fs::remove_file(&produced);
    Ok(())
}

fn run_with_timeout(mut cmd: std::process::Command, timeout: Duration) -> Result<std::process::Output> {
    use std::process::Stdio;
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let start = std::time::Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        if start.elapsed() > timeout {
            let _ = child.kill();
            bail!("{}", crate::i18n::t("err_office_timeout"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// 通过 PowerShell 调用 Office / WPS 的 COM 接口批量导出 PDF
#[cfg(windows)]
fn com_batch(wps: bool, app: App, items: &[(u64, PathBuf, PathBuf)]) -> Result<Vec<Result<(), String>>> {
    let (progid, open_export) = match (app, wps) {
        (App::Word, false) => ("Word.Application", WORD),
        (App::Word, true) => ("KWps.Application", WORD),
        (App::Excel, false) => ("Excel.Application", EXCEL),
        (App::Excel, true) => ("KET.Application", EXCEL),
        (App::PowerPoint, false) => ("PowerPoint.Application", PPT),
        (App::PowerPoint, true) => ("KWPP.Application", PPT),
    };
    let list = cache_dir().join(format!("batch-{}.txt", std::process::id()));
    let content: String = items.iter().map(|(_, s, d)| format!("{}|{}\n", s.display(), d.display())).collect();
    std::fs::write(&list, content)?;
    let com_start_err = crate::i18n::tf("err_office_com_start", &[("progid", progid)]).replace('"', "`\"");
    let script = format!(
        r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$items = Get-Content -LiteralPath '{list}' -Encoding UTF8 | Where-Object {{ $_ }}
try {{ $app = New-Object -ComObject '{progid}' }} catch {{ foreach ($l in $items) {{ "ERR|{com_start_err}" }}; exit }}
try {{ $app.Visible = $false }} catch {{}}
try {{ $app.DisplayAlerts = 0 }} catch {{}}
foreach ($line in $items) {{
  $p = $line.Split('|'); $src = $p[0]; $dst = $p[1]
  try {{
{open_export}
    "OK|"
  }} catch {{ "ERR|" + $_.Exception.Message.Replace("`r",' ').Replace("`n",' ') }}
}}
try {{ $app.Quit() }} catch {{}}
[void][Runtime.InteropServices.Marshal]::ReleaseComObject($app)
"#,
        list = list.display().to_string().replace('\'', "''"),
    );
    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script]);
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let timeout = Duration::from_secs(60 + 90 * items.len() as u64);
    let out = run_with_timeout(cmd, timeout);
    let _ = std::fs::remove_file(&list);
    let out = out?;
    let text = String::from_utf8_lossy(&out.stdout);
    let mut results: Vec<Result<(), String>> = text
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.starts_with("OK|") {
                Some(Ok(()))
            } else {
                l.strip_prefix("ERR|").map(|e| Err(e.to_string()))
            }
        })
        .collect();
    if results.len() != items.len() {
        let err = String::from_utf8_lossy(&out.stderr)
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or(crate::i18n::t("err_office_process_exit"))
            .to_string();
        results.resize(items.len(), Err(err));
    }
    Ok(results)
}

/// Word / WPS 文字：只读打开；传入错误密码使加密文档直接失败而不是弹窗
#[cfg(windows)]
const WORD: &str = r#"    $doc = $app.Documents.Open($src, $false, $true, $false, 'ccbp#nopass')
    try { $doc.ExportAsFixedFormat($dst, 17) } catch { $doc.SaveAs2($dst, 17) }
    $doc.Close(0)"#;

/// Excel / WPS 表格：按工作簿自身的打印区域与缩放导出
#[cfg(windows)]
const EXCEL: &str = r#"    $wb = $app.Workbooks.Open($src, 0, $true, 5, 'ccbp#nopass')
    $wb.ExportAsFixedFormat(0, $dst)
    $wb.Close($false)"#;

/// PowerPoint / WPS 演示
#[cfg(windows)]
const PPT: &str = r#"    $pres = $app.Presentations.Open($src, -1, 0, 0)
    try { $pres.SaveAs($dst, 32) } catch { $pres.ExportAsFixedFormat($dst, 2) }
    $pres.Close()"#;
