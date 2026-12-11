# 构建发布版：绿色压缩包（zip）+ Windows 安装程序（NSIS setup.exe）
#   ccbatchprint.exe                    主程序（已嵌入图标与版本信息）
#   ccbatchprint_shell.dll              Win11 一级右键菜单扩展
#   CCBatchPrint.ShellExtension.msix    稀疏包（注册右键扩展用）
#   pdfium.dll                          PDF 渲染
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
Push-Location $root
try {
    $ver = (Select-String -Path "Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value

    if (-not (Test-Path "vendor/pdfium/bin/pdfium.dll")) { & "$PSScriptRoot/fetch-pdfium.ps1" }
    cargo build --release -p ccbatchprint -p ccbatchprint_shell
    if ($LASTEXITCODE -ne 0) { throw "cargo build 失败" }
    & "$PSScriptRoot/build-package.ps1" -OutDir (Join-Path $root "target/release")

    $stage = "target/release/stage"
    Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item target/release/ccbatchprint.exe, target/release/ccbatchprint_shell.dll, target/release/CCBatchPrint.ShellExtension.msix $stage
    Copy-Item vendor/pdfium/bin/pdfium.dll $stage
    Copy-Item vendor/pdfium/LICENSE "$stage/PDFIUM-LICENSE.txt"
    if (Test-Path "LICENSE") { Copy-Item "LICENSE" "$stage/LICENSE.txt" }

    # 绿色版 zip（从 stage 打包，不受 dist 中正在运行的旧程序占用影响）
    New-Item -ItemType Directory -Force "dist" | Out-Null
    $zip = "dist/CCBatchPrint-$ver-win-x64.zip"
    for ($i = 0; $i -lt 5; $i++) {
        try { Compress-Archive -Path "$stage/*" -DestinationPath $zip -Force -ErrorAction Stop; break }
        catch { Start-Sleep -Seconds 2 }
    }

    # NSIS 安装包（自动查找 PATH / 系统安装 / vendor/nsis）
    $makensis = (Get-Command makensis.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source)
    if (-not $makensis) {
        $makensis = @(
            (Get-ChildItem "vendor/nsis" -Recurse -Filter makensis.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName),
            "C:\Program Files (x86)\NSIS\makensis.exe",
            "C:\Program Files\NSIS\makensis.exe"
        ) | Where-Object { $_ -and (Test-Path $_) } | Select-Object -First 1
    }
    if ($makensis) {
        $setup = Join-Path $root "dist\CCBatchPrint-$ver-win-x64-setup.exe"
        $srcDir = Join-Path $root $stage
        & $makensis /INPUTCHARSET UTF8 "/DVERSION=$ver" "/DSRC=$srcDir" "/DOUT=$setup" "installer\ccbatchprint.nsi"
        if ($LASTEXITCODE -ne 0) { throw "makensis 失败" }
    } else {
        throw "未找到 makensis.exe（请安装 NSIS 或将便携版放入 vendor/nsis）"
    }

    # 同步一份解压目录到 dist/CCBatchPrint（先自动关闭正在运行的旧进程与占用 DLL 的 dllhost）
    $out = "dist/CCBatchPrint"
    Get-Process ccbatchprint -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    if (Test-Path $out) {
        Get-Process dllhost -ErrorAction SilentlyContinue |
            Where-Object { $_.Modules.FileName -contains (Resolve-Path "$out/ccbatchprint_shell.dll" -ErrorAction SilentlyContinue).Path } |
            Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Milliseconds 300
        Remove-Item -Recurse -Force $out -ErrorAction Stop
    }
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item "$stage/*" $out

    Get-ChildItem $stage, dist/*.zip, dist/*-setup.exe -ErrorAction SilentlyContinue |
        ForEach-Object { "{0,-42} {1,8:N1} MB" -f $_.Name, ($_.Length / 1MB) }
} finally { Pop-Location }
