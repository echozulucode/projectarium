#Requires -Version 7.0
param([switch]$Rehearse, [switch]$Signed)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($Signed -and ($Rehearse -or $env:PROJECTARIUM_SIGNER -notmatch '^[a-fA-F0-9]{40}$' -or
    $env:PROJECTARIUM_TIMESTAMP -notmatch '^https://')) {
    throw 'Signed builds require an explicit PROJECTARIUM_SIGNER and HTTPS PROJECTARIUM_TIMESTAMP, without -Rehearse.'
}
if (!$IsWindows -or (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc' -or
    $env:CARGO_BUILD_TARGET) {
    throw 'Use the native Windows x64 MSVC toolchain without a target override.'
}
$compiler = Get-Command makensis.exe -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source
if (!$compiler) { $compiler = Join-Path $env:LOCALAPPDATA 'tauri/NSIS/makensis.exe' }
if (!(Test-Path -LiteralPath $compiler -PathType Leaf)) { throw 'Install NSIS 3 Unicode and add makensis.exe to PATH.' }

$previousConfig = $env:TAURI_CONFIG
Push-Location (Split-Path $PSScriptRoot)
try {
    $config = Get-Content desktop/tauri.conf.json -Raw | ConvertFrom-Json
    $versions = @($config.version)
    # Fixture baseline only. Both builds use this checkout and the same catalog schema.
    if ($Rehearse) { $versions = @('0.1.0', $config.version) }
    $out = (New-Item -Type Directory -Force target/packages).FullName
    if ($Signed) {
        $out = (New-Item -Type Directory -Path "target/signing-$([guid]::NewGuid())").FullName
    }
    foreach ($version in $versions) {
        if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Expected a numeric product version.' }
        $env:TAURI_CONFIG = @{version=$version} | ConvertTo-Json -Compress
        cargo build --locked --release --target-dir target -p desktop -p cli
        if ($LASTEXITCODE) { throw 'Release build failed.' }
        $bin = (New-Item -Type Directory -Force "$out/$version").FullName
        foreach ($name in 'projectarium.exe','projectarium-desktop.exe') {
            Copy-Item -LiteralPath "target/release/$name" -Destination "$bin/$name" -Force
            if ($Signed) {
                & "$PSScriptRoot/sign.ps1" -Path "$bin/$name"
            }
        }
        $info = (Get-Item -LiteralPath "$bin/projectarium-desktop.exe").VersionInfo
        if ("$($info.ProductMajorPart).$($info.ProductMinorPart).$($info.ProductBuildPart)" -ne $version) {
            throw "Wrong desktop product version $($info.ProductVersion)"
        }
        $setup = "$out/Projectarium-$version-x64-setup.exe"
        $options = @('/V2',"/DVERSION=$version","/DBIN=$bin","/DOUTPUT=$setup")
        if ($Signed) {
            $command = '"{0}\pwsh.exe" -NoProfile -File "{1}\sign.ps1" -Path "%1"' -f $PSHOME,$PSScriptRoot
            $options += "/DSIGN_COMMAND=$command"
        }
        & $compiler @options "$PSScriptRoot/windows.nsi"
        if ($LASTEXITCODE) { throw 'NSIS failed.' }
        if ($Signed) {
            & "$PSScriptRoot/sign.ps1" -Path $setup
            & "$PSScriptRoot/check-release.ps1" -Setup $setup
        }
        $hash = (Get-FileHash -LiteralPath $setup -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $(Split-Path $setup -Leaf)" | Set-Content -LiteralPath "$setup.sha256" -Encoding ascii
        Write-Host "Built $setup SHA256 $hash"
    }
} finally {
    $env:TAURI_CONFIG = $previousConfig
    Pop-Location
}
