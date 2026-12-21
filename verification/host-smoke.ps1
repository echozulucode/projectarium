#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$version = (Get-Content -LiteralPath "$PSScriptRoot/../desktop/tauri.conf.json" -Raw | ConvertFrom-Json).version
$setup = (Get-Item -LiteralPath "$PSScriptRoot/../target/packages/Projectarium-$version-x64-setup.exe").FullName
$sha = (Get-Content -LiteralPath "$setup.sha256" -Raw).Split(' ')[0]
Write-Host 'Local host with disposable data. Clean-machine verification requires a separate Windows environment.'
& "$PSScriptRoot/clean-machine.ps1" -Setup $setup -Sha256 $sha -Version $version
