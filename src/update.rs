//! Stable GitHub releases. Only download assets matching our own release naming scheme.
use crate::app::AppWindow;
use anyhow::{Context, Result, bail, ensure};
use semver::Version;
use serde::Deserialize;
use slint::ComponentHandle;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;
use std::{os::windows::process::CommandExt, path::PathBuf, process::Command};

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
const DOWNLOAD: &str = r#"
Invoke-WebRequest -UseBasicParsing -Uri $env:CC_URL -OutFile $env:CC_FILE -TimeoutSec 300
if ((Get-FileHash -LiteralPath $env:CC_FILE -Algorithm SHA256).Hash -ne $env:CC_HASH) { throw 'SHA-256 mismatch' }
"#;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    digest: Option<String>,
    size: u64,
}

#[derive(Clone)]
struct Update {
    version: Version,
    name: String,
    hash: String,
    size: u64,
    installed: bool,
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
    let hash = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .context(crate::i18n::t("upd_missing_sha256"))?
        .to_owned();
    Ok(Some(Update { version, name, hash, size: asset.size, installed }))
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

fn download(update: &Update, cancel: &AtomicBool, weak: &slint::Weak<AppWindow>) -> Result<Package> {
    let dir = tempfile::Builder::new().prefix("CCBatchPrint-update-").tempdir()?;
    let file = dir.path().join(&update.name);
    let url = format!("https://github.com/CGodX/CCBatchPrint/releases/download/v{}/{}", update.version, update.name);
    let mut child = powershell(DOWNLOAD).env("CC_URL", url).env("CC_HASH", &update.hash).env("CC_FILE", &file).spawn()?;
    let mut last = 0;
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("{}", crate::i18n::t("upd_cancelled"));
        }
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "{}", crate::i18n::t("upd_verify_failed"));
            break;
        }
        if let Ok(meta) = file.metadata()
            && update.size > 0
        {
            let percent = (meta.len().saturating_mul(100) / update.size).min(100);
            if percent != last {
                last = percent;
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    ui.set_download_progress(percent as f32 / 100.);
                    ui.set_update_message(if percent == 100 {
                        crate::i18n::t("upd_verifying").into()
                    } else {
                        crate::i18n::tf("upd_downloading_pct", &[("percent", &percent.to_string())]).into()
                    });
                });
            }
        }
        std::thread::sleep(Duration::from_millis(180));
    }
    Ok(Package { version: update.version.to_string(), dir, file, installed: update.installed })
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
                    @{{name='CCBatchPrint-0.10.0-win-x64.zip'; digest=('sha256:' + ('a' * 64))}}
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
            assert_eq!(u.name.ends_with("-setup.exe"), installed);
        }
        for version in ["0.10.0", "1.0.0"] {
            assert!(select(release(), version, true).unwrap().is_none());
        }
        let mut pre = release();
        pre.prerelease = true;
        assert!(select(pre, "0.9.0", false).unwrap().is_none());
    }

    #[test]
    fn refuses_missing_asset_or_invalid_digest() {
        let mut r = release();
        r.assets.clear();
        assert!(select(r, "0.1.0", true).is_err());
        let mut r = release();
        r.assets[0].digest = Some("sha256:123".into());
        assert!(select(r, "0.1.0", false).is_err());
    }
}
