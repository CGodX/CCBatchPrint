# Exercise a replacement and a rollback without launching a real application.
$ErrorActionPreference = 'Stop'
$helper = Get-Content -LiteralPath "$PSScriptRoot/../src/portable-update.ps1" -Raw -Encoding UTF8
$helper = $helper.Replace("Add-Type -AssemblyName System.Windows.Forms", 'throw $reason')
function Start-Process($FilePath, $WorkingDirectory,[switch]$PassThru) {
    if (!(Test-Path -LiteralPath $FilePath)) { throw 'Missing executable' }
    $script:launched = $true
    if ($PassThru) {
        $mock = [pscustomobject]@{HasExited=$crash;MainWindowHandle=1}
        $mock | Add-Member ScriptMethod WaitForInputIdle { return $true }
        $mock | Add-Member ScriptMethod Refresh {}
        return $mock
    }
}
$test = Join-Path ([IO.Path]::GetTempPath()) ("ccbp-test-" + [guid]::NewGuid())
$files = @('ccbatchprint.exe','ccbatchprint_shell.dll','CCBatchPrint.ShellExtension.msix','pdfium.dll')
try {
    foreach ($mode in @('ok','locked','crash')) {
        $locked = $mode -eq 'locked'
        $crash = $mode -eq 'crash'
        $rollback = $locked -or $crash
        $case = Join-Path $test "$mode"
        $env:CC_ROOT = Join-Path $case 'old files'
        $env:CC_PID = '2147483647'
        $work = Join-Path $case 'CCBatchPrint-update-test'
        $env:CC_FILE = Join-Path $work 'test.zip'
        $source = Join-Path $case 'source'
        New-Item -ItemType Directory -Path $env:CC_ROOT,$source,$work | Out-Null
        foreach ($name in $files) {
            Set-Content -LiteralPath (Join-Path $env:CC_ROOT $name) -Value 'old'
            Set-Content -LiteralPath (Join-Path $source $name) -Value 'new'
        }
        Compress-Archive -Path "$source/*" -DestinationPath $env:CC_FILE
        $script:launched = $false
        $failed = $false
        if ($locked) { $handle = [IO.File]::OpenRead((Join-Path $env:CC_ROOT 'pdfium.dll')) }
        try { & ([scriptblock]::Create($helper)) }
        catch { $failed = $true; if (!$rollback) { throw } }
        finally { if ($locked) { $handle.Dispose() } }
        if (!$script:launched -or $failed -ne $rollback) { throw 'Unexpected restart or rollback result' }
        $expected = if ($rollback) { 'old' } else { 'new' }
        foreach ($name in $files) {
            if ((Get-Content -LiteralPath (Join-Path $env:CC_ROOT $name)) -ne $expected) { throw "Mismatch: $name" }
        }
        Write-Output "Passed ($mode)"
    }
} finally {
    Remove-Item -LiteralPath $test -Recurse -Force
}
