#Requires -Version 7.0
param([string]$Cli)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path $PSScriptRoot
$config = Get-Content -LiteralPath "$root/desktop/tauri.conf.json" -Raw | ConvertFrom-Json
if ($config.plugins.updater.pubkey -like 'REPLACE_WITH_*') { throw 'Run just updater-key and commit the updater public key.' }
$version = $config.version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric product version.' }
$name = "Projectarium-$version-x64-setup.exe"
$folder = "$root/target/packages"
$setup = "$folder/$name"
if (!(Test-Path -LiteralPath $setup -PathType Leaf)) { throw 'Build the installer first.' }
$literal = $env:TAURI_PROJECTARIUM_KEY
$keyPath = $env:TAURI_PROJECTARIUM_KEY_PATH
if ($literal -and $keyPath) { throw 'Choose either TAURI_PROJECTARIUM_KEY or TAURI_PROJECTARIUM_KEY_PATH.' }
$vars = 'TAURI_SIGNING_PRIVATE_KEY','TAURI_SIGNING_PRIVATE_KEY_PATH','TAURI_SIGNING_PRIVATE_KEY_PASSWORD'
$saved = @{}
foreach ($var in $vars) {
    $saved[$var] = [Environment]::GetEnvironmentVariable($var)
    Remove-Item "Env:$var" -ErrorAction SilentlyContinue
}
try {
    if ($literal) { $env:TAURI_SIGNING_PRIVATE_KEY = $literal }
    else {
        if (!$keyPath) { $keyPath = Join-Path $HOME '.tauri/projectarium-updater.key' }
        $env:TAURI_SIGNING_PRIVATE_KEY_PATH = (Resolve-Path -LiteralPath $keyPath).Path
    }
    $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $env:TAURI_PROJECTARIUM_PASS
    # Do not echo signer stdout; only the artifact .sig is intended for publication.
    if ($Cli) { & node $Cli signer sign -- $setup | Out-Null }
    else { & cargo tauri signer sign -- $setup | Out-Null }
    if ($LASTEXITCODE) { throw 'Tauri installer signing failed.' }
    $signature = (Get-Content -LiteralPath "$setup.sig" -Raw).Trim()
    if (!$signature) { throw 'Installer signature is empty.' }
    # The notice reads the updater's body, not the GitHub release body.
    $changelog = Get-Content -LiteralPath "$root/CHANGELOG.md" -Raw
    $section = [regex]::Match($changelog, "(?ms)^## $([regex]::Escape($version))\s*\r?\n(.*?)(?=^## |\z)")
    if (!$section.Success -or !$section.Groups[1].Value.Trim()) { throw 'Release notes missing.' }
    @{
        version = $version
        notes = $section.Groups[1].Value.Trim()
        platforms = @{
            'windows-x86_64' = @{
                signature = $signature
                url = "https://github.com/echozulucode/projectarium/releases/download/v$version/$name"
            }
        }
    } | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath "$folder/latest.json" -Encoding utf8NoBOM
} finally {
    foreach ($var in $vars) {
        if ($null -eq $saved[$var]) { Remove-Item "Env:$var" -ErrorAction SilentlyContinue }
        else { [Environment]::SetEnvironmentVariable($var,$saved[$var]) }
    }
}
