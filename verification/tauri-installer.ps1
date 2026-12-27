#Requires -Version 7.0
[CmdletBinding()]
param([string]$Baseline, [string]$CurrentBaseline)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = Split-Path $PSScriptRoot
$version = (Get-Content -LiteralPath "$root/desktop/tauri.conf.json" -Raw | ConvertFrom-Json).version
$setup = "$root/target/packages/Projectarium-$version-x64-setup.exe"
$expected = (Get-Content -LiteralPath "$setup.sha256" -Raw).Trim().Split(' ')[0]
if ((Get-FileHash -LiteralPath $setup).Hash -ne $expected) { throw 'Candidate checksum mismatch.' }

$arp = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Projectarium'
$vendor = 'Software\Eric Zimmerman\Projectarium'
foreach ($hive in 'CurrentUser','LocalMachine') {
    foreach ($view in 'Registry32','Registry64') {
        $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($hive,$view)
        try {
            foreach ($name in $arp,$vendor) {
                $key = $base.OpenSubKey($name)
                if ($key) { $key.Dispose(); throw "Projectarium install state exists ($hive/$view); use a fresh Windows user." }
            }
        } finally { $base.Dispose() }
    }
}
$local = [Environment]::GetFolderPath('LocalApplicationData')
$roaming = [Environment]::GetFolderPath('ApplicationData')
$realPaths = @(
    (Join-Path $local 'Programs/Projectarium'), (Join-Path $local 'Projectarium'),
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Projectarium.lnk'),
    (Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) 'Projectarium.lnk')
)
if ($realPaths | Where-Object {Test-Path -LiteralPath $_}) { throw 'Projectarium files already exist. Use a fresh Windows user.' }
$temp = [IO.Path]::GetTempPath()
$fixture = (New-Item -ItemType Directory -Path (Join-Path $temp "pa-tauri-$([guid]::NewGuid())")).FullName
$install = Join-Path $fixture 'Projectarium custom folder'
$previousHome = $env:PROJECTARIUM_HOME
$env:PROJECTARIUM_HOME = Join-Path $fixture 'catalog'
$archive = Join-Path $env:PROJECTARIUM_HOME 'Archives/archive-canary.txt'
$canaries = @()
function Invoke-Setup([string]$Exe,[string]$CommandLine,[bool]$Success,[string]$Phase) {
    Write-Host "Rehearsal: $Phase"
    $p = Start-Process -FilePath $Exe -ArgumentList $CommandLine -PassThru -WindowStyle Hidden
    if (!$p.WaitForExit(120000)) { $p.Kill(); $p.WaitForExit(); throw 'Installer timed out.' }
    if (($p.ExitCode -eq 0) -ne $Success) {
        $members = if (Test-Path -LiteralPath $install) {
            (Get-ChildItem -LiteralPath $install -Force | Select-Object -ExpandProperty Name) -join ", "
        } else { "(destination absent)" }
        throw "$Phase failed: $(Split-Path $Exe -Leaf) exited $($p.ExitCode); fixture members: $members"
    }
    Write-Host "$Phase passed (exit $($p.ExitCode))"
}
function Get-NsisDesktopHash([string]$Path) {
    # Tauri 2.12.5 patches the bundle type in the desktop executable while
    # building NSIS and restores the original Rust output afterwards.
    # Predict exactly that one ASCII marker replacement; all other bytes
    # still have to match the installed executable.
    $bytes = [IO.File]::ReadAllBytes($Path)
    $original = "__TAURI_BUNDLE_TYPE_VAR_UNK"
    $replacement = "__TAURI_BUNDLE_TYPE_VAR_NSS"
    $text = [Text.Encoding]::ASCII.GetString($bytes)
    $offset = $text.IndexOf($original, [StringComparison]::Ordinal)
    if ($offset -lt 0 -or $text.LastIndexOf($original, [StringComparison]::Ordinal) -ne $offset -or
        $text.Contains($replacement)) {
        throw "Unexpected Tauri bundle marker layout: verify the pinned bundler before updating this check."
    }
    [Array]::Copy([Text.Encoding]::ASCII.GetBytes($replacement), 0, $bytes, $offset, $replacement.Length)
    return [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
}
function Assert-Installed([string]$Expected) {
    foreach ($name in 'projectarium.exe','projectarium-desktop.exe','uninstall.exe','.projectarium-install') {
        if (!(Test-Path -LiteralPath (Join-Path $install $name) -PathType Leaf)) { throw "Missing installed $name" }
    }
    $key = Get-ItemProperty -LiteralPath "HKCU:\$arp"
    if ($key.DisplayVersion -ne $Expected -or $key.InstallLocation.Trim('"') -ne $install) {
        throw 'Unexpected version or changed installation identity/location.'
    }
}
function Assert-Canaries {
    foreach ($file in @($archive) + $canaries) {
        if ((Get-Content -LiteralPath $file -Raw) -ne 'archive must survive') { throw "Archive canary changed: $file" }
    }
}
# scenario: windows_upgrade.feature: Protect an unrelated folder
# scenario: windows_upgrade.feature: Find the installed app in Windows
# scenario: windows_upgrade.feature: Update the released app in its existing folder
# scenario: windows_upgrade.feature: Keep recovery data after uninstalling
function Test-TauriInstaller {
    if (!$Baseline) {
        $Baseline = Join-Path $fixture 'Projectarium-0.3.0-x64-setup.exe'
        Invoke-WebRequest -Uri 'https://github.com/echozulucode/projectarium/releases/download/v0.3.0/Projectarium-0.3.0-x64-setup.exe' -OutFile $Baseline
    }
    if ((Get-FileHash -LiteralPath $Baseline).Hash -ne '87e25649c3b228cb10ecbb2ced2557fec0b002a3a80bc4a8903945aeae6b97c7') {
        throw 'Published 0.3.0 installer checksum mismatch.'
    }
    if (!$CurrentBaseline) {
        $CurrentBaseline = Join-Path $fixture 'Projectarium-0.3.2-x64-setup.exe'
        Invoke-WebRequest -Uri 'https://github.com/echozulucode/projectarium/releases/download/v0.3.2/Projectarium-0.3.2-x64-setup.exe' -OutFile $CurrentBaseline
    }
    if ((Get-FileHash -LiteralPath $CurrentBaseline).Hash -ne '0974d68c2c99e53b00601e78164995ea7bc710cd44581e07f9b0e3f2a652ee2e') {
        throw 'Published 0.3.2 installer checksum mismatch.'
    }
    New-Item -ItemType Directory -Path (Split-Path $archive) | Out-Null
    Set-Content -LiteralPath $archive -Value 'archive must survive' -NoNewline
    $dataRoots = @((Join-Path $local 'com.echozed.projectarium'),(Join-Path $roaming 'com.echozed.projectarium'))
    if (!($dataRoots | Where-Object {Test-Path -LiteralPath $_})) {
        foreach ($dir in $dataRoots) {
            $file = Join-Path $dir 'Archives/archive-canary.txt'
            New-Item -ItemType Directory -Path (Split-Path $file) | Out-Null
            Set-Content -LiteralPath $file -Value 'archive must survive' -NoNewline
            $script:canaries += $file
        }
    } elseif ($env:GITHUB_ACTIONS -eq 'true') { throw 'CI requires clean application-data paths.' }

    $shortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'Projectarium.lnk'
    function Assert-Shortcut {
        if (!(Test-Path -LiteralPath $shortcut -PathType Leaf)) { throw 'Missing Start menu launcher.' }
        if ((New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath -ne
            (Join-Path $install 'projectarium-desktop.exe')) { throw 'Launcher does not point to the installed desktop.' }
    }
    $deleteOption = if ($canaries.Count) { '/DELETEAPPDATA ' } else { '' }
    # NSIS cannot delete its own executable when started from the installed
    # directory with _?=. Run a copy outside that folder, as NSIS does when
    # invoked normally, but wait synchronously for the actual uninstall.
    function Uninstall-Fixture([string]$Phase) {
        $copy = Join-Path $fixture "uninstall-$([guid]::NewGuid()).exe"
        Copy-Item -LiteralPath (Join-Path $install "uninstall.exe") -Destination $copy
        Invoke-Setup $copy ("/S $deleteOption" + "_?=$install") $true $Phase
        if (Test-Path -LiteralPath "HKCU:\$arp") { throw "$Phase left the Installed Apps entry." }
        if ((Test-Path -LiteralPath $install) -and (Get-ChildItem -LiteralPath $install -Force)) {
            $remaining = (Get-ChildItem -LiteralPath $install -Force | Select-Object -ExpandProperty Name) -join ", "
            throw "$Phase left program files: $remaining"
        }
        if (Test-Path -LiteralPath $shortcut) { throw "$Phase left the Start menu launcher." }
        Assert-Canaries
    }
    $collision = Join-Path $fixture 'unrelated folder'
    New-Item -ItemType Directory -Path $collision | Out-Null
    $unrelated = Join-Path $collision 'projectarium.exe'
    Set-Content -LiteralPath $unrelated -Value 'unrelated user file' -NoNewline
    Invoke-Setup $setup "/S /D=$collision" $false "Refuse unrelated destination"
    if ((Get-Content -LiteralPath $unrelated -Raw) -ne 'unrelated user file') { throw 'Setup touched an unrelated file.' }
    Invoke-Setup $setup "/S /UPDATE /D=$install" $false "Refuse update without installed baseline"
    Invoke-Setup $setup "/S /D=$install" $true "Fresh Tauri install"
    Assert-Installed $version
    Assert-Shortcut
    Uninstall-Fixture "Fresh Tauri uninstall"
    # The released legacy setup only accepts its own complete install or an
    # empty target. Qualify that transition in an independent fresh folder.
    $install = Join-Path $fixture "Legacy custom folder"
    if (Test-Path -LiteralPath $install) { throw "Legacy test destination was not fresh." }
    Invoke-Setup $Baseline "/S /D=$install" $true "Install exact released 0.3.0 baseline"
    Assert-Installed '0.3.0'
    Invoke-Setup $setup "/S /UPDATE /D=$install" $true "Upgrade released 0.3.0 at custom path"
    Assert-Installed $version
    Assert-Shortcut
    foreach ($name in 'projectarium.exe','projectarium-desktop.exe') {
        $build = "$root/target/packages/$version/$name"
        $expectedHash = if ($name -eq "projectarium-desktop.exe") {
            Get-NsisDesktopHash $build
        } else {
            (Get-FileHash -LiteralPath $build).Hash
        }
        $installedHash = (Get-FileHash -LiteralPath (Join-Path $install $name)).Hash
        if ($expectedHash -ne $installedHash) {
            throw "Wrong installed $name. Expected $expectedHash; observed $installedHash."
        }
    }
    & (Join-Path $install 'projectarium.exe') --help | Out-Null
    if ($LASTEXITCODE) { throw 'Installed CLI did not start.' }
    Assert-Canaries
    Uninstall-Fixture "Uninstall upgraded Tauri installation"
    $install = Join-Path $fixture "Released 0.3.2 custom folder"
    Invoke-Setup $CurrentBaseline "/S /D=$install" $true "Install exact released 0.3.2 baseline"
    Assert-Installed '0.3.2'
    Invoke-Setup $setup "/P /UPDATE /D=$install" $true "Passive upgrade of exact released 0.3.2"
    Assert-Installed $version
    Assert-Shortcut
    foreach ($name in 'projectarium.exe','projectarium-desktop.exe') {
        $build = "$root/target/packages/$version/$name"
        $expectedHash = if ($name -eq "projectarium-desktop.exe") {
            Get-NsisDesktopHash $build
        } else {
            (Get-FileHash -LiteralPath $build).Hash
        }
        if ((Get-FileHash -LiteralPath (Join-Path $install $name)).Hash -ne $expectedHash) { throw "Wrong upgraded $name" }
    }
    Assert-Canaries
    Uninstall-Fixture "Uninstall passive-upgraded installation"
    Write-Host 'Tauri NSIS passed: fresh install, exact v0.3.0 and v0.3.2 upgrades, launchers, uninstall and archive retention.'
}
try { Test-TauriInstaller } finally {
    $env:PROJECTARIUM_HOME = $previousHome
    # Leave any incomplete registered install intact for diagnosis.
    if (!(Test-Path -LiteralPath "HKCU:\$arp")) {
        $resolved = (Resolve-Path -LiteralPath $fixture).Path
        if (![IO.Path]::GetFileName($resolved).StartsWith('pa-tauri-') -or
            (Split-Path $resolved) -ne $temp.TrimEnd('\')) { throw 'Unexpected fixture path.' }
        Remove-Item -LiteralPath $resolved -Recurse -Force
        foreach ($file in $canaries) {
            Remove-Item -LiteralPath $file -ErrorAction SilentlyContinue
            $archiveDir = Split-Path $file
            if ((Test-Path -LiteralPath $archiveDir) -and !(Get-ChildItem -LiteralPath $archiveDir -Force)) {
                Remove-Item -LiteralPath $archiveDir
            }
            $dataDir = Split-Path $archiveDir
            if ((Test-Path -LiteralPath $dataDir) -and !(Get-ChildItem -LiteralPath $dataDir -Force)) {
                Remove-Item -LiteralPath $dataDir
            }
        }
    } else { Write-Warning "Incomplete fixture retained: $fixture" }
}
