//! Exercise the embedded Windows PowerShell script without GitHub or an installer.
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;

const HASH: &str = "7fb257bb49b1f2be0619391a0d84ca3758bf3d6edc14315c885fc892b6116d3d";
const BLOCK: usize = 512 * 1024;

#[derive(PartialEq, Clone, Copy)]
enum Server {
    Interrupt,
    IgnoreRange,
    WrongRange,
    Corrupt,
}

fn transfer(mode: Server) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("partial downloads");
    fs::create_dir(&cache).unwrap();
    let file = dir.path().join("test.zip");
    let bytes = (0..251u8).collect::<Vec<_>>().repeat(5000);
    let size = bytes.len();
    // One completed block and part of a second from a cancelled download.
    fs::write(cache.join("0.part"), &bytes[..BLOCK]).unwrap();
    fs::write(cache.join(format!("{BLOCK}.part")), &bytes[BLOCK..BLOCK + 123]).unwrap();
    assert_eq!(downloaded_bytes(&cache, &file), (BLOCK + 123) as u64);
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/test.zip", server.local_addr().unwrap());
    server.set_nonblocking(true).unwrap();
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let mut requests = Vec::new();
            while !done.load(Ordering::Relaxed) {
                let Ok((mut stream, _)) = server.accept() else {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let range = BufReader::new(&stream)
                    .lines()
                    .map_while(Result::ok)
                    .take_while(|line| !line.is_empty())
                    .filter_map(|s| s.to_ascii_lowercase().strip_prefix("range: bytes=").map(str::to_owned))
                    .last();
                requests.push(range.clone().unwrap_or_default());
                let mut body = &bytes[..];
                let mut status = "200 OK".to_owned();
                if let Some(range) = range
                    && mode != Server::IgnoreRange
                {
                    let (a, b) = range.split_once('-').unwrap();
                    let (a, b): (usize, usize) = (a.parse().unwrap(), b.parse().unwrap());
                    body = &bytes[a..=b];
                    let start = if mode == Server::WrongRange && a != 0 { a - 1 } else { a };
                    status = format!("206 Partial Content\r\nContent-Range: bytes {start}-{b}/{size}");
                    if mode == Server::Interrupt && a == BLOCK + 123 {
                        body = &body[..4567];
                    }
                }
                let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                if mode == Server::Corrupt {
                    let _ = stream.write_all(&vec![0; body.len()]);
                } else {
                    let _ = stream.write_all(body);
                }
            }
            requests
        });
        let result = powershell(DOWNLOAD)
            .env("CC_URL", url)
            .env("CC_SIZE", size.to_string())
            .env("CC_HASH", HASH)
            .env("CC_CACHE", &cache)
            .env("CC_FILE", &file)
            .output();
        done.store(true, Ordering::Relaxed);
        let requests = worker.join().unwrap();
        let result = result.unwrap();
        if mode == Server::Corrupt {
            assert!(!result.status.success());
            assert!(String::from_utf8_lossy(&result.stderr).contains("Update verification failed"));
        } else {
            assert!(result.status.success(), "{}, requests: {requests:?}", String::from_utf8_lossy(&result.stderr));
            assert!(fs::read(&file).unwrap() == bytes);
        }
        assert_eq!(fs::read_dir(cache).unwrap().count(), 1); // only the lock
        requests
    })
}

#[test]
fn resumes_partial_ranges_and_retries_only_missing_bytes() {
    let requests = transfer(Server::Interrupt);
    assert!(requests.contains(&"524411-1048575".to_owned()));
    assert!(requests.contains(&"528978-1048575".to_owned()));
    assert!(requests.contains(&"1048576-1254999".to_owned()));
    assert_eq!(requests.len(), 4); // includes one range probe
}

#[test]
fn falls_back_on_ignored_or_incorrect_ranges() {
    for mode in [Server::IgnoreRange, Server::WrongRange] {
        assert!(transfer(mode).iter().any(String::is_empty));
    }
}

#[test]
fn refuses_corrupted_download_and_discards_bad_parts() {
    transfer(Server::Corrupt);
}

#[test]
fn embedded_delta_rebuilds_and_rejects_changed_inputs() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in ["ccbatchprint.exe", "pdfium.dll", "ccbatchprint_shell.dll", "CCBatchPrint.ShellExtension.msix"] {
        fs::write(root.join(name), name.repeat(500)).unwrap();
    }
    let patch = root.join("update.delta");
    let target = root.join("target");
    fs::write(&target, "ccbatchprint.exe".repeat(530)).unwrap();
    let generate = concat!(
        include_str!("delta.ps1"),
        r#"
$base = Join-Path $env:CC_ROOT 'base.bin'
$raw = Join-Path $env:CC_ROOT 'raw.bin'
Write-UpdateBase $env:CC_ROOT $base
$zero = [IntPtr]::Zero
if (![CCBatchPrint.MsDelta]::CreateDeltaW(1,0,0,$base,$env:CC_FILE,$zero,$zero,
    [CCBatchPrint.MsDelta+Input]::new(),$zero,0,$raw)) { throw 'create delta' }
$header = @{format='CCBP1';from='0.4.0';package='next.zip';fullHash='test';baseHash=Get-UpdateHash $base;
    targetHash=Get-UpdateHash $env:CC_FILE;size=[IO.FileInfo]::new($env:CC_FILE).Length}
$writer = [IO.BinaryWriter]::new([IO.File]::Create($env:CC_PATCH))
$writer.Write([string]($header | ConvertTo-Json -Compress))
$writer.Write([IO.File]::ReadAllBytes($raw))
$writer.Dispose()
"#
    );
    execute(powershell(generate).env("CC_ROOT", root).env("CC_FILE", &target).env("CC_PATCH", &patch)).unwrap();
    let apply = |hash: &str| -> Result<Vec<u8>> {
        let work = tempfile::tempdir_in(root)?;
        let file = work.path().join("next.zip");
        execute(
            powershell(APPLY)
                .env("CC_ROOT", root)
                .env("CC_WORK", work.path())
                .env("CC_PATCH", &patch)
                .env("CC_FROM", "0.4.0")
                .env("CC_PACKAGE", "next.zip")
                .env("CC_HASH", hash)
                .env("CC_FILE", &file),
        )?;
        Ok(fs::read(file)?)
    };
    assert!(apply("test").unwrap() == fs::read(target).unwrap());
    assert!(apply("replaced").is_err());
    fs::write(root.join("pdfium.dll"), "different").unwrap();
    assert!(apply("test").is_err());
}
