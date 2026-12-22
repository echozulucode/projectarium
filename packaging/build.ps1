#Requires -Version 7.0
param([switch]$Signed, [string]$Cli)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Signed -and ($env:PROJECTARIUM_SIGNER -notmatch '^[a-fA-F0-9]{40}$' -or
    $env:PROJECTARIUM_TIMESTAMP -notmatch '^https://')) {
    throw 'Signed builds require an explicit PROJECTARIUM_SIGNER and HTTPS PROJECTARIUM_TIMESTAMP.'
}
if (!$IsWindows -or (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc' -or
    $env:CARGO_BUILD_TARGET -or $env:CARGO_TARGET_DIR -or $env:TAURI_CONFIG) {
    throw 'Use the native Windows x64 MSVC toolchain without Cargo or Tauri build overrides.'
}

$root = Split-Path $PSScriptRoot
$out = Join-Path $root 'target/packages'
$config = Get-Content -LiteralPath "$root/desktop/tauri.conf.json" -Raw | ConvertFrom-Json
$version = $config.version
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric product version.' }
$outputFolder = if ($Signed) {
    (New-Item -Type Directory -Path "$root/target/signing-$([guid]::NewGuid())").FullName
} else { $out }
$overlay = Join-Path $root "target/projectarium-package-$([guid]::NewGuid()).json"
$setup = Join-Path $outputFolder "Projectarium-$version-x64-setup.exe"
$stockArtifact = Join-Path $root "target/release/bundle/nsis/Projectarium_$($version)_x64-setup.exe"
Push-Location $root
try {
    cargo build --locked --release --target-dir target -p desktop -p cli
    if ($LASTEXITCODE) { throw 'Release build failed.' }
    $sources = @{
        "$root/target/release/projectarium.exe" = 'projectarium.exe'
    }
    $bundle = @{ resources = $sources }
    if ($Signed) {
        # The CLI is bundled as a resource. Tauri owns signing the desktop
        # after it patches the bundle marker into that executable.
        & "$PSScriptRoot/sign.ps1" -Path "target/release/projectarium.exe"
        $bundle.windows = @{
            signCommand = @{
                cmd = Join-Path $PSHOME 'pwsh.exe'
                args = @('-NoProfile','-File', "$PSScriptRoot/sign.ps1", '-Path', '%1')
            }
        }
    }
    @{ bundle = $bundle } | ConvertTo-Json -Depth 8 |
        Set-Content -LiteralPath $overlay -Encoding utf8NoBOM
    if (Test-Path -LiteralPath $stockArtifact) { Remove-Item -LiteralPath $stockArtifact }
    Push-Location desktop
    try {
        if ($Cli) { & node $Cli bundle --bundles nsis --config $overlay }
        else { & cargo tauri bundle --bundles nsis --config $overlay }
        if ($LASTEXITCODE) { throw 'Tauri NSIS packaging failed.' }
    } finally { Pop-Location }
    if (!(Test-Path -LiteralPath $stockArtifact -PathType Leaf)) { throw 'Tauri NSIS artifact was not produced.' }
    $bin = (New-Item -Type Directory -Force "$outputFolder/$version").FullName
    foreach ($name in 'projectarium.exe','projectarium-desktop.exe') {
        Copy-Item -LiteralPath "target/release/$name" -Destination "$bin/$name" -Force
    }
    Copy-Item -LiteralPath $stockArtifact -Destination $setup -Force
    if ($Signed) {
        foreach ($file in $setup, "$bin/projectarium.exe", "$bin/projectarium-desktop.exe") {
            & "$PSScriptRoot/sign.ps1" -VerifyOnly -Path $file
        }
    }
    $hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path $setup -Leaf)" | Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
    Write-Host "Built $setup SHA256 $hash"
} finally {
    Remove-Item -LiteralPath $overlay -ErrorAction SilentlyContinue
    Pop-Location
}
