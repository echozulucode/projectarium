#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
$key = Join-Path $HOME '.tauri/projectarium-updater.key'
if (!(Test-Path -LiteralPath $key)) {
    New-Item -ItemType Directory -Force (Split-Path $key) | Out-Null
    cargo tauri signer generate -w $key
    if ($LASTEXITCODE) { throw 'Could not generate a Projectarium updater key.' }
}
$config = Join-Path (Split-Path $PSScriptRoot) 'desktop/tauri.conf.json'
$text = Get-Content -LiteralPath $config -Raw
$publicKey = (Get-Content -LiteralPath "$key.pub" -Raw).Trim()
$decoded = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String($publicKey))
if ($decoded -notmatch '^(?i:untrusted comment: minisign public key:)') { throw 'Expected a Tauri updater public key.' }
if ($text -notmatch '"pubkey": "(REPLACE_WITH_PROJECTARIUM_UPDATER_PUBKEY|[^"]+)"') { throw 'Updater config is missing.' }
if ($Matches[1] -ne 'REPLACE_WITH_PROJECTARIUM_UPDATER_PUBKEY' -and $Matches[1] -ne $publicKey) { throw 'Refusing to replace the configured updater public key.' }
[IO.File]::WriteAllText($config,$text.Replace('REPLACE_WITH_PROJECTARIUM_UPDATER_PUBKEY',$publicKey))
