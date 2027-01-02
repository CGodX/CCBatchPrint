# Build direct patches from the three preceding stable Windows releases.
# The public full packages keep their existing names and compression.
param(
    [Parameter(Mandatory)][version]$Version,
    [Parameter(Mandatory)][string]$Stage,
    [Parameter(Mandatory)][string]$Makensis,
    [Parameter(Mandatory)][string]$Dist,
    [string]$PreviousDirectory
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
. "$root/src/update/delta.ps1"
$repo = 'CGodX/CCBatchPrint'
$work = Join-Path ([IO.Path]::GetTempPath()) ("ccbp-delta-" + [guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($work)

function New-UpdateDelta($From, $BaseRoot, $Target) {
    $name = Split-Path $Target -Leaf
    $full = Join-Path $Dist $name
    $scratch = [IO.Directory]::CreateDirectory((Join-Path $work "$name-$From")).FullName
    $base = Join-Path $scratch 'source.bin'
    $raw = Join-Path $scratch 'delta.bin'
    $patch = Join-Path $work "$name.from-$From.delta"
    $verified = Join-Path $scratch 'verified.bin'
    $zero = [IntPtr]::Zero
    Write-UpdateBase $BaseRoot $base
    # DELTA_FILE_TYPE_RAW. SHA-256 covers the base, patch and resulting file.
    if (![CCBatchPrint.MsDelta]::CreateDeltaW(1, 0, 0, $base, $Target, $zero, $zero,
        [CCBatchPrint.MsDelta+Input]::new(), $zero, 0, $raw)) { throw "Cannot generate $patch" }
    $header = @{
        format = 'CCBP1'; from = "$From"; package = $name; fullHash = Get-UpdateHash $full
        baseHash = Get-UpdateHash $base; targetHash = Get-UpdateHash $Target
        size = [IO.FileInfo]::new($Target).Length
    }
    $writer = [IO.BinaryWriter]::new([IO.File]::Create($patch))
    try {
        $writer.Write([string]($header | ConvertTo-Json -Compress))
        $payload = [IO.File]::OpenRead($raw)
        try { $payload.CopyTo($writer.BaseStream) } finally { $payload.Dispose() }
    } finally { $writer.Dispose() }
    $length = [IO.FileInfo]::new($patch).Length
    $fullLength = [IO.FileInfo]::new($full).Length
    if ($length * 5 -gt $fullLength * 3) {
        Write-Host "Skip $From -> $name ($length exceeds 60% of $fullLength)"
        return
    }
    Expand-UpdateDelta $BaseRoot $scratch $patch "$From" $name $header.fullHash $verified
    if ((Get-UpdateHash $verified) -ne (Get-UpdateHash $Target)) { throw 'Delta round trip failed' }
    Copy-Item -LiteralPath $patch -Destination $Dist -Force
    Write-Host "Verified $From -> $name ($length / $fullLength bytes)"
}

try {
    $json = gh api "repos/$repo/releases?per_page=100"
    if ($LASTEXITCODE) { throw 'Cannot list previous releases' }
    $previous = @($json | ConvertFrom-Json | Where-Object {
        !$_.draft -and !$_.prerelease -and $_.tag_name -cmatch '^v[0-9]+\.[0-9]+\.[0-9]+$' -and
        [version]$_.tag_name.Substring(1) -lt $Version
    } | Sort-Object { [version]$_.tag_name.Substring(1) } -Descending | Select-Object -First 3)

    $prefix = "CCBatchPrint-$Version-win-x64"
    $zip = Join-Path $work "$prefix.zip"
    $setup = Join-Path $work "$prefix-setup.exe"
    [IO.Compression.ZipFile]::CreateFromDirectory($Stage, $zip, [IO.Compression.CompressionLevel]::NoCompression, $false)
    & $Makensis /V2 /INPUTCHARSET UTF8 /DDELTA_TARGET "/DVERSION=$Version" "/DSRC=$Stage" "/DOUT=$setup" "$root/installer/ccbatchprint.nsi"
    if ($LASTEXITCODE) { throw 'Cannot build incremental installer target' }
    foreach ($release in $previous) {
        $from = $release.tag_name.Substring(1)
        $name = "CCBatchPrint-$from-win-x64.zip"
        $asset = $release.assets | Where-Object name -CEQ $name
        if (!$asset -or $asset.digest -notmatch '^sha256:[0-9a-f]{64}$') {
            Write-Warning "No verified base for $from, using full packages"
            continue
        }
        $archive = Join-Path $work $name
        if ($PreviousDirectory) {
            Copy-Item -LiteralPath (Join-Path $PreviousDirectory $name) -Destination $archive
        } else {
            gh release download "v$from" --repo $repo --pattern $name --dir $work
            if ($LASTEXITCODE) { throw "Cannot download $name" }
        }
        if ("sha256:$(Get-UpdateHash $archive)" -ne $asset.digest) { throw "Invalid base archive $name" }
        $baseRoot = Join-Path $work $from
        [IO.Compression.ZipFile]::ExtractToDirectory($archive, $baseRoot)
        New-UpdateDelta $from $baseRoot $zip
        New-UpdateDelta $from $baseRoot $setup
    }
} finally {
    if ((Split-Path $work -Leaf) -match '^ccbp-delta-[0-9a-f-]{36}$' -and
        (Split-Path $work) -eq [IO.Path]::GetTempPath().TrimEnd('\')) {
        Remove-Item -LiteralPath $work -Recurse -Force
    }
}
