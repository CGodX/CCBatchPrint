//! CCBatchPrint 的 Windows 11 资源管理器右键菜单扩展。
//!
//! 实现 `IExplorerCommand`，通过稀疏包（sparse package）注册后会出现在 Win11 的一级右键菜单，
//! 并且一次拿到全部选中项（没有经典菜单的 15 个文件限制）。
//! 以 COM Surrogate（dllhost.exe）方式加载，不在 explorer.exe 进程内运行，崩溃不影响资源管理器。
//!
//! 点击后把选中的路径写入临时文件，启动同目录下的 `ccbatchprint.exe --list <临时文件>`。

#![allow(non_snake_case)]

use std::ffi::c_void;
use std::io::Write;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::GetUserDefaultLocaleName;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Shell::*;
use windows_core::*;

/// 与 AppxManifest.xml 中的 Clsid 保持一致
pub const CLSID_BATCH_PRINT: GUID = GUID::from_u128(0x6d3f2a8e_4b1c_4e7a_9c5d_2f8b1a7e3c41);

const EXE_NAME: &str = "ccbatchprint.exe";

/// 读取用户在 config.toml 中保存的语言偏好，若未设置则读取 Windows 系统语言，未知语言回退英文
fn localized_title() -> &'static str {
    let code = read_config_language().unwrap_or_else(system_locale_name);
    let s = code.trim().replace('_', "-").to_ascii_lowercase();
    if s == "zh-tw"
        || s == "zh-hk"
        || s == "zh-mo"
        || s.starts_with("zh-hant")
        || s.starts_with("zh-tw-")
        || s.starts_with("zh-hk-")
        || s.starts_with("zh-mo-")
    {
        return "使用 CCBatchPrint 批次列印";
    }
    if s == "zh" || s.starts_with("zh-") {
        return "用 CCBatchPrint 批量打印";
    }
    if s == "ja" || s.starts_with("ja-") {
        return "CCBatchPrint で一括印刷";
    }
    if s == "ko" || s.starts_with("ko-") {
        return "CCBatchPrint로 일괄 인쇄";
    }
    if s == "es" || s.starts_with("es-") {
        return "Imprimir por lotes con CCBatchPrint";
    }
    if s == "de" || s.starts_with("de-") {
        return "Mit CCBatchPrint stapeldrucken";
    }
    if s == "fr" || s.starts_with("fr-") {
        return "Imprimer par lots avec CCBatchPrint";
    }
    "Batch Print with CCBatchPrint"
}

fn read_config_language() -> Option<String> {
    let appdata = std::env::var_os("APPDATA")?;
    let path = PathBuf::from(appdata).join("CCBatchPrint\\config\\config.toml");
    let text = std::fs::read_to_string(path).ok()?;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("language") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let v = val.trim().trim_matches('"').trim_matches('\'');
                if !v.is_empty() && !v.eq_ignore_ascii_case("auto") {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn system_locale_name() -> String {
    let mut buf = [0u16; 85];
    let len = unsafe { GetUserDefaultLocaleName(&mut buf) };
    if len > 1 {
        String::from_utf16_lossy(&buf[..(len as usize - 1)])
    } else {
        "en".to_string()
    }
}
const SUPPORTED: &[&str] = &[
    "pdf", "jpg", "jpeg", "png", "bmp", "gif", "tif", "tiff", "webp", "txt", "log", "csv", "md", "doc", "docx", "docm", "rtf", "odt",
    "wps", "xls", "xlsx", "xlsm", "xlsb", "ods", "et", "ppt", "pptx", "pptm", "pps", "ppsx", "odp", "dps",
];

/// 本 DLL 所在目录
fn module_dir() -> Option<PathBuf> {
    unsafe {
        let mut module = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(module_dir as *const () as *const u16),
            &mut module,
        )
        .ok()?;
        let mut buf = vec![0u16; 1024];
        let n = GetModuleFileNameW(Some(module), &mut buf) as usize;
        if n == 0 {
            return None;
        }
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(Path::to_path_buf)
    }
}

fn exe_path() -> Option<PathBuf> {
    module_dir().map(|d| d.join(EXE_NAME))
}

struct Item {
    path: PathBuf,
    is_folder: bool,
}

fn items_of(array: &IShellItemArray) -> Vec<Item> {
    let mut out = Vec::new();
    unsafe {
        let Ok(count) = array.GetCount() else { return out };
        for i in 0..count {
            let Ok(item) = array.GetItemAt(i) else { continue };
            let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) else { continue };
            let path = PathBuf::from(name.to_string().unwrap_or_default());
            CoTaskMemFree(Some(name.0 as *const c_void));
            let is_folder = item
                .GetAttributes(windows::Win32::System::SystemServices::SFGAO_FOLDER)
                .map(|a| a.0 != 0)
                .unwrap_or(false);
            if !path.as_os_str().is_empty() {
                out.push(Item { path, is_folder });
            }
        }
    }
    out
}

fn is_supported(p: &Path) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

fn launch(paths: &[PathBuf]) -> Result<()> {
    let exe = exe_path().ok_or_else(|| Error::from(E_FAIL))?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let list = std::env::temp_dir().join(format!("ccbatchprint-{}-{stamp}.lst", std::process::id()));
    let mut f = std::fs::File::create(&list).map_err(|_| Error::from(E_FAIL))?;
    for p in paths {
        let _ = writeln!(f, "{}", p.display());
    }
    drop(f);
    std::process::Command::new(exe)
        .arg("--list")
        .arg(&list)
        .spawn()
        .map_err(|_| Error::from(E_FAIL))?;
    Ok(())
}

#[implement(IExplorerCommand)]
struct BatchPrintCommand;

impl IExplorerCommand_Impl for BatchPrintCommand_Impl {
    fn GetTitle(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        unsafe { SHStrDupW(&HSTRING::from(localized_title())) }
    }

    fn GetIcon(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        let exe = exe_path().ok_or_else(|| Error::from(E_FAIL))?;
        unsafe { SHStrDupW(&HSTRING::from(format!("{},0", exe.display()))) }
    }

    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_BATCH_PRINT)
    }

    /// 只有选中项里包含文件夹或可打印文件时才显示
    fn GetState(&self, items: Ref<IShellItemArray>, _ok_to_be_slow: BOOL) -> Result<u32> {
        let Some(array) = items.as_ref() else { return Ok(ECS_ENABLED.0 as u32) };
        let items = items_of(array);
        let show = items.is_empty() || items.iter().any(|i| i.is_folder || is_supported(&i.path));
        Ok(if show { ECS_ENABLED.0 as u32 } else { ECS_HIDDEN.0 as u32 })
    }

    fn Invoke(&self, items: Ref<IShellItemArray>, _bc: Ref<IBindCtx>) -> Result<()> {
        let paths: Vec<PathBuf> = items.as_ref().map(items_of).unwrap_or_default().into_iter().map(|i| i.path).collect();
        launch(&paths)
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, object: *mut *mut c_void) -> Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = BatchPrintCommand.into();
        unsafe { unknown.query(iid, object).ok() }
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if clsid.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe {
        *out = std::ptr::null_mut();
        if *clsid != CLSID_BATCH_PRINT {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = Factory.into();
        factory.query(iid, out)
    }
}

#[unsafe(no_mangle)]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    // 由 COM Surrogate 托管，保持加载即可
    S_FALSE
}
