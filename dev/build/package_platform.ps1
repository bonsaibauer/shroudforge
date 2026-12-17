param(
    [Parameter(Mandatory)][ValidateSet('windows-x64','windows-arm64','linux-x64','linux-arm64','macos-universal')][string]$Platform,
    [Parameter(Mandatory)][ValidateSet('nsis','appimage,deb','dmg')][string]$Bundles,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [Parameter(Mandatory)][ValidatePattern('^\d+$')][string]$BuildNumber,
    [ValidateSet('aarch64-apple-darwin','x86_64-apple-darwin')][string]$MacTarget,
    [switch]$BundleOnly
)
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
if (($MacTarget -or $BundleOnly) -and (!$IsMacOS -or $Platform -ne 'macos-universal')) {
    throw 'Split compilation and bundling are only used for the macOS universal package.'
}
if ($MacTarget -and $BundleOnly) { throw 'Select compilation or bundling, not both.' }
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../..'))
$output = Join-Path $root 'build/platform-packages'
New-Item -ItemType Directory -Force -Path $output | Out-Null
$env:CARGO_TARGET_DIR = Join-Path $root 'target'
$env:SHROUDFORGE_DESKTOP_VERSION = $Version
$env:SHROUDFORGE_DESKTOP_BUILD = $BuildNumber
$release = Join-Path $env:CARGO_TARGET_DIR 'release'
$cli = if ($IsWindows) { 'shroudforgectl.exe' } else { 'shroudforgectl' }
$extra = @()
Push-Location (Join-Path $root 'modules/entrypoints/desktop')
try {
    if ($MacTarget) {
        $extra = @('--target', $MacTarget)
        $release = Join-Path $env:CARGO_TARGET_DIR "$MacTarget/release"
        cargo build --locked --release --bin shroudforgectl -p shroudforge-cli --target $MacTarget --timings
    } elseif ($IsMacOS) {
        $extra = @('--target', 'universal-apple-darwin')
        $release = Join-Path $env:CARGO_TARGET_DIR 'universal-apple-darwin/release'
        if (!$BundleOnly) {
            foreach ($target in 'aarch64-apple-darwin','x86_64-apple-darwin') {
                cargo build --locked --release --bin shroudforgectl -p shroudforge-cli --target $target --timings
            }
        }
        New-Item -ItemType Directory -Force -Path $release | Out-Null
        lipo -create "$env:CARGO_TARGET_DIR/aarch64-apple-darwin/release/$cli" "$env:CARGO_TARGET_DIR/x86_64-apple-darwin/release/$cli" -output "$release/$cli"
        if ($BundleOnly) {
            lipo -create "$env:CARGO_TARGET_DIR/aarch64-apple-darwin/release/shroudforge-desktop" "$env:CARGO_TARGET_DIR/x86_64-apple-darwin/release/shroudforge-desktop" -output "$release/shroudforge-desktop"
            foreach ($binary in $cli, 'shroudforge-desktop') {
                lipo "$release/$binary" -verify_arch arm64 x86_64
            }
        }
    } else {
        cargo build --locked --release --bin shroudforgectl -p shroudforge-cli --timings
    }
    $overrides = Join-Path $root 'build/platform-config.json'
    $config = @{version = $Version}
    if (!$IsWindows) {
        $icons = Join-Path $root 'build/platform-icons'
        npx --yes "@tauri-apps/cli@2.13.1" icon "$root/assets/shroudedit-hammer.png" --output $icons
        $config.bundle = @{icon = @('../../../build/platform-icons/32x32.png', '../../../build/platform-icons/128x128.png', '../../../build/platform-icons/128x128@2x.png', '../../../build/platform-icons/icon.icns')}
    }
    $config | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath $overrides -Encoding utf8
    if ($MacTarget) {
        npx --yes "@tauri-apps/cli@2.13.1" build --config $overrides --no-bundle @extra '--' --locked --timings
        # Tar preserves executable permissions across Actions artifact transfer.
        tar -czf "$root/build/macos-$MacTarget.tar.gz" -C $env:CARGO_TARGET_DIR "$MacTarget/release/$cli" "$MacTarget/release/shroudforge-desktop"
        return
    } elseif ($BundleOnly) {
        npx --yes "@tauri-apps/cli@2.13.1" bundle --config $overrides --features desktop --bundles $Bundles @extra
    } else {
        npx --yes "@tauri-apps/cli@2.13.1" build --config $overrides --bundles $Bundles @extra '--' --locked --timings
    }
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
