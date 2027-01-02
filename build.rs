use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=src/transfer.cpp");
    cc::Build::new().cpp(true).file("src/transfer.cpp").flag_if_supported("/EHsc").compile("transfer");
    for lib in ["ole32", "shell32", "user32", "uuid", "gdi32"] {
        println!("cargo:rustc-link-lib={lib}");
    }
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("slint build failed");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());

    // 嵌入 Windows 资源（图标 + 版本信息 + 应用清单）。纯 Rust 生成 .res，无需 rc.exe
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let res = out.join("app.res");
    std::fs::write(&res, winres::build(&manifest.join("assets/icon.ico"))).expect("write res");
    println!("cargo:rustc-link-arg-bins={}", res.display());

    // 把 pdfium.dll 复制到输出目录（target/debug 或 target/release），方便直接运行
    let dll = manifest.join("vendor/pdfium/bin/pdfium.dll");
    println!("cargo:rerun-if-changed=vendor/pdfium/bin/pdfium.dll");
    if dll.exists() {
        // Cargo 的 build 目录下，包名和哈希可能分居两级目录。
        let profile_dir = out.ancestors().find(|p| p.ends_with("build")).and_then(Path::parent)
            .expect("cannot locate Cargo profile directory");
        std::fs::copy(&dll, profile_dir.join("pdfium.dll")).expect("copy pdfium.dll");
    }
}

/// 最小化的 .res 文件生成器（MSVC link.exe 可直接链接 .res）
mod winres {
    use super::Path;

    const RT_ICON: u16 = 3;
    const RT_GROUP_ICON: u16 = 14;
    const RT_VERSION: u16 = 16;
    const RT_MANIFEST: u16 = 24;
    const LANG_ZH_CN: u16 = 0x0804;

    fn align4(v: &mut Vec<u8>) {
        while v.len() % 4 != 0 {
            v.push(0);
        }
    }

    fn entry(out: &mut Vec<u8>, ty: u16, id: u16, flags: u16, lang: u16, data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&32u32.to_le_bytes());
        out.extend_from_slice(&[0xFF, 0xFF]);
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&[0xFF, 0xFF]);
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // DataVersion
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&lang.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // Version
        out.extend_from_slice(&0u32.to_le_bytes()); // Characteristics
        out.extend_from_slice(data);
        align4(out);
    }

    pub fn build(ico_path: &Path) -> Vec<u8> {
        let mut out = Vec::new();
        // .res 文件以一个空条目开头
        out.extend_from_slice(&[0, 0, 0, 0, 0x20, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
        out.extend_from_slice(&[0u8; 16]);

        if let Ok(ico) = std::fs::read(ico_path) {
            let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
            let mut group = Vec::new();
            group.extend_from_slice(&0u16.to_le_bytes());
            group.extend_from_slice(&1u16.to_le_bytes());
            group.extend_from_slice(&(count as u16).to_le_bytes());
            for i in 0..count {
                let e = &ico[6 + i * 16..6 + (i + 1) * 16];
                let size = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize;
                let offset = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize;
                let id = (i + 1) as u16;
                entry(&mut out, RT_ICON, id, 0x1010, 0, &ico[offset..offset + size]);
                group.extend_from_slice(&e[0..12]); // 宽、高、颜色数、保留、平面、位深、大小
                group.extend_from_slice(&id.to_le_bytes());
            }
            entry(&mut out, RT_GROUP_ICON, 1, 0x1030, 0, &group);
        }

        entry(&mut out, RT_VERSION, 1, 0x0030, LANG_ZH_CN, &version_info());
        entry(&mut out, RT_MANIFEST, 1, 0x0030, 0, MANIFEST.as_bytes());
        out
    }

    fn utf16z(s: &str) -> Vec<u8> {
        s.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect()
    }

    /// VERSIONINFO 的通用块：wLength, wValueLength, wType, szKey, 值, 子块
    fn block(key: &str, value: &[u8], value_len: u16, text: bool, children: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0u8; 6];
        b.extend_from_slice(&utf16z(key));
        align4(&mut b);
        b.extend_from_slice(value);
        for c in children {
            align4(&mut b);
            b.extend_from_slice(c);
        }
        let len = b.len() as u16;
        b[0..2].copy_from_slice(&len.to_le_bytes());
        b[2..4].copy_from_slice(&value_len.to_le_bytes());
        b[4..6].copy_from_slice(&(text as u16).to_le_bytes());
        b
    }

    fn version_info() -> Vec<u8> {
        let ver: Vec<u16> = env!("CARGO_PKG_VERSION").split('.').map(|p| p.parse().unwrap_or(0)).chain([0; 4]).take(4).collect();
        let ms = ((ver[0] as u32) << 16) | ver[1] as u32;
        let ls = ((ver[2] as u32) << 16) | ver[3] as u32;
        let mut fixed = Vec::new();
        for v in [0xFEEF04BDu32, 0x00010000, ms, ls, ms, ls, 0x3F, 0, 0x00040004, 1, 0, 0, 0] {
            fixed.extend_from_slice(&v.to_le_bytes());
        }
        let version = format!("{}.{}.{}.{}", ver[0], ver[1], ver[2], ver[3]);
        let strings = [
            ("CompanyName", "CCBatchPrint"),
            ("FileDescription", "CCBatchPrint 批量打印"),
            ("FileVersion", version.as_str()),
            ("InternalName", "ccbatchprint"),
            ("LegalCopyright", "© CCBatchPrint"),
            ("OriginalFilename", "ccbatchprint.exe"),
            ("ProductName", "CCBatchPrint 批量打印"),
            ("ProductVersion", version.as_str()),
        ];
        let children: Vec<Vec<u8>> = strings
            .iter()
            .map(|(k, v)| {
                let val = utf16z(v);
                block(k, &val, (val.len() / 2) as u16, true, &[])
            })
            .collect();
        let table = block("080404b0", &[], 0, true, &children);
        let sfi = block("StringFileInfo", &[], 0, true, &[table]);
        let translation = (LANG_ZH_CN as u32 | (1200u32 << 16)).to_le_bytes();
        let var = block("Translation", &translation, 4, false, &[]);
        let vfi = block("VarFileInfo", &[], 0, true, &[var]);
        block("VS_VERSION_INFO", &fixed, fixed.len() as u16, false, &[sfi, vfi])
    }

    const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="CCBatchPrint" version="1.0.0.0"/>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
      <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
    </windowsSettings>
  </application>
</assembly>
"#;
}
