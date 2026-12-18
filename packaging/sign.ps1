#Requires -Version 7.4
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateNotNullOrEmpty()][string]$Path,
    [switch]$VerifyOnly
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows) { throw 'Authenticode release checks require Windows.' }
$pin = $env:PROJECTARIUM_SIGNER
if ($pin -cnotmatch '\A[0-9a-fA-F]{40}\z') {
    throw 'PROJECTARIUM_SIGNER must be one exact 40-hex certificate thumbprint.'
}
if (!$VerifyOnly) {
    $service = $env:PROJECTARIUM_TIMESTAMP
    $uri = $null
    if ([string]::IsNullOrWhiteSpace($service) -or
        ![Uri]::TryCreate([string]$service, [UriKind]::Absolute, [ref]$uri) -or
        $uri.Scheme -ne 'https' -or !$uri.Host -or $uri.UserInfo -or $uri.Fragment -or
        $service -match '[\s\\"]') {
        throw 'PROJECTARIUM_TIMESTAMP must be an absolute HTTPS RFC 3161 URL without credentials or fragment.'
    }
}

$target = [IO.Path]::GetFullPath($Path, $PWD.ProviderPath)
if ($target -notmatch '^[A-Za-z]:\\[^:]+$' -or $target.IndexOfAny([char[]]'*?') -ge 0) {
    throw 'Expected a local file, without wildcard or stream syntax.'
}
$file = Get-Item -LiteralPath $target -Force
if ($file.PSIsContainer -or $file.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
    throw 'Expected an ordinary release file.'
}

function Find-ProjectariumSignTool {
    # Never execute a tool supplied alongside a package or from the working directory.
    $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin'
    $tool = Get-ChildItem -Path "$kits\*\x64\signtool.exe" -File |
        Where-Object { $_.Directory.Parent.Name -match '^\d+\.\d+\.\d+\.\d+$' } |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending |
        Select-Object -First 1 -ExpandProperty FullName
    if (!$tool) { throw 'The x64 Windows SDK SignTool is required.' }
    return $tool
}

function Read-ProjectariumSignature([IO.Stream]$Stream) {
    $pe = [Reflection.PortableExecutable.PEReader]::new(
        $Stream, [Reflection.PortableExecutable.PEStreamOptions]::LeaveOpen)
    try {
        $entry = $pe.PEHeaders.PEHeader.CertificateTableDirectory
        # Unlike the other PE directories, the certificate table uses a file offset.
        $offset = [long]$entry.RelativeVirtualAddress
        if ($entry.Size -eq 0 -and $offset -eq 0) { return $null }
        if ($offset -le 0 -or $offset % 8 -or $entry.Size -lt 9 -or
            $entry.Size -gt 8MB -or $offset + $entry.Size -ne $Stream.Length) {
            throw 'Invalid PE certificate directory.'
        }
        $Stream.Position = $offset
        $reader = [IO.BinaryReader]::new($Stream, [Text.Encoding]::UTF8, $true)
        try {
            $length = $reader.ReadUInt32()
            if ($length -ne $entry.Size -or $reader.ReadUInt16() -ne 0x200 -or
                $reader.ReadUInt16() -ne 2) {
                throw 'Expected exactly one WIN_CERTIFICATE containing signed data.'
            }
            $cms = [Security.Cryptography.Pkcs.SignedCms]::new()
            $cms.Decode($reader.ReadBytes($length - 8))
            return $cms
        } finally { $reader.Dispose() }
    } finally { $pe.Dispose() }
}

function Assert-ProjectariumSignature([string]$Artifact) {
    # Deny ordinary replacement or writes throughout both independent checks.
    $stream = [IO.File]::OpenRead($Artifact)
    try {
        $cms = Read-ProjectariumSignature $stream
        if ($null -eq $cms) { throw 'Missing embedded signature.' }
        if ($cms.SignerInfos.Count -ne 1 -or $cms.ContentInfo.ContentType.Value -ne '1.3.6.1.4.1.311.2.1.4') {
            throw 'A single Authenticode signature is required.'
        }
        $signer = $cms.SignerInfos[0]
        $leaf = $signer.Certificate
        if (!$leaf -or $leaf.Thumbprint -ne $pin) { throw 'Unexpected signing certificate.' }
        if ($leaf.Subject -eq $leaf.Issuer) { throw 'Self-issued signing certificates are not accepted.' }

        $sha256 = '2.16.840.1.101.3.4.2.1'
        $content = [System.Formats.Asn1.AsnReader]::new(
            [ReadOnlyMemory[byte]]::new($cms.ContentInfo.Content),
            [System.Formats.Asn1.AsnEncodingRules]::DER,
            [System.Formats.Asn1.AsnReaderOptions]::new())
        $spc = $content.ReadSequence()
        $null = $spc.ReadEncodedValue()
        $fileDigest = $spc.ReadSequence().ReadSequence().ReadObjectIdentifier()
        if ($fileDigest -ne $sha256 -or $signer.DigestAlgorithm.Value -ne $sha256) {
            throw 'The file and signer must use SHA-256.'
        }
        $attrs = $signer.UnsignedAttributes
        if ($attrs.Count -ne 1 -or $attrs[0].Oid.Value -ne '1.3.6.1.4.1.311.3.3.1' -or
            $attrs[0].Values.Count -ne 1) { throw 'Missing or ambiguous RFC 3161 timestamp.' }
        $raw = $attrs[0].Values[0].RawData
        $token = $null
        $used = 0
        $tsa = $null
        if (![Security.Cryptography.Pkcs.Rfc3161TimestampToken]::TryDecode(
                [ReadOnlyMemory[byte]]::new($raw), [ref]$token, [ref]$used) -or
            $used -ne $raw.Length -or $token.TokenInfo.HashAlgorithmId.Value -ne $sha256 -or
            !$token.VerifySignatureForSignerInfo($signer, [ref]$tsa, $null)) {
            throw 'Invalid or unbound SHA-256 timestamp.'
        }
        # SignTool and Windows must also trust the actual file, signer and timestamp.
        # /sha1 selects a certificate thumbprint. File and timestamp digests are SHA-256.
        $tool = Find-ProjectariumSignTool
        & $tool verify /pa /all /tw /sha1 $pin /u 1.3.6.1.5.5.7.3.3 /q $Artifact
        if ($LASTEXITCODE -ne 0) { throw 'SignTool rejected the Authenticode or timestamp trust chain.' }
        $verified = Get-AuthenticodeSignature -LiteralPath $Artifact
        if ($verified.Status -ne 'Valid' -or $verified.SignatureType -ne 'Authenticode' -or
            !$verified.SignerCertificate -or $verified.SignerCertificate.Thumbprint -ne $pin -or
            !$verified.TimeStamperCertificate -or $verified.TimeStamperCertificate.Thumbprint -ne $tsa.Thumbprint) {
            throw 'Windows did not validate the exact embedded signer and timestamp.'
        }
    } finally { $stream.Dispose() }
}

if ($VerifyOnly) {
    Assert-ProjectariumSignature $target
} else {
    $inputFile = [IO.File]::OpenRead($target)
    try {
        if ($null -ne (Read-ProjectariumSignature $inputFile)) { throw 'Refusing to replace an existing signature.' }
    } finally { $inputFile.Dispose() }

    $tool = Find-ProjectariumSignTool
    $stage = Join-Path $file.DirectoryName ("projectarium-sign-" + [Guid]::NewGuid().ToString('N') + ".exe")
    [IO.File]::Copy($target, $stage, $false)
    try {
        # CurrentUser\My only. No /a, /sm, PFX or command-line secret.
        & $tool sign /s My /sha1 $pin /u 1.3.6.1.5.5.7.3.3 /fd SHA256 /tr $service /td SHA256 /q $stage
        if ($LASTEXITCODE -ne 0) { throw 'SignTool signing failed or returned a warning.' }
        Assert-ProjectariumSignature $stage
        [IO.File]::Move($stage, $target, $true)
    } finally {
        if ([IO.File]::Exists($stage)) { [IO.File]::Delete($stage) }
    }
}
Write-Host 'Verified one pinned SHA-256 Authenticode signature and RFC 3161 timestamp.'
