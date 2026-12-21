# Exercise the English NSIS directory and completion pages. Automation is
# scoped to this child window. Never accept an unverified destination.
#Requires -Version 7.0
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class WizardControls {
    private delegate bool Visit(IntPtr hwnd, IntPtr arg);
    [DllImport("user32")] private static extern bool EnumChildWindows(IntPtr parent, Visit callback, IntPtr arg);
    [DllImport("user32")] private static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder name, int limit);
    [DllImport("user32", CharSet=CharSet.Unicode)] private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr count, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32")] private static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
    public static bool Click(IntPtr window, string label, string destination) {
        IntPtr button = IntPtr.Zero;
        bool verified = label == "Close";
        EnumChildWindows(window, (h, ignored) => {
            var name = new StringBuilder(128);
            GetClassName(h, name, name.Capacity);
            if (name.ToString() != "Edit" && name.ToString() != "Button") return true;
            var text = new StringBuilder(512);
            IntPtr result;
            SendMessageTimeout(h, 13, (IntPtr)text.Capacity, text, 2, 1000, out result);
            if (name.ToString() == "Edit" && text.ToString() == destination) verified = true;
            if (name.ToString() == "Button" && text.ToString().Replace("&","") == label && IsWindowEnabled(h)) button = h;
            return true;
        }, IntPtr.Zero);
        return verified && button != IntPtr.Zero && PostMessage(button, 0xF5, IntPtr.Zero, IntPtr.Zero);
    }
}
'@
$packages = Join-Path $PSScriptRoot '../target/packages'
$version = (Get-Content -LiteralPath "$PSScriptRoot/../desktop/tauri.conf.json" -Raw | ConvertFrom-Json).version
$setup = Get-Item -LiteralPath "$packages/Projectarium-$version-x64-setup.exe"
$expected = (Get-Content -LiteralPath "$($setup.FullName).sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -LiteralPath $setup.FullName).Hash -ne $expected) { throw 'Setup hash mismatch' }
$fixture = [IO.Directory]::CreateTempSubdirectory('pa-wizard-')
$destination = Join-Path $fixture.FullName 'App folder'
$child = $null
function Invoke-SetupButton([string]$label) {
    $deadline = [datetime]::UtcNow.AddSeconds(30)
    while ([datetime]::UtcNow -lt $deadline) {
        Start-Sleep -Milliseconds 200
        $child.Refresh()
        if ($child.HasExited) { throw "Wizard exited before $label" }
        if ($child.MainWindowHandle -eq [IntPtr]::Zero) { continue }
        if ([WizardControls]::Click($child.MainWindowHandle, $label, $destination)) { return }
    }
    throw "Could not verify destination or click $label"
}
try {
    $child = Start-Process -FilePath $setup.FullName -ArgumentList "/NOSHORTCUT /D=$destination" -WorkingDirectory $fixture.FullName -PassThru -WindowStyle Hidden
    Invoke-SetupButton Install
    Invoke-SetupButton Close
    if (!$child.WaitForExit(15000) -or $child.ExitCode -ne 0) { throw 'Setup did not finish successfully' }
    foreach ($name in 'projectarium.exe','projectarium-desktop.exe') {
        if ((Get-FileHash -LiteralPath "$destination/$name").Hash -ne (Get-FileHash -LiteralPath "$packages/$version/$name").Hash) {
            throw 'Wizard payload mismatch'
        }
    }
    Write-Host 'Native wizard installed both matching executables in the disposable folder.'
} finally {
    if ($child -and !$child.HasExited) { $child.Kill(); $child.WaitForExit() }
    if ($fixture.Parent.FullName -eq [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetTempPath()) -and
        $fixture.Name.StartsWith('pa-wizard-') -and !$fixture.LinkTarget) {
        Remove-Item -LiteralPath $fixture.FullName -Recurse -Force
    }
}
