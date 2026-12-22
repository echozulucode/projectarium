#Requires -Version 5.1
# Run in an interactive, disposable Windows x64 VM or Windows Sandbox.
# Supply the expected digest independently. No package manager or downloads.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][ValidatePattern('^[0-9a-fA-F]{64}$')][string]$Sha256,
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version
)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if ([Environment]::OSVersion.Platform -ne 'Win32NT' -or ![Environment]::Is64BitOperatingSystem) {
    throw 'Windows x64 is required.'
}
if ($Setup -notmatch '^[a-zA-Z]:[\\/].+\.exe$') {
    throw 'Supply an absolute local setup executable path.'
}
$git = (Get-Command git.exe -CommandType Application -ErrorAction Stop | Select-Object -First 1).Source
$base = [IO.Path]::GetFullPath([IO.Path]::GetTempPath())
$leaf = 'pa-smoke-' + [guid]::NewGuid().ToString('N')
$fixture = Join-Path $base $leaf
$install = Join-Path $fixture 'Installed Projectarium'
$state = Join-Path $fixture 'Catalog'
$view = Join-Path $fixture 'WebView'
$profileDir = Join-Path $fixture 'Profile'
$scratch = Join-Path $fixture 'Temp'
$copy = Join-Path $fixture 'Setup.exe'
if ($install.Length -gt 210 -or $install -notmatch '^[a-zA-Z]:\\' -or (Test-Path -LiteralPath $fixture)) {
    throw 'Use a short local temporary directory.'
}

# No changes to this shell's profile, environment, working directory or PATH.
function Start-FixtureProcess([string]$File, [string]$Arguments, [switch]$Desktop) {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.UseShellExecute = $false
    $info.CreateNoWindow = !$Desktop
    $info.WorkingDirectory = $fixture
    $info.FileName = $File
    $info.Arguments = $Arguments
    $info.RedirectStandardOutput = !$Desktop
    $vars = $info.EnvironmentVariables
    foreach ($key in @($vars.Keys)) {
        if ($key -match '^(GIT_|WEBVIEW2_|PROJECTARIUM_)') { $vars.Remove($key) }
    }
    $vars['PROJECTARIUM_HOME'] = $state
    $vars['WEBVIEW2_USER_DATA_FOLDER'] = $view
    $vars['USERPROFILE'] = $profileDir
    $vars['HOME'] = $profileDir
    $vars['APPDATA'] = Join-Path $profileDir 'Roaming'
    $vars['LOCALAPPDATA'] = Join-Path $profileDir 'Local'
    $vars['TEMP'] = $scratch
    $vars['TMP'] = $scratch
    $vars['GIT_CONFIG_GLOBAL'] = 'NUL'
    $vars['GIT_CONFIG_NOSYSTEM'] = '1'
    $vars['GIT_ALLOW_PROTOCOL'] = ''
    if ($Desktop) {
        $vars['WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS'] = "--remote-debugging-port=$port --remote-debugging-address=127.0.0.1 --disable-background-networking"
    }
    return [Diagnostics.Process]::Start($info)
}

function Invoke-FixtureCommand([string]$File, [string]$Arguments) {
    $child = Start-FixtureProcess $File $Arguments
    try {
        $text = $child.StandardOutput.ReadToEndAsync()
        if (!$child.WaitForExit(90000)) {
            $child.Kill()
            throw 'Fixture command timed out.'
        }
        if ($child.ExitCode -ne 0) { throw "Fixture command failed with exit code $($child.ExitCode)." }
        return $text.GetAwaiter().GetResult().Trim()
    } finally { $child.Dispose() }
}

# Use only the temporary, loopback WebView2 endpoint. Never send a tool call
# or access a path supplied by a web page. No external browser driver needed.
function Test-EmptyLibrary([Diagnostics.Process]$Child, [int]$Port) {
    $deadline = [datetime]::UtcNow.AddSeconds(60)
    $target = $null
    $client = [Net.WebClient]::new()
    $client.Proxy = $null
    try {
        while (!$target -and [datetime]::UtcNow -lt $deadline) {
            Start-Sleep -Milliseconds 250
            $Child.Refresh()
            if ($Child.HasExited) { throw 'Desktop exited before the library appeared.' }
            if ($Child.MainWindowHandle -eq [IntPtr]::Zero) { continue }
            try {
                $pages = ConvertFrom-Json -InputObject ($client.DownloadString("http://127.0.0.1:$Port/json/list"))
            } catch [Net.WebException] { continue }
            $target = $pages | Where-Object {
                $_.type -eq 'page' -and $_.url -match '^https?://tauri\.localhost/'
            } | Select-Object -First 1
        }
    } finally { $client.Dispose() }
    if (!$target) { throw 'No installed Projectarium WebView2 window. Check WebView2 availability and debugging policy.' }
    $url = [uri]$target.webSocketDebuggerUrl
    if ($url.Scheme -ne 'ws' -or $url.Host -ne '127.0.0.1' -or $url.Port -ne $Port) {
        throw 'Unexpected debugging endpoint.'
    }
    $expression = @"
new Promise(resolve => {
  const until = Date.now() + 30000;
  function check() {
    const heading = document.querySelector('.empty h1');
    const add = document.querySelector('.empty button.primary');
    if (heading?.textContent === 'Add your first project folder' &&
        add?.innerText.trim() === 'Add a root' && add.offsetWidth && !add.disabled &&
        !document.querySelector('.card, [role=alert]')) return resolve(true);
    if (Date.now() > until) return resolve(false);
    setTimeout(check, 100);
  }
  check();
})
"@
    $request = @{ id=1; method='Runtime.evaluate'; params=@{
        expression=$expression; returnByValue=$true; awaitPromise=$true
    }} | ConvertTo-Json -Compress -Depth 4
    $socket = [Net.WebSockets.ClientWebSocket]::new()
    $timeout = [Threading.CancellationTokenSource]::new(45000)
    try {
        $socket.Options.Proxy = $null
        $token = $timeout.Token
        $null = $socket.ConnectAsync($url, $token).GetAwaiter().GetResult()
        $outgoing = [ArraySegment[byte]]::new([Text.Encoding]::UTF8.GetBytes($request))
        $null = $socket.SendAsync($outgoing, [Net.WebSockets.WebSocketMessageType]::Text, $true, $token).GetAwaiter().GetResult()
        $buffer = [byte[]]::new(65536)
        $used = 0
        do {
            $segment = [ArraySegment[byte]]::new($buffer,$used,$buffer.Length-$used)
            $part = $socket.ReceiveAsync($segment,$token).GetAwaiter().GetResult()
            $used += $part.Count
            if ($part.MessageType -ne 'Text' -or $used -ge $buffer.Length) { throw 'Unexpected webview response.' }
        } until ($part.EndOfMessage)
        $reply = ConvertFrom-Json -InputObject ([Text.Encoding]::UTF8.GetString($buffer,0,$used))
        if ($reply.id -ne 1 -or $reply.result.result.value -ne $true) { throw 'Installed UI did not show an empty, ready library.' }
    } finally {
        $socket.Dispose()
        $timeout.Dispose()
    }
}

$null = New-Item -ItemType Directory -Path $fixture
try {
    foreach ($directory in @($scratch, (Join-Path $profileDir 'Local'), (Join-Path $profileDir 'Roaming'))) {
        $null = [IO.Directory]::CreateDirectory($directory)
    }
    [IO.File]::Copy($Setup, $copy, $false)
    if ((Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash -ne $Sha256) {
        throw 'Setup does not match the trusted SHA-256. Nothing was launched.'
    }
    $gitVersion = Invoke-FixtureCommand $git '--version'
    if ($gitVersion -notmatch '^git version ') { throw 'Git for Windows is required.' }
    # NSIS consumes the rest of the command line after /D=. Leave it unquoted.
    $arp = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Projectarium'
    if (Test-Path -LiteralPath $arp) { throw 'A real Projectarium install exists. Use a fresh disposable Windows session.' }
    $null = Invoke-FixtureCommand $copy "/S /D=$install"
    if (!(Test-Path -LiteralPath (Join-Path $install '.projectarium-install') -PathType Leaf)) {
        throw 'Missing Projectarium install marker.'
    }
    $desktopExe = Join-Path $install 'projectarium-desktop.exe'
    $cli = Join-Path $install 'projectarium.exe'
    $product = [Diagnostics.FileVersionInfo]::GetVersionInfo($desktopExe)
    if ("$($product.ProductMajorPart).$($product.ProductMinorPart).$($product.ProductBuildPart)" -ne $Version) {
        throw 'Unexpected desktop product version.'
    }
    if (Test-Path -LiteralPath $state) { throw 'Setup unexpectedly initialized the catalog.' }
    $listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,0)
    $listener.Start()
    try { $port = $listener.LocalEndpoint.Port } finally { $listener.Stop() }
    $app = Start-FixtureProcess $desktopExe '' -Desktop
    try {
        Test-EmptyLibrary $app $port
        if (![IO.File]::Exists((Join-Path $state 'catalog.sqlite')) -or
            ![IO.File]::Exists((Join-Path $state 'origin.key')) -or
            ![IO.Directory]::Exists((Join-Path $view 'EBWebView'))) {
            throw 'Expected isolated catalog and WebView2 data were not created.'
        }
        foreach ($command in 'roots','search') {
            if ((Invoke-FixtureCommand $cli $command) -notmatch '^\[\s*\]$') {
                throw "Expected an empty JSON array from $command."
            }
        }
        if (!$app.CloseMainWindow() -or !$app.WaitForExit(20000) -or $app.ExitCode -ne 0) {
            throw 'Desktop did not close normally.'
        }
    } finally {
        if (!$app.HasExited) { $app.Kill(); $app.WaitForExit() }
        $app.Dispose()
    }
    $null = Invoke-FixtureCommand (Join-Path $install 'uninstall.exe') ("/S _?=$install")
    if (Test-Path -LiteralPath ($arp.Replace('$','$'))) { throw 'The test installer left a registered entry.' }
    if (!(Test-Path -LiteralPath (Join-Path $state 'catalog.sqlite') -PathType Leaf)) {
        throw 'Uninstall did not preserve the catalog.'
    }
} finally {
    # The root was newly created here. Never remove another installation or an
    # externally supplied location. WebView2 can briefly hold its files open.
    $owned = Get-Item -LiteralPath $fixture -Force
    if ($owned.Parent.FullName.TrimEnd('\') -ne $base.TrimEnd('\') -or
        $owned.Name -ne $leaf -or ($owned.Attributes -band [IO.FileAttributes]::ReparsePoint)) {
        throw 'Refusing to clean an unexpected temporary location.'
    }
    for ($attempt=0; $attempt -lt 20; $attempt++) {
        try {
            Remove-Item -LiteralPath $owned.FullName -Force -Recurse -ErrorAction Stop
            break
        } catch {
            if ($attempt -eq 19) { throw }
            Start-Sleep -Milliseconds 500
        }
    }
}
[pscustomobject]@{
    Version=$Version; SHA256=$Sha256; Git=$gitVersion
    Windows=[Environment]::OSVersion.Version.ToString(); PowerShell=$PSVersionTable.PSVersion.ToString()
    EmptyDesktop=$true; EmptyCli=$true; IsolatedCatalog=$true; IsolatedWebView=$true; GracefulExit=$true
}
