[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
$repositoryRoot = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '..\..'))
$parserRoot = Join-Path $repositoryRoot 'kfc-parser'
$patchPath = Join-Path $PSScriptRoot 'parser-integration.patch'
$integratedRevisions = @(
    '0d3ec42b48849807bd20ca14f7dab6fc1760ee92'
    '68d823ced58e7040640f1b5ac4588cc160292196'
    'd934122001bac61960c6fdefbe9917644f9ff330'
    '742b1cb796238ebdec143842545a5a8f5fc79459'
    '2cf45e36cd4575fa3867761864a36e1883c82add'
    'db1580a98dcd679cb9f309b8e26fac97f0734de4'
)
if (-not (Test-Path -LiteralPath (Join-Path $parserRoot '.git'))) {
    throw 'Initialize the kfc-parser Git submodule before preparing its local integration.'
}
$revision = & git -C $parserRoot rev-parse HEAD
if ($LASTEXITCODE -eq 0 -and $revision -in $integratedRevisions) {
    Write-Output "KFC parser integration is included in the pinned $($revision.Substring(0, 8)) submodule revision."
    # Keep the first-install routing fix reproducible without changing the pin.
    # Older accepted parser revisions retain their recorded integration.
    if ($revision -eq '0d3ec42b48849807bd20ca14f7dab6fc1760ee92') {
        $routingPatch = Join-Path $PSScriptRoot 'shroudforge-startup-routing.patch'
        & git -C $parserRoot apply --reverse --check $routingPatch 2>$null
        if ($LASTEXITCODE -eq 0) {
            Write-Output 'ShroudForge first-install proxy routing is already prepared.'
        } else {
            & git -C $parserRoot apply --check $routingPatch
            if ($LASTEXITCODE -ne 0) {
                throw 'The first-install proxy routing patch does not apply cleanly. Review local submodule changes before building.'
            }
            & git -C $parserRoot apply $routingPatch
            if ($LASTEXITCODE -ne 0) { throw 'Failed to prepare first-install proxy routing.' }
            Write-Output 'ShroudForge first-install proxy routing prepared.'
        }
    }
    exit 0
}
if ($LASTEXITCODE -ne 0 -or $revision -ne '34a156f6614f78c3340c07e4750afa400349abeb') {
    $accepted = ($integratedRevisions | ForEach-Object { $_.Substring(0, 8) }) -join ', '
    throw "Parser preparation requires an integrated submodule revision ($accepted) or the legacy 34a156f6 revision."
}
& git -C $parserRoot apply --reverse --check $patchPath 2>$null
if ($LASTEXITCODE -eq 0) {
    Write-Output 'KFC parser integration is already prepared.'
    exit 0
}
& git -C $parserRoot apply --check $patchPath
if ($LASTEXITCODE -ne 0) {
    throw 'The parser integration patch does not apply cleanly. Review local submodule changes before building.'
}
& git -C $parserRoot apply $patchPath
if ($LASTEXITCODE -ne 0) { throw 'Failed to prepare the local KFC parser integration.' }
Write-Output 'KFC parser integration prepared from the recorded patch.'
