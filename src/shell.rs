//! 资源管理器集成（全部为当前用户级别）：
//!
//! - **Win11 一级右键菜单**：注册稀疏包 `CCBatchPrint.ShellExtension.msix`，
//!   由 `ccbatchprint_shell.dll`（IExplorerCommand）提供菜单项，一次拿到全部选中项
//! - **经典右键菜单**（Win10 / Win11「显示更多选项」）：注册表 verb
//! - **「发送到」**：一次把所有选中项交给同一个进程

use crate::i18n::{self, Lang, t, tf};
use crate::model::FileKind;
use anyhow::{Result, anyhow, bail};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use winreg::RegKey;
use winreg::enums::HKEY_CURRENT_USER;

const VERB: &str = "CCBatchPrint";
const PACKAGE_NAME: &str = "CCBatchPrint.ShellExtension";
const PACKAGE_FILE: &str = "CCBatchPrint.ShellExtension.msix";
const SHELL_DLL: &str = "ccbatchprint_shell.dll";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn exe() -> Result<PathBuf> {
    Ok(std::env::current_exe()?)
}

fn classes() -> Result<RegKey> {
    Ok(RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags("Software\\Classes", winreg::enums::KEY_ALL_ACCESS)?)
}

fn verb_keys() -> Vec<(String, &'static str, &'static str)> {
    let title = t("shell_menu_title");
    let bg_title = t("shell_menu_folder_bg");
    let mut v: Vec<(String, &str, &str)> = FileKind::EXTENSIONS
        .iter()
        .map(|e| (format!("SystemFileAssociations\\.{e}\\shell\\{VERB}"), title, "%1"))
        .collect();
    v.push((format!("Directory\\shell\\{VERB}"), title, "%1"));
    v.push((format!("Directory\\Background\\shell\\{VERB}"), bg_title, "%V"));
    v
}

/// 安装结果说明（给界面显示）
pub struct InstallReport {
    pub modern_menu: Result<(), String>,
}

pub fn install() -> Result<InstallReport> {
    let exe = exe()?;
    let exe_s = exe.to_string_lossy().into_owned();
    write_classic_verbs(&exe_s)?;
    remove_all_sendto_links();
    create_sendto_link(&exe_s)?;

    let modern_menu = if is_windows_11() {
        install_package(&exe).map_err(|e| format!("{e:#}"))
    } else {
        Err(t("shell_win11_only").into())
    };
    Ok(InstallReport { modern_menu })
}

/// 切换语言后仅刷新经典右键菜单文案与「发送到」快捷方式（Win11 稀疏包 DLL 会动态读取语言）
pub fn refresh_labels() -> Result<()> {
    let exe = exe()?;
    let exe_s = exe.to_string_lossy().into_owned();
    write_classic_verbs(&exe_s)?;
    remove_all_sendto_links();
    create_sendto_link(&exe_s)?;
    Ok(())
}

fn write_classic_verbs(exe_s: &str) -> Result<()> {
    let root = classes()?;
    for (key, label, arg) in verb_keys() {
        let (k, _) = root.create_subkey(&key)?;
        k.set_value("MUIVerb", &label)?;
        k.set_value("Icon", &format!("\"{exe_s}\",0"))?;
        // 允许多选超过 15 个时仍显示菜单（每个文件一个进程，由单实例合并）
        k.set_value("MultiSelectModel", &"Player")?;
        let (cmd, _) = k.create_subkey("command")?;
        cmd.set_value("", &format!("\"{exe_s}\" \"{arg}\""))?;
    }
    Ok(())
}

pub fn uninstall() -> Result<()> {
    let root = classes()?;
    for (key, _, _) in verb_keys() {
        let _ = root.delete_subkey_all(&key);
    }
    remove_all_sendto_links();
    if is_windows_11() {
        let _ = powershell(&format!("Get-AppxPackage -Name '{PACKAGE_NAME}' | Remove-AppxPackage"));
    }
    Ok(())
}

pub fn is_installed() -> bool {
    classes().ok().and_then(|r| r.open_subkey(format!("Directory\\shell\\{VERB}")).ok()).is_some()
}

/// 是否为安装版且安装时勾选了「注册右键菜单」
pub fn should_auto_install_menu() -> bool {
    let Ok(k) = RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("Software\\CCBatchPrint") else {
        return false;
    };
    let dir = k.get_value::<String, _>("InstallDir").ok().map(PathBuf::from);
    let auto = k.get_value::<u32, _>("AutoContextMenu").unwrap_or(1) != 0;
    let here = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf));
    match (dir, here) {
        (Some(a), Some(b)) => auto && a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy()),
        _ => false,
    }
}

// ───────────────────────── Win11 稀疏包 ─────────────────────────

fn is_windows_11() -> bool {
    RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion")
        .and_then(|k| k.get_value::<String, _>("CurrentBuildNumber"))
        .ok()
        .and_then(|b| b.parse::<u32>().ok())
        .is_some_and(|b| b >= 22000)
}

/// msix 放在 exe 同目录；开发时也查找上级目录（target/）
fn find_package(dir: &Path) -> Option<PathBuf> {
    [dir.join(PACKAGE_FILE), dir.parent()?.join(PACKAGE_FILE)].into_iter().find(|p| p.exists())
}

fn ps_quote(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "''"))
}

fn powershell(script: &str) -> Result<String> {
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command"])
        .arg(format!("$ErrorActionPreference='Stop'; [Console]::OutputEncoding=[Text.Encoding]::UTF8; {script}"))
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_string();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        let err = text(&out.stderr);
        let first = err.lines().find(|l| !l.trim().is_empty()).unwrap_or(t("shell_unknown_err")).to_string();
        bail!("{first}")
    }
}

fn install_package(exe: &Path) -> Result<()> {
    let dir = exe.parent().ok_or_else(|| anyhow!("{}", t("shell_no_exe_dir")))?;
    if !dir.join(SHELL_DLL).exists() {
        bail!("{}", tf("shell_missing_file", &[("file", SHELL_DLL)]));
    }
    let msix = find_package(dir).ok_or_else(|| anyhow!("{}", tf("shell_missing_file", &[("file", PACKAGE_FILE)])))?;
    // 先移除旧注册（程序目录可能已移动），再以当前目录作为外部位置重新注册
    powershell(&format!(
        "Get-AppxPackage -Name '{PACKAGE_NAME}' | Remove-AppxPackage; \
         Add-AppxPackage -Path {} -ExternalLocation {} -AllowUnsigned",
        ps_quote(&msix),
        ps_quote(dir)
    ))?;
    Ok(())
}

// ───────────────────────── 发送到 ─────────────────────────

fn sendto_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(appdata).join("Microsoft\\Windows\\SendTo"))
}

fn sendto_path() -> Option<PathBuf> {
    Some(sendto_dir()?.join(t("shell_sendto_name")))
}

fn remove_all_sendto_links() {
    let Some(dir) = sendto_dir() else { return };
    for lang in Lang::ALL {
        let _ = std::fs::remove_file(dir.join(i18n::t_for(*lang, "shell_sendto_name")));
    }
}

/// 在独立线程里初始化 COM 并创建 .lnk（避免与 UI 线程的 COM 模式冲突）
fn create_sendto_link(exe: &str) -> Result<()> {
    let lnk = sendto_path().ok_or_else(|| anyhow!("{}", t("shell_no_sendto")))?;
    let exe = exe.to_string();
    let desc = t("shell_menu_title").to_string();
    std::thread::spawn(move || -> Result<()> {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        use windows::core::{HSTRING, Interface};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_str()))?;
            link.SetDescription(&HSTRING::from(desc.as_str()))?;
            link.SetIconLocation(&HSTRING::from(exe.as_str()), 0)?;
            let pf: IPersistFile = link.cast()?;
            pf.Save(&HSTRING::from(lnk.to_string_lossy().as_ref()), true)?;
            CoUninitialize();
        }
        Ok(())
    })
    .join()
    .map_err(|_| anyhow!("{}", t("shell_shortcut_panic")))?
}
