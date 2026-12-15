# Embedded in the executable. Only replace known release files in the portable directory.
$ErrorActionPreference = 'Stop'
$root = $env:CC_ROOT
$work = Split-Path -LiteralPath $env:CC_FILE
$stage = Join-Path $work 'new'
$backup = Join-Path $work 'old'
$exe = Join-Path $root 'ccbatchprint.exe'
$required = @('ccbatchprint.exe', 'ccbatchprint_shell.dll', 'CCBatchPrint.ShellExtension.msix', 'pdfium.dll')
$changed = @()
try {
    $parent = Get-Process -Id $env:CC_PID -ErrorAction SilentlyContinue
    if ($parent -and !$parent.WaitForExit(30000)) { throw '等待程序退出超时' }
    Expand-Archive -LiteralPath $env:CC_FILE -DestinationPath $stage
    foreach ($name in $required) {
        if (!(Test-Path -LiteralPath (Join-Path $stage $name) -PathType Leaf)) { throw "更新包缺少 $name" }
    }
    New-Item -ItemType Directory -Path $backup | Out-Null
    foreach ($name in ($required + @('LICENSE.txt', 'PDFIUM-LICENSE.txt'))) {
        $src = Join-Path $stage $name
        if (!(Test-Path -LiteralPath $src -PathType Leaf)) { continue }
        $dest = Join-Path $root $name
        if (Test-Path -LiteralPath $dest) {
            Move-Item -LiteralPath $dest -Destination (Join-Path $backup $name)
        }
        $changed += $name
        Copy-Item -LiteralPath $src -Destination $dest
    }
    $newApp = Start-Process -FilePath $exe -WorkingDirectory $root -PassThru
    if ($newApp.HasExited -or !$newApp.WaitForInputIdle(30000)) { throw '新版程序启动失败' }
    Start-Sleep -Milliseconds 1500
    $newApp.Refresh()
    if ($newApp.HasExited -or !$newApp.MainWindowHandle) { throw '新版程序窗口未能正常启动' }
} catch {
    $reason = $_.Exception.Message
    $restored = $false
    try {
        if ($newApp -and !$newApp.HasExited) {
            [void]$newApp.CloseMainWindow()
            if (!$newApp.WaitForExit(5000)) { throw '无法关闭新版程序' }
        }
        foreach ($name in $changed) {
            $dest = Join-Path $root $name
            if (Test-Path -LiteralPath $dest) { Remove-Item -LiteralPath $dest }
            $old = Join-Path $backup $name
            if (Test-Path -LiteralPath $old) { Move-Item -LiteralPath $old -Destination $dest }
        }
        $restored = $true
        if (!$parent -or $parent.HasExited) { Start-Process -FilePath $exe -WorkingDirectory $root }
    } catch {
        $reason += "。请从 $backup 恢复原文件。"
    }
    if ($restored) { Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue }
    Add-Type -AssemblyName System.Windows.Forms
    [void][System.Windows.Forms.MessageBox]::Show($reason, 'CCBatchPrint 升级失败')
    exit 1
}
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
