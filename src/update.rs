//! Stable GitHub releases. Only download assets matching our own release naming scheme.
use crate::app::AppWindow;
use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use serde::Deserialize;
use slint::ComponentHandle;
use std::path::{Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};
use std::{fs, os::windows::process::CommandExt, process::Command};

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const CHECK: &str = r#"
$r = Invoke-RestMethod -Uri 'https://api.github.com/repos/CGodX/CCBatchPrint/releases/latest' -TimeoutSec 20 -UserAgent 'CCBatchPrint'
@{
    tag_name = $r.tag_name
    draft = $r.draft
    prerelease = $r.prerelease
    assets = @($r.assets | ForEach-Object { @{name=$_.name; digest=$_.digest; size=[long]$_.size} })
} | ConvertTo-Json -Compress -Depth 4
"#;
const DOWNLOAD: &str = include_str!("download-update.ps1");
const APPLY: &str = concat!(
    include_str!("update/delta.ps1"),
    "\nExpand-UpdateDelta $env:CC_ROOT $env:CC_WORK $env:CC_PATCH $env:CC_FROM $env:CC_PACKAGE $env:CC_HASH $env:CC_FILE"
);

#[derive(Deserialize, Clone)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize, Clone)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
}

#[derive(Clone)]
struct Payload {
    name: String,
    hash: String,
    size: u64,
}

#[derive(Clone)]
struct Update {
    version: Version,
    full: Payload,
    patch: Option<Payload>,
    installed: bool,
}

fn payload(asset: &Asset) -> Option<Payload> {
    let hash = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    if !(1..=512 * 1024 * 1024).contains(&asset.size) || hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(Payload { name: asset.name.clone(), hash: hash.to_ascii_lowercase(), size: asset.size })
}

fn select(release: Release, current: &str, installed: bool) -> Result<Option<Update>> {
    let version = Version::parse(release.tag_name.strip_prefix('v').context(crate::i18n::t("upd_invalid_tag"))?)?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || !version.build.is_empty()
        || version <= Version::parse(current)?
    {
        return Ok(None);
    }
    let suffix = if installed { "-setup.exe" } else { ".zip" };
    let name = format!("CCBatchPrint-{version}-win-x64{suffix}");
    let asset = release.assets.iter().find(|a| a.name == name).context(crate::i18n::t("upd_missing_asset"))?;
    let full = payload(asset).context(crate::i18n::t("upd_missing_sha256"))?;
    // No patch chains. A missing, invalid or oversized delta never disables a full update.
    let patch_name = format!("{name}.from-{current}.delta");
    let patch = release.assets.iter().find(|a| a.name == patch_name).and_then(payload).filter(|p| p.size * 5 <= full.size * 3);
    Ok(Some(Update { version, full, patch, installed }))
}

fn powershell(script: &str) -> Command {
    let mut cmd = Command::new(
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    cmd.creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!("$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; [Net.ServicePointManager]::SecurityProtocol=[Net.SecurityProtocolType]::Tls12; {script}"));
    cmd
}

fn execute(cmd: &mut Command) -> Result<Vec<u8>> {
    let result = cmd.output()?;
    if !result.status.success() {
        bail!("{}", String::from_utf8_lossy(&result.stderr).lines().next().unwrap_or(crate::i18n::t("upd_ps_failed")));
    }
    Ok(result.stdout)
}

fn check() -> Result<Option<Update>> {
    let exe = std::env::current_exe()?;
    let installed = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(r"Software\CCBatchPrint")
        .and_then(|key| key.get_value::<String, _>("InstallDir"))
        .is_ok_and(|dir| exe.parent().is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(&dir)));
    let bytes = execute(&mut powershell(CHECK)).context(crate::i18n::t("upd_network_err"))?;
    select(serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes))?, CURRENT, installed)
}

struct Package {
    dir: tempfile::TempDir,
    version: String,
    file: PathBuf,
    installed: bool,
}

fn downloaded_bytes(cache: &Path, file: &Path) -> u64 {
    // Directory entries on Windows can show zero bytes until a writer closes.
    let length = |path: &Path| fs::File::open(path).and_then(|f| f.metadata()).map(|m| m.len());
    // Invoke-WebRequest uses an exclusive handle during the single-stream fallback.
    if let Ok(meta) = file.metadata() {
        return meta.len();
    }
    let Ok(entries) = fs::read_dir(cache) else { return 0 };
    entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|s| s == "part"))
        .map(|e| match e.metadata().map(|m| m.len()) {
            Ok(n) if n > 0 => n,
            _ => length(&e.path()).unwrap_or(0),
        })
        .sum()
}

fn wait_for(mut child: std::process::Child, cancel: &AtomicBool, mut progress: impl FnMut()) -> Result<()> {
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{}", crate::i18n::t("upd_cancelled"));
        }
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "{}", crate::i18n::t("upd_verify_failed"));
            return Ok(());
        }
        progress();
        std::thread::sleep(Duration::from_millis(180));
    }
}

fn transfer(
    version: &Version,
    asset: &Payload,
    dir: &Path,
    cancel: &AtomicBool,
    weak: &slint::Weak<AppWindow>,
) -> Result<PathBuf> {
    let file = dir.join(&asset.name);
    let url = format!("https://github.com/CGodX/CCBatchPrint/releases/download/v{version}/{}", asset.name);
    let label = if asset.name.ends_with(".delta") { "upd_delta_pct" } else { "upd_downloading_pct" };
    // Only reuse parts of this exact asset. Keep the executable in the private
    // temp directory so the existing installation and rollback paths stay intact.
    let cache = directories::ProjectDirs::from("", "", "CCBatchPrint")
        .map(|dirs| dirs.cache_dir().join("updates").join(&asset.hash))
        .filter(|path| fs::create_dir_all(path).is_ok())
        .unwrap_or_else(|| dir.join("parts"));
    let child = powershell(DOWNLOAD)
        .env("CC_URL", url)
        .env("CC_HASH", &asset.hash)
        .env("CC_SIZE", asset.size.to_string())
        .env("CC_CACHE", &cache)
        .env("CC_FILE", &file)
        .spawn()?;
    let mut previous = downloaded_bytes(&cache, &file);
    let mut tick = Instant::now();
    let mut last = 0;
    let mut speed = String::new();
    wait_for(child, cancel, || {
        let downloaded = downloaded_bytes(&cache, &file);
        let percent = (downloaded.saturating_mul(100) / asset.size).min(100);
        let elapsed = tick.elapsed().as_secs_f64();
        if elapsed >= 1.0 {
            let kb = downloaded.saturating_sub(previous) as f64 / 1024.0 / elapsed;
            speed = if kb >= 1024.0 { format!(" · {:.1} MiB/s", kb / 1024.0) } else { format!(" · {kb:.0} KiB/s") };
            previous = downloaded;
            tick = Instant::now();
        }
        if percent != last || elapsed >= 1.0 {
            last = percent;
            let speed = speed.clone();
            let _ = weak.upgrade_in_event_loop(move |ui| {
                ui.set_download_progress(percent as f32 / 100.);
                ui.set_update_message(if percent == 100 {
                    crate::i18n::t("upd_verifying").into()
                } else {
                    (crate::i18n::tf(label, &[("percent", &percent.to_string())]) + &speed).into()
                });
            });
        }
    })?;
    let _ = fs::remove_file(cache.join("download.lock"));
    let _ = fs::remove_dir(cache);
    Ok(file)
}

fn reconstruct(update: &Update, patch: &Payload, dir: &Path, cancel: &AtomicBool, weak: &slint::Weak<AppWindow>) -> Result<()> {
    let work = tempfile::tempdir_in(dir)?;
    let delta = transfer(&update.version, patch, work.path(), cancel, weak)?;
    let _ = weak.upgrade_in_event_loop(|ui| {
        ui.set_download_progress(1.);
        ui.set_update_message(crate::i18n::t("upd_rebuild").into());
    });
    let exe = std::env::current_exe()?;
    let output = work.path().join(&update.full.name);
    let child = powershell(APPLY)
        .env("CC_ROOT", exe.parent().context(crate::i18n::t("upd_no_dir"))?)
        .env("CC_WORK", work.path())
        .env("CC_PATCH", delta)
        .env("CC_FROM", CURRENT)
        .env("CC_PACKAGE", &update.full.name)
        .env("CC_HASH", &update.full.hash)
        .env("CC_FILE", &output)
        .spawn()?;
    wait_for(child, cancel, || {})?;
    fs::rename(output, dir.join(&update.full.name))?;
    Ok(())
}

fn download(update: &Update, cancel: &AtomicBool, weak: &slint::Weak<AppWindow>) -> Result<Package> {
    let dir = tempfile::Builder::new().prefix("CCBatchPrint-update-").tempdir()?;
    prepare(
        update,
        cancel,
        |patch| reconstruct(update, patch, dir.path(), cancel, weak),
        || {
            if update.patch.is_some() {
                let _ = weak.upgrade_in_event_loop(|ui| {
                    ui.set_download_progress(0.);
                    ui.set_update_message(crate::i18n::t("upd_fallback").into());
                });
            }
            transfer(&update.version, &update.full, dir.path(), cancel, weak).map(|_| ())
        },
    )?;
    let file = dir.path().join(&update.full.name);
    Ok(Package { version: update.version.to_string(), dir, file, installed: update.installed })
}

fn prepare(
    update: &Update,
    cancel: &AtomicBool,
    delta: impl FnOnce(&Payload) -> Result<()>,
    full: impl FnOnce() -> Result<()>,
) -> Result<()> {
    ensure!(!cancel.load(Ordering::Relaxed), "{}", crate::i18n::t("upd_cancelled"));
    if let Some(patch) = &update.patch {
        let result = delta(patch);
        ensure!(!cancel.load(Ordering::Relaxed), "{}", crate::i18n::t("upd_cancelled"));
        if result.is_ok() {
            return Ok(());
        }
    }
    full()
}

fn launch(pkg: Package) -> Result<()> {
    let exe = std::env::current_exe()?;
    let root = exe.parent().context(crate::i18n::t("upd_no_dir"))?;
    ensure!(pkg.installed || root.join("ccbatchprint.exe") == exe, "{}", crate::i18n::t("upd_portable_name"));
    crate::app::save_for_update().context(crate::i18n::t("upd_save_queue_failed"))?;
    let script = if pkg.installed { include_str!("installed-update.ps1") } else { include_str!("portable-update.ps1") };
    powershell(script)
        .env("CC_FILE", &pkg.file)
        .env("CC_ROOT", root)
        .env("CC_PID", std::process::id().to_string())
        .env("CC_VERSION", pkg.version)
        .env("CCBP_RESTORE", "1")
        .current_dir(std::env::temp_dir())
        .spawn()?;
    crate::app::upgrading();
    let _ = pkg.dir.keep();
    slint::quit_event_loop()?;
    Ok(())
}

thread_local! {
    static CANCEL: std::cell::RefCell<Option<Arc<AtomicBool>>> = const {std::cell::RefCell::new(None)};
    static PENDING: std::cell::RefCell<Option<Update>> = const { std::cell::RefCell::new(None) };
}

pub fn refresh_labels(ui: &AppWindow) {
    if !ui.get_updating() {
        PENDING.with_borrow(|p| {
            ui.set_update_label(
                p.as_ref()
                    .map(|u| crate::i18n::tf("upd_upgrade_to", &[("version", &u.version.to_string())]))
                    .unwrap_or_else(|| crate::i18n::t("btn_check_update").into())
                    .into(),
            );
        });
    }
}

fn ready(ui: &AppWindow, available: Option<Update>) {
    ui.set_updating(false);
    ui.set_update_available(available.is_some());
    ui.set_update_label(
        available
            .as_ref()
            .map(|u| crate::i18n::tf("upd_upgrade_to", &[("version", &u.version.to_string())]))
            .unwrap_or_else(|| crate::i18n::t("btn_check_update").into())
            .into(),
    );
    PENDING.set(available);
}

fn install(ui: &AppWindow, update: Update) {
    let body_key = if update.installed { "upd_dialog_body_installed" } else { "upd_dialog_body_portable" };
    let yes = rfd::MessageDialog::new()
        .set_title(crate::i18n::t("upd_dialog_title"))
        .set_description(crate::i18n::tf(body_key, &[("current", CURRENT), ("next", &update.version.to_string())]))
        .set_buttons(rfd::MessageButtons::YesNo)
        .show();
    if yes != rfd::MessageDialogResult::Yes {
        return;
    }
    ui.set_updating(true);
    let cancel = Arc::new(AtomicBool::new(false));
    CANCEL.set(Some(cancel.clone()));
    ui.set_downloading(true);
    ui.set_download_progress(0.);
    ui.set_update_label(crate::i18n::t("upd_downloading").into());
    ui.set_update_message(crate::i18n::t("upd_downloading_msg").into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = download(&update, &cancel, &weak);
        let _ = weak.upgrade_in_event_loop(move |ui| {
            CANCEL.set(None);
            ui.set_downloading(false);
            ready(&ui, Some(update));
            if cancel.load(Ordering::Relaxed) {
                ui.set_update_message(crate::i18n::t("upd_cancelled_msg").into());
                return;
            }
            if ui.get_printing() || ui.get_exporting() || ui.get_waiting() || ui.get_scanning() || crate::transfer::pending() {
                ui.set_update_message(crate::i18n::t("upd_busy_msg").into());
                return;
            }
            if let Err(e) = result.and_then(launch) {
                ui.set_update_message(crate::i18n::tf("upd_failed_msg", &[("err", &e.to_string())]).into());
                ui.set_update_open(true);
            }
        });
    });
}

fn last_check() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "CCBatchPrint").map(|d| d.data_local_dir().join(format!("checked-{CURRENT}")))
}
fn start_check(ui: &AppWindow) {
    ui.set_updating(true);
    ui.set_update_label(crate::i18n::t("upd_checking").into());
    ui.set_update_message(crate::i18n::t("upd_checking_msg").into());
    let weak = ui.as_weak();
    std::thread::spawn(move || {
        let result = check();
        let _ = weak.upgrade_in_event_loop(move |ui| match result {
            Ok(Some(update)) => {
                ui.set_update_message(crate::i18n::tf("upd_available_msg", &[("version", &update.version.to_string())]).into());
                ready(&ui, Some(update));
            }
            Ok(None) => {
                if let Some(path) = last_check() {
                    let _ = std::fs::create_dir_all(path.parent().unwrap());
                    let _ = std::fs::write(path, []);
                }
                ready(&ui, None);
                ui.set_update_message(crate::i18n::t("upd_up_to_date").into());
            }
            Err(e) => {
                ready(&ui, None);
                ui.set_update_message(crate::i18n::tf("upd_check_failed", &[("err", &e.to_string())]).into());
            }
        });
    });
}

pub fn attach(ui: &AppWindow) {
    ui.on_cancel_download(|| {
        CANCEL.with_borrow(|c| {
            if let Some(c) = c {
                c.store(true, Ordering::Relaxed)
            }
        })
    });
    let recent = last_check()
        .and_then(|p| p.metadata().ok()?.modified().ok()?.elapsed().ok())
        .is_some_and(|d| d < Duration::from_secs(86400));
    if !recent {
        start_check(ui);
    }
    let weak = ui.as_weak();
    ui.on_check_update(move || {
        let ui = weak.unwrap();
        if let Some(update) = PENDING.with_borrow(Clone::clone) {
            install(&ui, update);
        } else {
            start_check(&ui);
        }
    });
}

#[cfg(test)]
mod download_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn release() -> Release {
        Release {
            tag_name: "v0.10.0".into(),
            draft: false,
            prerelease: false,
            assets: [".zip", "-setup.exe"]
                .map(|suffix| Asset {
                    name: format!("CCBatchPrint-0.10.0-win-x64{suffix}"),
                    size: 1024,
                    digest: Some(format!("sha256:{}", "a".repeat(64))),
                })
                .into(),
        }
    }

    #[test]
    fn windows_powershell_preserves_asset_array() {
        // Windows PowerShell can wrap an array in a {value,Count} object.
        let script = format!(
            r#"
            function Invoke-RestMethod {{
                @{{tag_name='v0.10.0'; draft=$false; prerelease=$false; assets=@(
                    @{{name='CCBatchPrint-0.10.0-win-x64.zip'; size=1024; digest=('sha256:' + ('a' * 64))}}
                )}}
            }}
            {CHECK}"#
        );
        let bytes = execute(&mut powershell(&script)).unwrap();
        let release = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).unwrap();
        assert!(select(release, "0.9.0", false).unwrap().is_some());
    }

    #[test]
    fn stable_semver_and_package_type() {
        for installed in [false, true] {
            let u = select(release(), "0.9.0", installed).unwrap().unwrap();
            assert_eq!(u.full.name.ends_with("-setup.exe"), installed);
        }
        for version in ["0.10.0", "1.0.0"] {
            assert!(select(release(), version, true).unwrap().is_none());
        }
        let mut pre = release();
        pre.prerelease = true;
        assert!(select(pre, "0.9.0", false).unwrap().is_none());
    }

    #[test]
    fn direct_delta_requires_matching_version_kind_digest_and_ratio() {
        for installed in [true, false] {
            let mut r = release();
            let name = r.assets[installed as usize].name.clone();
            for from in ["0.5.2", "0.5.1", "0.4.0"] {
                r.assets.push(Asset {
                    name: format!("{name}.from-{from}.delta"),
                    digest: Some(format!("sha256:{}", "b".repeat(64))),
                    size: 600,
                });
            }
            let select_for = |current, installed| select(r.clone(), current, installed).unwrap().unwrap().patch;
            for from in ["0.5.2", "0.5.1", "0.4.0"] {
                assert_eq!(select_for(from, installed).unwrap().name, format!("{name}.from-{from}.delta"));
            }
            assert!(select_for("0.3.1", installed).is_none());
            assert!(select_for("0.5.1", !installed).is_none());
            r.assets[0].size = 1000;
            r.assets[1].size = 1000;
            r.assets[2].size = 601;
            r.assets[3].digest = None;
            assert!(select(r.clone(), "0.5.2", installed).unwrap().unwrap().patch.is_none());
            assert!(select(r.clone(), "0.5.1", installed).unwrap().unwrap().patch.is_none());
            assert!(select(r, "0.4.0", installed).unwrap().unwrap().patch.is_some());
        }
    }

    #[test]
    fn patch_error_uses_full_package_but_cancel_does_not() {
        let mut u = select(release(), "0.5.0", false).unwrap().unwrap();
        let cancel = AtomicBool::new(false);
        prepare(&u, &cancel, |_| panic!("missing patch"), || Ok(())).unwrap();
        u.patch = Some(u.full.clone());
        prepare(&u, &cancel, |_| Ok(()), || panic!("unnecessary full download")).unwrap();
        let called = std::cell::Cell::new(false);
        prepare(
            &u,
            &cancel,
            |_| bail!("invalid patch"),
            || {
                called.set(true);
                Ok(())
            },
        )
        .unwrap();
        assert!(called.get());
        assert!(
            prepare(
                &u,
                &cancel,
                |_| {
                    cancel.store(true, Ordering::Relaxed);
                    bail!("cancelled")
                },
                || panic!("cancelled")
            )
            .is_err()
        );
    }

    #[test]
    fn refuses_missing_asset_or_invalid_digest() {
        let mut r = release();
        r.assets.clear();
        assert!(select(r, "0.1.0", true).is_err());
        let mut r = release();
        r.assets[0].digest = Some("sha256:123".into());
        assert!(select(r, "0.1.0", false).is_err());
        for size in [0, u64::MAX] {
            let mut r = release();
            r.assets[0].size = size;
            assert!(select(r, "0.1.0", false).is_err());
        }
    }
}
