#Requires -Version 7.4
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
$version = (Get-Content -LiteralPath "$PSScriptRoot/../desktop/tauri.conf.json" -Raw | ConvertFrom-Json).version
$file = Get-Item -LiteralPath $Setup
if ($file.Name -ne "Projectarium-$version-x64-setup.exe") { throw "Expected the $version candidate." }
$digest = (Get-FileHash -LiteralPath $file.FullName).Hash
if ($digest -ne (Get-Content -LiteralPath "$($file.FullName).sha256" -Raw).Split(' ')[0]) {
    throw 'Candidate checksum mismatch.'
}
$kit = Join-Path $file.DirectoryName "Projectarium-$version-Windows-check.zip"
$stage = [IO.Directory]::CreateTempSubdirectory('pa-kit-')
try {
    Copy-Item -LiteralPath $file.FullName -Destination $stage.FullName
    Copy-Item -LiteralPath "$PSScriptRoot/../verification/clean-machine.ps1" -Destination $stage.FullName
    @"
Projectarium Windows x64 qualification

Verify the ZIP against the independently recorded SHA-256 before extraction.
Use a fresh disposable Windows x64 VM with Git for Windows on PATH and WebView2.
Use a standard user on an interactive desktop. Disconnect the network.
In PowerShell from the extracted directory run

.\clean-machine.ps1 -Setup (Resolve-Path .\$($file.Name)).Path -Sha256 $digest -Version $version

Record the result and VM image separately. Discard the VM after testing.
This checks the empty desktop, CLI and isolated catalog. It does not establish signing trust.
"@ | Set-Content -LiteralPath "$($stage.FullName)/README.txt" -Encoding ascii
    Compress-Archive -Path "$($stage.FullName)/*" -DestinationPath $kit -Force
    Get-FileHash -LiteralPath $kit
} finally {
    if ($stage.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $stage.Name.StartsWith('pa-kit-') -and !$stage.LinkTarget) {
        Remove-Item -LiteralPath $stage.FullName -Recurse -Force
    }
}
