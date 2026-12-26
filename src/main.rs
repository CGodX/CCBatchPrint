#![windows_subsystem = "windows"]

mod app;
mod columns;
mod config;
mod devcli;
mod export;
mod i18n;
mod ipc;
mod layout;
mod model;
mod office;
mod pagerange;
mod plan;
mod printer;
mod render;
mod scan;
mod shell;
mod worker;
mod transfer;
mod update;

use std::path::PathBuf;

fn main() {
    // GUI 程序没有控制台：把崩溃信息写到 %TEMP%\ccbatchprint-crash.log
    std::panic::set_hook(Box::new(|info| {
        let path = std::env::temp_dir().join("ccbatchprint-crash.log");
        let _ = std::fs::write(path, format!("{info}\n{}", std::backtrace::Backtrace::force_capture()));
    }));
    let args: Vec<String> = std::env::args().skip(1).collect();

    let boot_cfg = config::Config::load();
    i18n::init(boot_cfg.language.as_deref());

    if let Some(pos) = args.iter().position(|a| a == "--dev-snapshot") {
        // --dev-snapshot <out.png> <路径...>：启动界面、加载文件、截图后退出
        let out = args.get(pos + 1).cloned().unwrap_or_else(|| "snapshot.png".into());
        let paths: Vec<PathBuf> = args[pos + 2..].iter().map(PathBuf::from).collect();
        if let Err(e) = app::run(paths, false, Some(out)) {
            let _ = std::fs::write("dev-result.txt", format!("ERR\n{e}"));
        }
        return;
    }
    #[cfg(debug_assertions)]
    if args.first().is_some_and(|a|a=="--dev-window") {
        // 并排测试新旧版本时，避免将文件转交给正在运行的旧实例。
        if let Err(e)=app::run(args[1..].iter().map(PathBuf::from).collect(), false,None){
            let _=std::fs::write("dev-result.txt",format!("ERR\n{e}"));
        }
        return;
    }
    if args.first().is_some_and(|a| a.starts_with("--dev-")) {
        std::process::exit(devcli::run(&args));
    }
    if args.iter().any(|a| a == "--install") {
        let code = match shell::install() {
            Ok(r) => {
                let _ = std::fs::write(std::env::temp_dir().join("ccbatchprint-install.log"), format!("classic=ok modern={:?}", r.modern_menu));
                if r.modern_menu.is_ok() { 0 } else { 2 }
            }
            Err(_) => 1,
        };
        std::process::exit(code);
    }
    if args.iter().any(|a| a == "--uninstall") {
        let _ = shell::uninstall();
        return;
    }

    let mut paths: Vec<PathBuf> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--list" {
            // 由 Win11 右键扩展传入：一行一个路径的临时文件，读完即删
            if let Some(list) = it.next() {
                if let Ok(text) = std::fs::read_to_string(list) {
                    paths.extend(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from));
                }
                let _ = std::fs::remove_file(list);
            }
        } else if !a.starts_with("--") {
            paths.push(PathBuf::from(a));
        }
    }

    let listen = match ipc::acquire(&paths) {
        ipc::Role::Forwarded => return,
        ipc::Role::Primary(h) => !h.is_invalid(),
    };

    if let Err(e) = app::run(paths, listen, None) {
        rfd::MessageDialog::new()
            .set_title("CCBatchPrint")
            .set_description(i18n::tf("err_startup", &[("err", &e.to_string())]))
            .set_level(rfd::MessageLevel::Error)
            .show();
    }
}
