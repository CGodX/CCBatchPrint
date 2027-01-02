# Shared by the Windows release builder and the embedded updater. Keep these
# functions compatible with Windows PowerShell 5.1. No code from a patch runs.
$ErrorActionPreference = 'Stop'
if (!('CCBatchPrint.MsDelta' -as [type])) {
    Add-Type -Namespace CCBatchPrint -Name MsDelta -MemberDefinition @'
    [StructLayout(LayoutKind.Sequential)]
    public struct Input {
        public IntPtr data;
        public UIntPtr size;
        public int editable;
    }
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [DllImport("msdelta.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    public static extern bool CreateDeltaW(long types, long set, long reset, string source,
        string target, IntPtr sourceOptions, IntPtr targetOptions, Input options,
        IntPtr time, uint hash, string patch);
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    [DllImport("msdelta.dll", CharSet=CharSet.Unicode, ExactSpelling=true, SetLastError=true)]
    public static extern bool ApplyDeltaW(long flags, string source, string patch, string target);
'@
}

function Get-UpdateHash($Path) {
    $sha = [Security.Cryptography.SHA256]::Create()
    $stream = [IO.File]::OpenRead($Path)
    try { return [BitConverter]::ToString($sha.ComputeHash($stream)).Replace('-', '').ToLowerInvariant() }
    finally { $stream.Dispose(); $sha.Dispose() }
}

# Format 1 uses the same ordered bytes for installed and portable copies.
# Never include the queue, user data, uninstaller or other local files.
function Write-UpdateBase($Root, $Path) {
    $output = [IO.File]::Create($Path)
    try {
        foreach ($name in 'ccbatchprint.exe','pdfium.dll','ccbatchprint_shell.dll','CCBatchPrint.ShellExtension.msix') {
            $inputFile = [IO.File]::OpenRead((Join-Path $Root $name))
            try {
                if ($inputFile.Length -le 0 -or $output.Length + $inputFile.Length -gt 512MB) { throw 'Invalid base file' }
                $inputFile.CopyTo($output)
            } finally { $inputFile.Dispose() }
        }
    } finally { $output.Dispose() }
}

# The release asset digest covers the entire envelope, including the header.
# The ordinary compressed package and the losslessly reconstructed, uncompressed
# package are separate builds from the same staging directory.
function Expand-UpdateDelta($Root, $Work, $Patch, $From, $Package, $FullHash, $Destination) {
    $base = Join-Path $Work 'base.bin'
    $raw = Join-Path $Work 'payload.bin'
    $reader = [IO.BinaryReader]::new([IO.File]::OpenRead($Patch))
    try {
        $header = $reader.ReadString() | ConvertFrom-Json
        if ($header.format -cne 'CCBP1' -or $header.from -cne $From -or $header.package -cne $Package -or
            $header.fullHash -ne $FullHash -or $header.size -le 0 -or $header.size -gt 512MB) {
            throw 'Delta does not match this update'
        }
        Write-UpdateBase $Root $base
        if ((Get-UpdateHash $base) -ne $header.baseHash) { throw 'Installed files have changed' }
        $output = [IO.File]::Create($raw)
        try { $reader.BaseStream.CopyTo($output) } finally { $output.Dispose() }
    } finally { $reader.Dispose() }
    if (![CCBatchPrint.MsDelta]::ApplyDeltaW(0, $base, $raw, $Destination)) { throw 'Cannot apply delta' }
    if ([IO.FileInfo]::new($Destination).Length -ne $header.size -or
        (Get-UpdateHash $Destination) -ne $header.targetHash) { throw 'Reconstructed package verification failed' }
}
