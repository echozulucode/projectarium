#Requires -Version 7.4
# Offline negative checks. No SignTool run, store import or external request.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Windows required.' }
$wrapper = Join-Path $PSScriptRoot '../packaging/sign.ps1'
$fixture = [IO.Directory]::CreateTempSubdirectory('pa-sign-')
$unsigned = Join-Path $fixture.FullName 'Fixture library.dll'
$testKey = '0' * 40

function Assert-SigningRefusal {
    param(
        [string]$File, [string]$Expected, [string]$Signer, [string]$Endpoint,
        [switch]$Verify
    )
    $start = [Diagnostics.ProcessStartInfo]::new((Join-Path $PSHOME 'pwsh.exe'))
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardError = $true
    $start.RedirectStandardOutput = $true
    $start.WorkingDirectory = $fixture.FullName
    foreach ($arg in '-NoProfile', '-NonInteractive', '-File', $wrapper, '-Path', $File) {
        $start.ArgumentList.Add($arg)
    }
    if ($Verify) { $start.ArgumentList.Add('-VerifyOnly') }
    $null = $start.Environment.Remove('PROJECTARIUM_SIGNER')
    $null = $start.Environment.Remove('PROJECTARIUM_TIMESTAMP')
    if ($Signer) { $start.Environment['PROJECTARIUM_SIGNER'] = $Signer }
    if ($Endpoint) { $start.Environment['PROJECTARIUM_TIMESTAMP'] = $Endpoint }
    $start.Environment['POWERSHELL_TELEMETRY_OPTOUT'] = '1'
    $start.Environment['NO_COLOR'] = '1'
    $hash = (Get-FileHash -LiteralPath $File).Hash
    $child = [Diagnostics.Process]::Start($start)
    try {
        $errors = $child.StandardError.ReadToEndAsync()
        $out = $child.StandardOutput.ReadToEndAsync()
        if (!$child.WaitForExit(20000)) { $child.Kill(); throw 'Signing check timed out.' }
        $message = $errors.Result + $out.Result
        if ($child.ExitCode -eq 0 -or !$message.Contains($Expected)) {
            throw "Expected refusal matching '$Expected'. Received $message"
        }
    } finally { $child.Dispose() }
    if ((Get-FileHash -LiteralPath $File).Hash -ne $hash) { throw 'Rejected input changed.' }
    Write-Host "Refusal passed ($Expected)"
}

function New-EnvelopeFixture([string]$Name, [Security.Cryptography.X509Certificates.X509Certificate2]$Certificate) {
    # Deliberately incomplete SPC data with no actual file digest. This cannot
    # establish a valid executable signature. Only the envelope is signed.
    $content = [Security.Cryptography.Pkcs.ContentInfo]::new(
        [Security.Cryptography.Oid]::new('1.3.6.1.4.1.311.2.1.4'),
        [Convert]::FromHexString('30113000300D300B0609608648016503040201'))
    $cms = [Security.Cryptography.Pkcs.SignedCms]::new($content)
    $signer = [Security.Cryptography.Pkcs.CmsSigner]::new($Certificate)
    $signer.IncludeOption = 'EndCertOnly'
    $signer.DigestAlgorithm = [Security.Cryptography.Oid]::new('2.16.840.1.101.3.4.2.1')
    $cms.ComputeSignature($signer, $true)
    $blob = $cms.Encode()
    $path = Join-Path $fixture.FullName $Name
    $bytes = [IO.File]::ReadAllBytes($unsigned)
    $optional = [BitConverter]::ToInt32($bytes, 60) + 24
    $table = if ([BitConverter]::ToUInt16($bytes, $optional) -eq 0x20B) { 112 } else { 96 }
    $offset = ($bytes.Length + 7) -band (-8)
    $length = ($blob.Length + 15) -band (-8)
    $writer = [IO.BinaryWriter]::new([IO.File]::Open($path, 'CreateNew', 'Write'))
    try {
        $writer.Write($bytes)
        $writer.BaseStream.Position = $optional + $table + 32
        $writer.Write([int]$offset)
        $writer.Write([int]$length)
        $writer.BaseStream.Position = $offset
        $writer.Write([int]$length)
        $writer.Write([uint16]0x200)
        $writer.Write([uint16]2)
        $writer.Write($blob)
        $writer.BaseStream.SetLength($offset + $length)
    } finally { $writer.Dispose() }
    return $path
}

$rsa = $self = $issued = $public = $issuer = $null
try {
    Add-Type -TypeDefinition 'public sealed class OfflineFixture { }' -OutputAssembly $unsigned
    Assert-SigningRefusal $unsigned 'PROJECTARIUM_SIGNER'
    Assert-SigningRefusal $unsigned 'PROJECTARIUM_SIGNER' 'invalid'
    Assert-SigningRefusal $unsigned 'PROJECTARIUM_TIMESTAMP' $testKey
    Assert-SigningRefusal $unsigned 'PROJECTARIUM_TIMESTAMP' $testKey 'http://tsa.invalid'
    Assert-SigningRefusal $unsigned 'PROJECTARIUM_TIMESTAMP' $testKey 'https://name@tsa.invalid/'
    Assert-SigningRefusal $unsigned 'Missing embedded signature' $testKey -Verify

    # Ephemeral keys have no persistent name, trust anchor, export or store.
    $rsa = [Security.Cryptography.RSA]::Create(2048)
    $padding = [Security.Cryptography.RSASignaturePadding]::Pkcs1
    $request = [Security.Cryptography.X509Certificates.CertificateRequest]::new(
        'CN=Disposable Offline Fixture', $rsa, [Security.Cryptography.HashAlgorithmName]::SHA256, $padding)
    $now = [DateTimeOffset]::UtcNow
    $self = $request.CreateSelfSigned($now.AddMinutes(-1), $now.AddHours(1))
    $signed = New-EnvelopeFixture 'Self-issued fixture.exe' $self
    Assert-SigningRefusal $signed 'Unexpected signing certificate' $testKey -Verify
    Assert-SigningRefusal $signed 'Self-issued signing certificates' $self.Thumbprint -Verify

    $issuer = [Security.Cryptography.RSA]::Create(2048)
    $public = $request.Create(
        [Security.Cryptography.X509Certificates.X500DistinguishedName]::new('CN=Offline fixture issuer'),
        [Security.Cryptography.X509Certificates.X509SignatureGenerator]::CreateForRSA($issuer, $padding),
        $now.AddMinutes(-1), $now.AddHours(1), [byte[]]@(1))
    $issued = [Security.Cryptography.X509Certificates.RSACertificateExtensions]::CopyWithPrivateKey($public, $rsa)
    $untimed = New-EnvelopeFixture 'No timestamp.tmp' $issued
    Assert-SigningRefusal $untimed 'Missing or ambiguous RFC 3161' $issued.Thumbprint -Verify
    Write-Host 'Nine offline signing refusal checks passed. Trusted release signing remains untested.'
} finally {
    foreach ($resource in $self, $issued, $public, $issuer, $rsa) {
        if ($resource) { $resource.Dispose() }
    }
    foreach ($name in 'Fixture library.dll', 'Self-issued fixture.exe', 'No timestamp.tmp') {
        $entry = Join-Path $fixture.FullName $name
        if (Test-Path -LiteralPath $entry -PathType Leaf) { Remove-Item -LiteralPath $entry }
    }
    $fixture.Delete()
}
