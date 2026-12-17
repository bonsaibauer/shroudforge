param([string]$NativeInputDirectory)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = Join-Path $root 'build/x64'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$visualStudio = & (Join-Path $PSScriptRoot 'find_visual_studio.ps1')
$proxyLibrary = Join-Path $output 'dbghelp-proxy.lib'
$modloaderLibrary = Join-Path $output 'shroudforge-modloader.lib'
foreach ($library in @($proxyLibrary, $modloaderLibrary)) {
    if (-not (Test-Path -LiteralPath $library -PathType Leaf)) {
        throw "Merged dbghelp input library is missing: $library. Build Windows proxies and the modloader before linking the entrypoint."
    }
}
$cmake = Join-Path $visualStudio 'Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe'
$parallelJobCount = [Math]::Min(2, [Environment]::ProcessorCount)
$nativeBuild = Join-Path $root 'build/native-runtime'
$nativeInputs = ''
if ($NativeInputDirectory) {
    $nativeInputs = (Resolve-Path -LiteralPath $NativeInputDirectory -ErrorAction Stop).Path
}

function Get-PeSectionTable([string]$Path) {
    $stream = [IO.File]::OpenRead($Path)
    $reader = [IO.BinaryReader]::new($stream)
    try {
        if ($stream.Length -lt 64) { throw "PE image is too small: $Path" }
        $stream.Position = 0x3c
        $peOffset = $reader.ReadUInt32()
        if ([long]$peOffset + 24 -gt $stream.Length) { throw "PE header is outside the image: $Path" }
        $stream.Position = $peOffset
        if ($reader.ReadUInt32() -ne 0x00004550) { throw "PE signature is invalid: $Path" }
        $stream.Position = [long]$peOffset + 6
        $sectionCount = $reader.ReadUInt16()
        $stream.Position = [long]$peOffset + 20
        $optionalHeaderSize = $reader.ReadUInt16()
        $sectionTableOffset = [long]$peOffset + 24 + $optionalHeaderSize
        if ($sectionCount -eq 0 -or $sectionTableOffset + (40L * $sectionCount) -gt $stream.Length) {
            throw "PE section table is invalid: $Path"
        }

        $stream.Position = $sectionTableOffset
        $sectionNames = @(
            for ($index = 0; $index -lt $sectionCount; $index++) {
                $name = [Text.Encoding]::ASCII.GetString($reader.ReadBytes(8)).TrimEnd([char]0)
                $reader.ReadBytes(32) | Out-Null
                $name
            }
        )
        return [pscustomobject]@{ Count = [int]$sectionCount; Names = $sectionNames }
    } finally {
        $reader.Dispose()
        $stream.Dispose()
    }
}

& $cmake -S $root -B $nativeBuild -A x64 `
    "-DSHROUDFORGE_NATIVE_INPUT_DIR=$nativeInputs" `
    "-DSHROUDFORGE_NATIVE_COMPILE_JOBS=$parallelJobCount" `
    "-DSHROUDFORGE_PROXY_STATIC_LIB=$proxyLibrary" `
    "-DSHROUDFORGE_MODLOADER_STATIC_LIB=$modloaderLibrary" `
    "-DSHROUDFORGE_OUTPUT_DIR=$output"
if ($LASTEXITCODE -ne 0) { throw 'Merged ShroudForge native runtime configuration failed.' }
& $cmake --build $nativeBuild --config Release --target shroudforge-dbghelp --parallel $parallelJobCount
if ($LASTEXITCODE -ne 0) { throw 'Merged ShroudForge dbghelp entrypoint build failed.' }
$entrypoint = Join-Path $output 'dbghelp.dll'
if (-not (Test-Path -LiteralPath $entrypoint -PathType Leaf)) { throw 'ShroudForge dbghelp entrypoint output is missing.' }

$sectionTable = Get-PeSectionTable -Path $entrypoint
if ($sectionTable.Count -gt 96) {
    throw "ShroudForge dbghelp entrypoint has $($sectionTable.Count) PE sections, above the 96-section Windows loader limit."
}
Write-Host "[bootstrap-link] dbghelp.dll PE sections=$($sectionTable.Count)"
