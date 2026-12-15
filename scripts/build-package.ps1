# 生成稀疏包 CCBatchPrint.ShellExtension.msix（只含清单和 logo，与安装路径无关，打包一次即可）
# 用法：scripts/build-package.ps1 [-OutDir <目录>]
param([string]$OutDir = "")
$ErrorActionPreference = "Stop"
$root = Split-Path $PSScriptRoot
if (-not $OutDir) { $OutDir = Join-Path $root "target" }

# makeappx 来自 NuGet 包 Microsoft.Windows.SDK.BuildTools（无需安装 Windows SDK）
$tools = Join-Path $root "vendor/sdk-buildtools/pkg"
$makeappx = Get-ChildItem $tools -Recurse -Filter makeappx.exe -ErrorAction SilentlyContinue | Where-Object FullName -match '\\x64\\' | Select-Object -First 1
if (-not $makeappx) {
    $sdk = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits/10/bin'
    $makeappx = Get-ChildItem "$sdk/*/x64/makeappx.exe" -ErrorAction SilentlyContinue | Sort-Object FullName -Descending | Select-Object -First 1
}
if (-not $makeappx) {
    New-Item -ItemType Directory -Force (Join-Path $root "vendor/sdk-buildtools") | Out-Null
    $idx = Invoke-RestMethod "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.buildtools/index.json"
    $v = ($idx.versions | Where-Object { $_ -notmatch '-' })[-1]
    $zip = Join-Path $root "vendor/sdk-buildtools/pkg.zip"
    Write-Host "下载 Microsoft.Windows.SDK.BuildTools $v"
    Invoke-WebRequest -UseBasicParsing "https://api.nuget.org/v3-flatcontainer/microsoft.windows.sdk.buildtools/$v/microsoft.windows.sdk.buildtools.$v.nupkg" -OutFile $zip
    Expand-Archive $zip $tools -Force
    Remove-Item $zip
    $makeappx = Get-ChildItem $tools -Recurse -Filter makeappx.exe | Where-Object FullName -match '\\x64\\' | Select-Object -First 1
}

# 版本号取自 Cargo.toml，补齐为四段
$ver = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$parts = @($ver.Split('.') + @('0', '0', '0', '0'))[0..3]
$ver4 = $parts -join '.'

$stage = Join-Path $OutDir "package-stage"
Remove-Item -Recurse -Force $stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item -Recurse (Join-Path $root "package/Assets") $stage
(Get-Content (Join-Path $root "package/AppxManifest.xml") -Raw -Encoding UTF8).Replace("{VERSION}", $ver4) |
    Set-Content (Join-Path $stage "AppxManifest.xml") -Encoding UTF8

$msix = Join-Path $OutDir "CCBatchPrint.ShellExtension.msix"
& $makeappx.FullName pack /d $stage /p $msix /nv /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makeappx 失败" }
Remove-Item -Recurse -Force $stage
"OK: $msix ($ver4)"
