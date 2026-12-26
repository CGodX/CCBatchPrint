//! 开发自测命令（GUI 程序没有控制台，结果写入当前目录 dev-result.txt）：
//!   --dev-printers
//!   --dev-scan <文件夹> [flat]
//!   --dev-preview <文件;文件...> <out.png> <第几张从0> <设置> [打印机] [页码范围]
//!   --dev-print   <文件;文件...> <out.pdf> <设置> <打印机> [页码范围]   （仅允许名称含 PDF 的虚拟打印机）
//!   --dev-export  <文件;文件...> <out.pdf> <设置> [页码范围] [每页栏数]
//!   --dev-office  <Office 文件>          转换并输出缓存 PDF 路径
//!   --dev-shelltest <路径> [invoke]       通过 COM 调用 Win11 右键扩展
//! 设置：方向(auto|portrait|landscape),颜色(color|mono),缩放(fit|fill|actual),份数,双面(simplex|long|short),每张版数(1|2|4|6|9)

use crate::model::*;
use crate::{office, printer, scan, worker};
use std::path::PathBuf;

fn settings(spec: &str) -> PrintSettings {
    let mut s = PrintSettings::default();
    for (i, v) in spec.split(',').enumerate() {
        match (i, v) {
            (0, "portrait") => s.orientation = Orientation::Portrait,
            (0, "landscape") => s.orientation = Orientation::Landscape,
            (1, "mono") => s.color = ColorMode::Mono,
            (2, "fill") => s.fit = Fit::Fill,
            (2, "actual") => s.fit = Fit::Actual,
            (3, n) => s.copies = n.parse().unwrap_or(1),
            (4, "long") => s.duplex = Duplex::LongEdge,
            (4, "short") => s.duplex = Duplex::ShortEdge,
            (5, "2") => s.nup = Nup::Two,
            (5, "4") => s.nup = Nup::Four,
            (5, "6") => s.nup = Nup::Six,
            (5, "9") => s.nup = Nup::Nine,
            _ => {}
        }
    }
    s
}

fn paths(spec: &str) -> Vec<PathBuf> {
    spec.split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect()
}

pub fn run(args: &[String]) -> i32 {
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    let result: anyhow::Result<String> = match args[0].as_str() {
        "--dev-preview" => {
            let printer = args.get(5).filter(|s| !s.is_empty()).map(|s| s.as_str());
            worker::dev::preview(paths(&arg(1)), &arg(6), arg(3).parse().unwrap_or(0), settings(&arg(4)), printer).and_then(|(img, sheets, info, warn)| {
                img.save(arg(2))?;
                Ok(format!("sheets={sheets} size={}x{} info={info} warn={warn}", img.width(), img.height()))
            })
        }
        "--dev-print" => {
            let printer = arg(4);
            if !printer.to_uppercase().contains("PDF") {
                Err(anyhow::anyhow!("--dev-print 只允许虚拟 PDF 打印机"))
            } else {
                worker::dev::print_to_file(paths(&arg(1)), &arg(5), settings(&arg(3)), &printer, &arg(2)).map(|_| "printed".into())
            }
        }
        "--dev-export" => worker::dev::export(paths(&arg(1)), &arg(4), settings(&arg(3)), &PathBuf::from(arg(2)),arg(5).parse().unwrap_or(1)).map(|n| format!("pages={n}")),
        "--dev-office" => {
            let (tx, rx) = std::sync::mpsc::channel();
            let conv = office::Converter::spawn(move |d| {
                let _ = tx.send(d.result);
            });
            conv.submit(0, PathBuf::from(arg(1)));
            match rx.recv_timeout(std::time::Duration::from_secs(300)) {
                Ok(Ok(p)) => Ok(p.display().to_string()),
                Ok(Err(e)) => Err(anyhow::anyhow!(e)),
                Err(_) => Err(anyhow::anyhow!("超时")),
            }
        }
        "--dev-scan" => Ok(scan::expand(&[arg(1).into()], arg(2) != "flat")
            .iter()
            .map(|(p, k)| format!("{} [{}]", p.display(), k.label()))
            .collect::<Vec<_>>()
            .join("\n")),
        "--dev-printers" => Ok(format!("default={:?}\n{}", printer::default_printer(), printer::list_printers().join("\n"))),
        "--dev-shelltest" => shelltest(&arg(1), args.get(2).is_some_and(|a| a == "invoke")),
        other => Err(anyhow::anyhow!("unknown {other}")),
    };
    let (code, text) = match result {
        Ok(t) => (0, format!("OK\n{t}\n")),
        Err(e) => (1, format!("ERR\n{e:#}\n")),
    };
    let _ = std::fs::write("dev-result.txt", text);
    code
}

/// 通过 COM 激活已注册的 Win11 右键扩展，模拟资源管理器的调用
fn shelltest(path: &str, invoke: bool) -> anyhow::Result<String> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    use windows::core::{GUID, HSTRING};
    const CLSID: GUID = GUID::from_u128(0x6d3f2a8e_4b1c_4e7a_9c5d_2f8b1a7e3c41);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let cmd: IExplorerCommand = CoCreateInstance(&CLSID, None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let array: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item)?;
        let title = cmd.GetTitle(&array)?;
        let icon = cmd.GetIcon(&array)?;
        let state = cmd.GetState(&array, true)?;
        let mut s = format!("title={} icon={} state={state}", title.to_string()?, icon.to_string()?);
        CoTaskMemFree(Some(title.0 as _));
        CoTaskMemFree(Some(icon.0 as _));
        if invoke {
            cmd.Invoke(&array, None)?;
            s.push_str(" invoked");
        }
        Ok(s)
    }
}
