# Embedded by update.rs. A single cancellable Windows PowerShell process owns
# all network requests. Only the verified full file leaves the staging area.
$ErrorActionPreference = 'Stop'
$size = [long]$env:CC_SIZE
$cache = $env:CC_CACHE
$file = $env:CC_FILE
$block = 512KB
$workers = 6
[Net.ServicePointManager]::DefaultConnectionLimit = $workers

# Each runspace owns one range at a time. Reopen a partial range at its actual
# length, including after an interrupted write or application restart.
$fetch = {
    param($url, $path, [long]$start, [long]$end, [long]$size)
    $ErrorActionPreference = 'Stop'
    $length = $end - $start + 1
    $out = [IO.File]::Open($path, 'OpenOrCreate', 'Write', 'Read')
    try {
        if ($out.Length -gt $length) { $out.SetLength(0) }
        $out.Position = $out.Length
        for ($attempt = 0; $out.Position -lt $length; $attempt++) {
            $first = $start + $out.Position
            $response = $null
            try {
                $request = [Net.HttpWebRequest]::CreateHttp($url)
                $request.UserAgent = 'CCBatchPrint'
                $request.Timeout = 15000
                $request.ReadWriteTimeout = 20000
                $request.AddRange($first, $end)
                $response = $request.GetResponse()
                if ([int]$response.StatusCode -ne 206 -or
                    $response.Headers['Content-Range'] -ne "bytes $first-$end/$size") {
                    throw [IO.InvalidDataException]::new('Unexpected Content-Range')
                }
                $stream = $response.GetResponseStream()
                $buffer = New-Object byte[] 65536
                while ($out.Position -lt $length) {
                    $count = $stream.Read($buffer, 0, [Math]::Min([long]$buffer.Length, $length - $out.Position))
                    if (!$count) { throw [IO.EndOfStreamException]::new() }
                    $out.Write($buffer, 0, $count)
                }
            } catch [Net.WebException], [IO.IOException] {
                if ($_.Exception.Response) { $_.Exception.Response.Dispose() }
                if ($attempt -ge 3) { throw }
                Start-Sleep -Milliseconds (500 * (1 -shl $attempt))
            } finally {
                if ($response) { $response.Dispose() }
            }
        }
    } finally { $out.Dispose() }
}

function Get-Parts {
    param($missing)
    # Resolve the release redirect once. A proxy that ignores Range must not
    # cause multiple parallel downloads of the full installer.
    $probe = [Net.HttpWebRequest]::CreateHttp($env:CC_URL)
    $probe.UserAgent = 'CCBatchPrint'
    $probe.Timeout = 15000
    $probe.ReadWriteTimeout = 20000
    $probe.AddRange(0, 0)
    $response = $probe.GetResponse()
    try {
        if ([int]$response.StatusCode -ne 206 -or $response.Headers['Content-Range'] -ne "bytes 0-0/$size") {
            throw 'Range unsupported'
        }
        $url = $response.ResponseUri
    } finally { $response.Dispose() }

    $pool = [RunspaceFactory]::CreateRunspacePool(1, $workers)
    $jobs = @()
    try {
        $pool.Open()
        foreach ($part in $missing) {
            $ps = [PowerShell]::Create()
            $ps.RunspacePool = $pool
            [void]$ps.AddScript($fetch.ToString()).AddArgument($url).AddArgument($part.Path).AddArgument(
                $part.Start).AddArgument($part.End).AddArgument($size)
            $jobs += @{ Shell = $ps; Result = $ps.BeginInvoke() }
        }
        foreach ($job in $jobs) {
            [void]$job.Shell.EndInvoke($job.Result)
            if ($job.Shell.HadErrors) { throw $job.Shell.Streams.Error[0] }
        }
    } finally {
        foreach ($job in $jobs) { $job.Shell.Dispose() }
        $pool.Dispose()
    }
}

function Join-Parts {
    $out = [IO.File]::Create($file)
    try {
        foreach ($part in $parts) {
            $src = [IO.File]::OpenRead($part.Path)
            try {
                if ($src.Length -ne $part.End - $part.Start + 1) { throw 'Incomplete part' }
                $src.CopyTo($out)
            } finally { $src.Dispose() }
        }
    } finally { $out.Dispose() }
}

function Test-Package {
    $sha = [Security.Cryptography.SHA256]::Create()
    $inputFile = [IO.File]::OpenRead($file)
    try {
        return ($inputFile.Length -eq $size -and
            [BitConverter]::ToString($sha.ComputeHash($inputFile)).Replace('-', '') -eq $env:CC_HASH)
    } finally {
        $inputFile.Dispose()
        $sha.Dispose()
    }
}

[void][IO.Directory]::CreateDirectory($cache)
$lock = [IO.File]::Open((Join-Path $cache 'download.lock'), 'OpenOrCreate', 'Write', 'None')
try {
    $parts = for ($start = 0L; $start -lt $size; $start += $block) {
        @{ Start = $start; End = [Math]::Min($start + $block, $size) - 1; Path = Join-Path $cache "$start.part" }
    }
    $missing = @($parts | Where-Object {
        $info = [IO.FileInfo]::new($_.Path)
        !$info.Exists -or $info.Length -ne $_.End - $_.Start + 1
    })
    try {
        if ($missing.Count) { Get-Parts $missing }
        Join-Parts
        if (!(Test-Package)) {
            # Never resume from corrupted cache data.
            foreach ($part in $parts) { [IO.File]::Delete($part.Path) }
            throw 'SHA-256 mismatch'
        }
    } catch {
        Invoke-WebRequest -UseBasicParsing -Uri $env:CC_URL -OutFile $file -TimeoutSec 900
        if (!(Test-Package)) { throw 'Update verification failed' }
    }
    foreach ($part in $parts) { [IO.File]::Delete($part.Path) }
} finally { $lock.Dispose() }
