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
& $cmake -S $root -B $nativeBuild -A x64 `
    "-DSHROUDFORGE_NATIVE_COMPILE_JOBS=$parallelJobCount" `
    "-DSHROUDFORGE_PROXY_STATIC_LIB=$proxyLibrary" `
    "-DSHROUDFORGE_MODLOADER_STATIC_LIB=$modloaderLibrary" `
    "-DSHROUDFORGE_OUTPUT_DIR=$output"
if ($LASTEXITCODE -ne 0) { throw 'Merged ShroudForge native runtime configuration failed.' }
& $cmake --build $nativeBuild --config Release --target shroudforge-dbghelp --parallel $parallelJobCount
if ($LASTEXITCODE -ne 0) { throw 'Merged ShroudForge dbghelp entrypoint build failed.' }
if (-not (Test-Path -LiteralPath (Join-Path $output 'dbghelp.dll') -PathType Leaf)) { throw 'ShroudForge dbghelp entrypoint output is missing.' }
