# 下载 PDFium 预编译库（bblanchon/pdfium-binaries）到 vendor/pdfium
param([string]$Version = "8206")
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
$dir = Join-Path $root "vendor/pdfium"
New-Item -ItemType Directory -Force $dir | Out-Null
$tgz = Join-Path $dir "pdfium.tgz"
$url = "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium/$Version/pdfium-win-x64.tgz"
Write-Host "下载 $url"
Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $tgz
tar -xzf $tgz -C $dir
Remove-Item $tgz
Get-Item (Join-Path $dir "bin/pdfium.dll") | ForEach-Object { "OK: $($_.FullName) ($([math]::Round($_.Length/1MB,1)) MB)" }
