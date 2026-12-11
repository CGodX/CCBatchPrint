//! 单实例：资源管理器多选时会为每个文件各启动一个进程，
//! 后启动的进程把路径通过命名管道交给第一个实例后立即退出。

use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::HSTRING;

fn user_suffix() -> String {
    std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn pipe_name() -> String {
    format!(r"\\.\pipe\CCBatchPrint-{}", user_suffix())
}

pub enum Role {
    /// 第一个实例：持有互斥量（进程退出时自动释放）
    Primary(HANDLE),
    /// 已有实例在运行，路径已转交
    Forwarded,
}

/// 抢占单实例；若已有实例，则把 `paths` 发给它。
pub fn acquire(paths: &[PathBuf]) -> Role {
    let name = HSTRING::from(format!("Local\\CCBatchPrint.SingleInstance.{}", user_suffix()));
    let handle = unsafe { CreateMutexW(None, true, &name) };
    let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    match handle {
        Ok(h) if !already => Role::Primary(h),
        _ => {
            if forward(paths) {
                Role::Forwarded
            } else {
                // 对方无响应：自己作为主实例运行（不监听管道）
                Role::Primary(HANDLE::default())
            }
        }
    }
}

fn forward(paths: &[PathBuf]) -> bool {
    let payload: String = paths.iter().map(|p| format!("{}\n", p.display())).collect();
    // 主实例可能刚启动、管道还没建好，或正忙于处理别的连接：重试最多约 5 秒
    for _ in 0..100 {
        if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(pipe_name()) {
            // 空 payload 也发送，用于唤起窗口
            return f.write_all(payload.as_bytes()).is_ok() || payload.is_empty();
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// 在后台线程监听管道，收到的路径交给回调。
pub fn listen(on_paths: impl Fn(Vec<PathBuf>) + Send + 'static) {
    std::thread::Builder::new()
        .name("ipc".into())
        .spawn(move || {
            let name = HSTRING::from(pipe_name());
            loop {
                let pipe = unsafe {
                    CreateNamedPipeW(
                        &name,
                        PIPE_ACCESS_INBOUND,
                        PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                        PIPE_UNLIMITED_INSTANCES,
                        0,
                        64 * 1024,
                        0,
                        None,
                    )
                };
                if pipe.is_invalid() {
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                let connected = unsafe { ConnectNamedPipe(pipe, None) };
                let ok = connected.is_ok() || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED;
                if ok {
                    let mut data = Vec::new();
                    let mut reader = PipeReader(pipe);
                    let _ = reader.read_to_end(&mut data);
                    let text = String::from_utf8_lossy(&data);
                    let paths: Vec<PathBuf> =
                        text.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
                    on_paths(paths);
                }
                unsafe {
                    let _ = DisconnectNamedPipe(pipe);
                    let _ = CloseHandle(pipe);
                }
            }
        })
        .expect("spawn ipc");
}

struct PipeReader(HANDLE);
impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let mut n = 0u32;
        match unsafe { ReadFile(self.0, Some(buf), Some(&mut n), None) } {
            Ok(()) => Ok(n as usize),
            Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Err(e) => Err(std::io::Error::other(e)),
        }
    }
}
