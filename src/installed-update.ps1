$ErrorActionPreference = 'Stop'
$work = Split-Path -LiteralPath $env:CC_FILE
$root = $env:CC_ROOT
try {
    $parent = Get-Process -Id $env:CC_PID -ErrorAction SilentlyContinue
    if ($parent -and !$parent.WaitForExit(30000)) { throw '等待程序退出超时' }
    $env:CCBP_SETUP_HELPER = '1'
    $setup = Start-Process -FilePath $env:CC_FILE -Verb RunAs -PassThru -Wait
    if ($setup.ExitCode -ne 0) { throw "安装已取消或失败 ($($setup.ExitCode))" }
    $installed = Get-ItemProperty -LiteralPath 'HKLM:\Software\CCBatchPrint'
    if ($installed.Version -ne $env:CC_VERSION) { throw '安装后版本不匹配' }
    $root = $installed.InstallDir
} catch {
    Add-Type -AssemblyName System.Windows.Forms
    [void][System.Windows.Forms.MessageBox]::Show($_.Exception.Message, 'CCBatchPrint 升级未完成')
} finally {
    Remove-Item -LiteralPath $env:CC_FILE -Force -ErrorAction SilentlyContinue
    if (!(Get-ChildItem -LiteralPath $work -Force)) { [IO.Directory]::Delete($work) }
    $exe = Join-Path $root 'ccbatchprint.exe'
    if (Test-Path -LiteralPath $exe -PathType Leaf) { Start-Process -FilePath $exe -WorkingDirectory $root }
}
