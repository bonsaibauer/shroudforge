param([string]$CargoTargetDir = 'target')
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$output = Join-Path $root 'build/x64'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$visualStudio = & (Join-Path $PSScriptRoot 'find_visual_studio.ps1')
$msbuild = Join-Path $visualStudio 'MSBuild/Current/Bin/MSBuild.exe'
$cargoTargetPath = if ([IO.Path]::IsPathRooted($CargoTargetDir)) { [IO.Path]::GetFullPath($CargoTargetDir) } else { [IO.Path]::GetFullPath((Join-Path $root $CargoTargetDir)) }
$proxyLibrary = Join-Path $cargoTargetPath 'release\dbghelp.lib'
& cargo build --locked --manifest-path (Join-Path $root 'kfc-parser\Cargo.toml') --release -p dbghelp-proxy --features dbghelp-proxy/embedded-bootstrap --target-dir $cargoTargetPath --config 'build.rustflags=["-C","target-feature=+crt-static"]' --timings
if ($LASTEXITCODE -ne 0) { throw 'ShroudForge dbghelp proxy static library build failed.' }
if (-not (Test-Path -LiteralPath $proxyLibrary -PathType Leaf)) { throw "ShroudForge dbghelp proxy library is missing: $proxyLibrary" }
$bootstrap = Join-Path $root 'modules\entrypoints\windows-bootstrap\ShroudForge.Bootstrap.vcxproj'
& $msbuild $bootstrap /m /t:Build /p:Configuration=Release /p:Platform=x64 "/p:OutDir=$output\" "/p:RustProxyLib=$proxyLibrary"
if ($LASTEXITCODE -ne 0) { throw 'ShroudForge dbghelp entrypoint build failed.' }
if (-not (Test-Path -LiteralPath (Join-Path $output 'dbghelp.dll') -PathType Leaf)) { throw 'ShroudForge dbghelp entrypoint output is missing.' }
