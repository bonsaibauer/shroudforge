param(
    [string]$CargoTargetDir = 'target',
    [string]$ComponentCacheDirectory = $env:SHROUDFORGE_PROXY_CACHE_DIR,
    [string]$CacheKey = $env:SHROUDFORGE_PROXY_CACHE_KEY
)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
& (Join-Path $PSScriptRoot '../parser/prepare_parser.ps1')
if ($LASTEXITCODE -ne 0) { throw 'Windows proxy source preparation failed.' }
$output = Join-Path $root 'build/x64'
New-Item -ItemType Directory -Force -Path $output | Out-Null
Remove-Item -LiteralPath (Join-Path $output 'winmm.dll'),(Join-Path $output 'dbghelp.dll') -Force -ErrorAction SilentlyContinue
$cargoTargetPath = if ([IO.Path]::IsPathRooted($CargoTargetDir)) { [IO.Path]::GetFullPath($CargoTargetDir) } else { [IO.Path]::GetFullPath((Join-Path $root $CargoTargetDir)) }
$cachePath = $null
$fileNames = @('dbghelp-proxy.lib')
$stopwatch = [Diagnostics.Stopwatch]::StartNew()
function Copy-VerifiedProxy([string]$Source, [string]$Destination, [string]$ExpectedHash) {
    Copy-Item -LiteralPath $Source -Destination $Destination -Force
    if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash.ToLowerInvariant() -cne $ExpectedHash) {
        throw "Copied Windows proxy failed validation: $Destination"
    }
}
try {
    if ($ComponentCacheDirectory) {
        $actualKey = & (Join-Path $PSScriptRoot 'get_component_cache_context.ps1') -Component proxies -NoExport
        if ($CacheKey -and ($CacheKey -cnotmatch '^[a-f0-9]{64}$' -or $CacheKey -cne $actualKey)) {
            Write-Warning 'The proxy component cache key does not match the current sources and toolchain. Building from source without reading or publishing this cache.'
            $ComponentCacheDirectory = ''
        }
        $CacheKey = $actualKey
    }
    if ($ComponentCacheDirectory) {
        $cacheRoot = if ([IO.Path]::IsPathRooted($ComponentCacheDirectory)) { [IO.Path]::GetFullPath($ComponentCacheDirectory) } else { [IO.Path]::GetFullPath((Join-Path $root $ComponentCacheDirectory)) }
        $cachePath = Join-Path $cacheRoot $CacheKey
        $manifestPath = Join-Path $cachePath 'manifest.json'
        $cacheValid = $false
        if (Test-Path -LiteralPath $manifestPath -PathType Leaf) {
            try {
                if ((Get-Item -LiteralPath $manifestPath).Length -gt 65536) { throw 'The proxy cache manifest is too large.' }
                $manifest = Get-Content -LiteralPath $manifestPath -Raw | ConvertFrom-Json
                if ($manifest.format -ne 1 -or $manifest.component -cne 'proxies' -or $manifest.key -cne $CacheKey -or
                    @($manifest.files).Count -ne $fileNames.Count -or
                    ((@($manifest.files.name | Sort-Object) -join ',') -cne ($fileNames -join ','))) {
                    throw 'The proxy cache manifest does not match its contract.'
                }
                foreach ($file in $manifest.files) {
                    $path = Join-Path $cachePath $file.name
                    if ($file.bytes -le 0 -or $file.sha256 -cnotmatch '^[a-f0-9]{64}$' -or
                        -not (Test-Path -LiteralPath $path -PathType Leaf) -or
                        (Get-Item -LiteralPath $path).Length -ne $file.bytes -or
                        (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -cne $file.sha256) {
                        throw "Proxy cache file failed validation: $($file.name)"
                    }
                }
                $cacheValid = $true
            } catch {
                Write-Host "[component-cache] proxies miss: $($_.Exception.Message)"
            }
        }
        if ($cacheValid) {
            try {
                foreach ($file in $manifest.files) {
                    Copy-VerifiedProxy -Source (Join-Path $cachePath $file.name) -Destination (Join-Path $output $file.name) -ExpectedHash $file.sha256
                }
                Write-Host "[component-cache] proxies hit key=$CacheKey"
                return
            } catch {
                Write-Host "[component-cache] proxies miss: $($_.Exception.Message)"
            }
        }
        Write-Host "[component-cache] proxies build key=$CacheKey"
    }

    & cargo build --locked --manifest-path (Join-Path $root 'kfc-parser\Cargo.toml') --release -p dbghelp-proxy --features dbghelp-proxy/embedded-bootstrap --target-dir $cargoTargetPath --config 'build.rustflags=["-C","target-feature=+crt-static"]' --timings
    if ($LASTEXITCODE -ne 0) { throw 'ShroudForge dbghelp proxy static library build failed.' }
    $proxyLibrary = Join-Path $cargoTargetPath 'release\dbghelp.lib'
    if (-not (Test-Path -LiteralPath $proxyLibrary -PathType Leaf)) { throw "ShroudForge dbghelp proxy static library is missing: $proxyLibrary" }
    Copy-Item -LiteralPath $proxyLibrary -Destination (Join-Path $output 'dbghelp-proxy.lib') -Force
    foreach ($name in $fileNames) {
        $binary = Join-Path $output $name
        if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw "Windows entrypoint build output is missing: $binary" }
    }

    if ($cachePath) {
        New-Item -ItemType Directory -Force -Path $cachePath | Out-Null
        $files = foreach ($name in $fileNames) {
            $binary = Join-Path $output $name
            $binaryHash = (Get-FileHash -LiteralPath $binary -Algorithm SHA256).Hash.ToLowerInvariant()
            $cachedBinary = Join-Path $cachePath $name
            Copy-VerifiedProxy -Source $binary -Destination $cachedBinary -ExpectedHash $binaryHash
            [ordered]@{
                name = $name
                bytes = (Get-Item -LiteralPath $cachedBinary).Length
                sha256 = (Get-FileHash -LiteralPath $cachedBinary -Algorithm SHA256).Hash.ToLowerInvariant()
            }
        }
        # Publish the manifest last. An interrupted copy cannot form a cache hit.
        [ordered]@{ format = 1; component = 'proxies'; key = $CacheKey; files = @($files) } |
            ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $cachePath 'manifest.json') -Encoding utf8
        Write-Host "[component-cache] proxies saved key=$CacheKey"
    }
} finally {
    $stopwatch.Stop()
    Write-Host ('[build-timing] END windows-proxies elapsed_seconds={0:N1}' -f $stopwatch.Elapsed.TotalSeconds)
}
