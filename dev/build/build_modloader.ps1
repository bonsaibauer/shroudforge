param([string]$CargoTargetDir = 'target', [switch]$UseInstalledDependencies, [switch]$SkipUiBuild)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = Join-Path $root 'build/x64'
New-Item -ItemType Directory -Force -Path $output | Out-Null
Remove-Item -LiteralPath (Join-Path $output 'shroudforge-runtime.dll') -Force -ErrorAction SilentlyContinue
$cargoTargetPath = if ([IO.Path]::IsPathRooted($CargoTargetDir)) { [IO.Path]::GetFullPath($CargoTargetDir) } else { [IO.Path]::GetFullPath((Join-Path $root $CargoTargetDir)) }
foreach ($legacyRuntimeArtifact in @('shroudforge_modloader.dll', 'shroudforge_modloader.dll.exp', 'shroudforge_modloader.dll.lib', 'shroudforge_modloader.pdb')) {
    Remove-Item -LiteralPath (Join-Path $cargoTargetPath (Join-Path 'release' $legacyRuntimeArtifact)) -Force -ErrorAction SilentlyContinue
}
& (Join-Path $PSScriptRoot 'build_modloader_frontend.ps1') -UseInstalledDependencies:$UseInstalledDependencies -SkipUiBuild:$SkipUiBuild
$previousStaticCrt = $env:SHROUDFORGE_STATIC_CRT
$env:SHROUDFORGE_STATIC_CRT = '1'
try {
    & cargo build --locked --manifest-path (Join-Path $root 'Cargo.toml') --release --workspace --target-dir $cargoTargetPath --config 'build.rustflags=["-C","target-feature=+crt-static"]' --timings
} finally {
    if ($null -eq $previousStaticCrt) { Remove-Item Env:SHROUDFORGE_STATIC_CRT -ErrorAction SilentlyContinue }
    else { $env:SHROUDFORGE_STATIC_CRT = $previousStaticCrt }
}
if ($LASTEXITCODE -ne 0) { throw 'ShroudForge workspace build failed.' }

$runtime = Join-Path $cargoTargetPath 'release\shroudforge_modloader.lib'
$cli = Join-Path $cargoTargetPath 'release\shroudforge.exe'
$updater = Join-Path $cargoTargetPath 'release\shroudforge-updater.exe'
if (-not (Test-Path -LiteralPath $runtime)) { throw "Static game runtime missing: $runtime" }
if (-not (Test-Path -LiteralPath $cli)) { throw "Launcher missing: $cli" }
if (-not (Test-Path -LiteralPath $updater)) { throw "Standalone updater missing: $updater" }
Copy-Item -LiteralPath $runtime -Destination (Join-Path $output 'shroudforge-modloader.lib') -Force
Copy-Item -LiteralPath $cli -Destination (Join-Path $output 'shroudforge.exe') -Force
Copy-Item -LiteralPath $updater -Destination (Join-Path $output 'shroudforge-updater.exe') -Force
