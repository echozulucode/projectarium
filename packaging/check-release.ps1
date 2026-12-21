#Requires -Version 7.4
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$fixture = [IO.Directory]::CreateTempSubdirectory('pa-verify-release-')
try {
    $copy = Join-Path $fixture.FullName 'Setup.exe'
    $install = Join-Path $fixture.FullName 'Program'
    Copy-Item -LiteralPath $Setup -Destination $copy
    $pin = [IO.File]::OpenRead($copy)
    try {
        & "$PSScriptRoot/sign.ps1" -VerifyOnly -Path $copy
        $child = Start-Process -FilePath $copy -WorkingDirectory $fixture.FullName -WindowStyle Hidden -PassThru -ArgumentList "/S /NOSHORTCUT /D=$install"
        if (!$child.WaitForExit(120000)) { $child.Kill(); $child.WaitForExit(); throw 'Verification setup timed out.' }
        if ($child.ExitCode) { throw 'Verification setup failed.' }
        foreach ($name in 'projectarium.exe','projectarium-desktop.exe','Uninstall.exe') {
            & "$PSScriptRoot/sign.ps1" -VerifyOnly -Path (Join-Path $install $name)
        }
        if ((Get-FileHash -LiteralPath $copy).Hash -ne (Get-FileHash -LiteralPath $Setup).Hash) {
            throw 'Candidate changed during verification.'
        }
    } finally { $pin.Dispose() }
} finally {
    if ($fixture.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $fixture.Name.StartsWith('pa-verify-release-') -and !$fixture.LinkTarget) {
        Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
    }
}
