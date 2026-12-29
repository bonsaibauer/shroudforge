param([string]$OutputDirectory)
$ErrorActionPreference = 'Stop'
$root = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../../..'))
$output = if ($OutputDirectory) { [IO.Path]::GetFullPath($OutputDirectory) } else { Join-Path $root 'build/startup-gate-tests' }
New-Item -ItemType Directory -Force -Path $output | Out-Null
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$dev = Join-Path $vs 'Common7/Tools/Launch-VsDevShell.ps1'
& $dev -Arch amd64 -HostArch amd64 -SkipAutomaticLocation | Out-Null
Push-Location $output
try {
    & cl /nologo /std:c++20 /EHsc /MT /LD (Join-Path $PSScriptRoot 'startup_gate_dll.cpp') /link /OUT:startup_gate_test.dll /IMPLIB:startup_gate_test.lib
    if ($LASTEXITCODE) { throw 'Gate DLL build failed' }
    & cl /nologo /std:c++20 /EHsc /MT (Join-Path $PSScriptRoot 'startup_gate_exe.cpp') startup_gate_test.lib /link /OUT:startup_gate_test.exe
    if ($LASTEXITCODE) { throw 'Gate executable build failed' }
    & cl /nologo /std:c++20 /EHsc /MT /LD (Join-Path $PSScriptRoot 'startup_gate_dll.cpp') /link /OUT:startup_gate_second.dll /IMPLIB:startup_gate_second.lib
    if ($LASTEXITCODE) { throw 'Second gate DLL build failed' }
    & cl /nologo /std:c++20 /EHsc /MT (Join-Path $PSScriptRoot 'startup_gate_exe.cpp') startup_gate_second.lib /link /OUT:startup_gate_second.exe
    if ($LASTEXITCODE) { throw 'Second gate executable build failed' }
    foreach ($case in @(
        @('startup_gate_test.exe', ''),
        @('startup_gate_test.exe', 'startup_gate_second.dll'),
        @('startup_gate_second.exe', 'startup_gate_test.dll')
    )) {
        foreach ($mode in @('success', 'prepare-failure', 'completion-failure', 'deadline')) {
            $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $output $case[0]))
            $start.UseShellExecute = $false
            $start.CreateNoWindow = $true
            $start.Environment.Remove('SF_GATE_TEST_FAIL') | Out-Null
            $start.Environment.Remove('SF_GATE_TEST_COMPLETION_FAIL') | Out-Null
            $start.Environment.Remove('SF_GATE_TEST_DEADLINE') | Out-Null
            $start.Environment.Remove('SF_GATE_TEST_CHAIN') | Out-Null
            if ($case[1]) { $start.Environment['SF_GATE_TEST_CHAIN'] = $case[1] }
            if ($mode -eq 'prepare-failure') { $start.Environment['SF_GATE_TEST_FAIL'] = '1' }
            if ($mode -eq 'completion-failure') { $start.Environment['SF_GATE_TEST_COMPLETION_FAIL'] = '1' }
            if ($mode -eq 'deadline') { $start.Environment['SF_GATE_TEST_DEADLINE'] = '1' }
            $process = [Diagnostics.Process]::Start($start)
            if (-not $process.WaitForExit(10000)) {
                $process.Kill()
                throw 'Startup gate deadlocked'
            }
            $expected = if ($mode -eq 'success') { 0 } else { 1114 }
            if ($process.ExitCode -ne $expected) { throw "Gate test returned $($process.ExitCode), expected $expected" }
            $process.Dispose()
            Write-Host "Startup gate $($case[0]) chain='$($case[1])' $mode passed (exit $expected)."
        }
    }
} finally { Pop-Location }
