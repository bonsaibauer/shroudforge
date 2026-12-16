param(
    [Parameter(Mandatory)][ValidateSet('windows-x64','windows-arm64','linux-x64','linux-arm64','macos-universal')][string]$Platform,
    [Parameter(Mandatory)][ValidateSet('nsis','appimage,deb','dmg')][string]$Bundles,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [Parameter(Mandatory)][ValidatePattern('^\d+$')][string]$BuildNumber
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$output = Join-Path $root 'build/platform-packages'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$env:CARGO_TARGET_DIR = Join-Path $root 'target'
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$cli = if ($IsWindows) { 'shroudforgectl.exe' } else { 'shroudforgectl' }
$extra = @()
Push-Location (Join-Path $root 'modules/entrypoints/desktop')
try {
    if ($IsMacOS) {
        $extra = @('--target', 'universal-apple-darwin')
        $release = Join-Path $env:CARGO_TARGET_DIR 'universal-apple-darwin/release'
        foreach ($target in 'aarch64-apple-darwin','x86_64-apple-darwin') {
            cargo build --locked --release --bin shroudforgectl -p shroudforge-cli --target $target
        }
        New-Item -ItemType Directory -Force -Path $release | Out-Null
        lipo -create "$env:CARGO_TARGET_DIR/aarch64-apple-darwin/release/$cli" "$env:CARGO_TARGET_DIR/x86_64-apple-darwin/release/$cli" -output "$release/$cli"
    } else {
        cargo build --locked --release --bin shroudforgectl -p shroudforge-cli
    }
    $overrides = Join-Path $root 'build/platform-config.json'
    $config = @{version = $Version}
    $env:SHROUDFORGE_DESKTOP_VERSION = $Version
    $env:SHROUDFORGE_DESKTOP_BUILD = $BuildNumber
    if (!$IsWindows) {
        $icons = Join-Path $root 'build/platform-icons'
        npx --yes "@tauri-apps/cli@2.13.1" icon "$root/assets/shroudedit-hammer.png" --output $icons
        $config.bundle = @{icon = @('../../../build/platform-icons/32x32.png', '../../../build/platform-icons/128x128.png', '../../../build/platform-icons/128x128@2x.png', '../../../build/platform-icons/icon.icns')}
    }
    $config | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $overrides -Encoding utf8
    npx --yes "@tauri-apps/cli@2.13.1" build --config $overrides --bundles $Bundles @extra '--' --locked
    foreach ($kind in $Bundles.Split(',')) {
        $extension = if ($kind -eq 'nsis') { 'exe' } else { $kind }
        $items = @(Get-ChildItem -LiteralPath "$release/bundle/$kind" -File | Where-Object Extension -IEQ ".$extension")
        if ($items.Count -ne 1) { throw "Expected one $kind installer" }
        Copy-Item -LiteralPath $items[0].FullName -Destination "$output/desktop-shroudforge-$Version-$BuildNumber-$Platform.$extension"
    }
    Copy-Item -LiteralPath "$release/$cli" -Destination "$output/cli-shroudforge-$Version-$BuildNumber-$Platform$([IO.Path]::GetExtension($cli))"
    foreach ($file in Get-ChildItem -LiteralPath $output -File | Where-Object Extension -NE '.sha256') {
        $digest = (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        [IO.File]::WriteAllText("$($file.FullName).sha256", "$digest  $($file.Name)" + [char]10, [Text.Encoding]::ASCII)
    }
} finally { Pop-Location }
