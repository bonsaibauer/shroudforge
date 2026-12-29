param(
    [ValidateRange(1, 65536)][int]$ParallelJobs = 2,
    [switch]$ExportBuildInputs
)

$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = Join-Path $root 'build/x64'
$parallelJobCount = [Math]::Min($ParallelJobs, [Environment]::ProcessorCount)
New-Item -ItemType Directory -Force -Path $output | Out-Null
Remove-Item -LiteralPath (Join-Path $output 'kfc-runtime.dll') -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath (Join-Path $root 'build/native-runtime/bin/kfc-runtime.dll') -Force -ErrorAction SilentlyContinue
$visualStudio = & (Join-Path $PSScriptRoot 'find_visual_studio.ps1')
$runtimeCmake = Join-Path $visualStudio 'Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe'
& $runtimeCmake -S $root -B (Join-Path $root 'build/native-runtime') -A x64 "-DSHROUDFORGE_NATIVE_COMPILE_JOBS=$parallelJobCount" '-DSHROUDFORGE_NATIVE_INPUT_DIR='
if ($LASTEXITCODE -ne 0) { throw 'KFC Runtime configuration failed.' }
& $runtimeCmake --build (Join-Path $root 'build/native-runtime') --config Release --target kfc-runtime --parallel $parallelJobCount
if ($LASTEXITCODE -ne 0) { throw 'KFC Runtime build failed.' }
if ($ExportBuildInputs) {
    & $runtimeCmake --install (Join-Path $root 'build/native-runtime') --config Release --component shroudforge-native-inputs --prefix (Join-Path $root 'build/native-inputs')
    if ($LASTEXITCODE -ne 0) { throw 'Native build input export failed.' }
}
