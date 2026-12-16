param(
    [Parameter(Mandatory)][ValidateSet('client','server')][string]$Target,
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][System.Collections.IDictionary]$Manifest,
    [Parameter(Mandatory)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'
# Derive both archives from one build. The loader initializes missing defaults on
# first launch, so an FTP upload never overwrites an operator's configuration.
$name = "${Target}-shroudforge-$($Manifest.version)-$($Manifest.build).zip"
if ($name -notmatch '^(client|server)-shroudforge-\d+\.\d+\.\d+-[A-Za-z0-9._-]+\.zip$') { throw 'Invalid managed package name.' }
$destination = Join-Path $OutputDirectory $name
$archive = "$destination.$([Guid]::NewGuid().ToString('N')).tmp"
$managed = [ordered]@{} + $Manifest
$managed.package = $Target
$managed.updaterIncluded = $false
$managed.managedPaths = @($Manifest.managedPaths | Where-Object {
    $_ -in @('dbghelp.dll', 'shroudforge/licenses/SDL3.txt') -or
    ($Target -eq 'client' -and $_ -eq 'shroudforge/shroudforge.exe') -or
    $_ -match "^shroudforge/runtime/profiles/(enshrouded/$Target|mod-profiles)/[\w./-]+\.(json|md)$"
} | Sort-Object)
if ($managed.managedPaths -notcontains 'dbghelp.dll' -or
    $managed.managedPaths -notcontains 'shroudforge/licenses/SDL3.txt' -or
    !($managed.managedPaths -like "*/enshrouded/$Target/*.json") -or
    !($managed.managedPaths -like '*/mod-profiles/*.json')) { throw 'Missing managed components.' }
if ($Target -eq 'client' -and $managed.managedPaths -notcontains 'shroudforge/shroudforge.exe') {
    throw 'Missing client input helper.'
}
$managed.files = [ordered]@{}
try {
    $zip = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($path in $managed.managedPaths) {
            if ($path.Split('/') -contains '..') { throw "Invalid package path: $path" }
            $source = Join-Path $Package $path
            $managed.files[$path] = (Get-FileHash -LiteralPath $source -Algorithm SHA256).Hash.ToLowerInvariant()
            [void][IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $source, $path)
        }
        $managed.managedPaths += 'shroudforge/version.json'
        $writer = [IO.StreamWriter]::new($zip.CreateEntry('shroudforge/version.json').Open())
        try { $writer.Write(($managed | ConvertTo-Json -Depth 5)) } finally { $writer.Dispose() }
    } finally { $zip.Dispose() }
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        if (Compare-Object $managed.managedPaths @($zip.Entries.FullName)) { throw 'Unexpected managed package contents.' }
        foreach ($entry in $zip.Entries) {
            if ($entry.FullName -eq 'shroudforge/version.json') { continue }
            $stream = $entry.Open()
            try {
                $hash = (Get-FileHash -InputStream $stream -Algorithm SHA256).Hash
                if ($hash -ne $managed.files[$entry.FullName]) { throw "Managed package checksum mismatch: $($entry.FullName)" }
            } finally { $stream.Dispose() }
        }
    } finally { $zip.Dispose() }
    $hash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant()
    [IO.File]::Move($archive, $destination, $true)
    [IO.File]::WriteAllText("$destination.sha256", "$hash  $name`n", [Text.Encoding]::ASCII)
} finally {
    if ([IO.File]::Exists($archive)) { [IO.File]::Delete($archive) }
}
