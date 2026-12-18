param([int]$AppPid,[string]$Fixture,[switch]$Explorer,[switch]$Individual,[switch]$Relink,[switch]$CheckStart,[switch]$Cancel)
$ErrorActionPreference='Stop'
if ($Explorer) {
    $shell=New-Object -ComObject Shell.Application
    for($i=0;$i -lt 60;$i++){
        foreach($view in $shell.Windows()){
            if($view.Document.Folder.Self.Path -eq $Fixture){
                $view.Quit()
                return
            }
        }
        Start-Sleep -Milliseconds 100
    }
    throw 'Expected Explorer location was not opened'
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$element=[System.Windows.Automation.AutomationElement]
$scope=[System.Windows.Automation.TreeScope]
$pidFilter=[System.Windows.Automation.PropertyCondition]::new($element::ProcessIdProperty,$AppPid)
$title=if ($Relink) {'Locate moved project folder'} elseif ($Individual) {'Choose one non-Git project folder'} else {'Choose a project root'}
foreach($i in 1..60) {
    $dialog=$element::RootElement.FindAll($scope::Children,$pidFilter) | Where-Object {$_.Current.Name -eq $title} | Select-Object -First 1
    if($dialog){break}
    Start-Sleep -Milliseconds 100
}
if(!$dialog){throw 'Expected app folder picker'}
Start-Sleep -Milliseconds 400

Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class FixturePicker {
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
 public delegate bool Callback(IntPtr hwnd, IntPtr param);
 [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr h, Callback cb,IntPtr p);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h,StringBuilder s,int n);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr w,string s);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int SendMessage(IntPtr h,int msg,int n,StringBuilder s);
 [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32.dll")] public static extern IntPtr GetParent(IntPtr h);
 public static string Class(IntPtr h){var s=new StringBuilder(128); GetClassName(h,s,128);return s.ToString();}
}
"@
if ($CheckStart) {
    $leaf = Split-Path -Leaf $Fixture
    $match = [System.Windows.Automation.PropertyCondition]::new($element::NameProperty,$leaf)
    if (!$dialog.FindFirst($scope::Descendants,$match)) {throw 'Expected fixture child in initial folder view'}
}
if ($Cancel) {
    [void][FixturePicker]::SendMessage($dialog.Current.NativeWindowHandle,16,[IntPtr]::Zero,[IntPtr]::Zero)
    return
}
$edits=[Collections.Generic.List[IntPtr]]::new()
[void][FixturePicker]::EnumChildWindows($dialog.Current.NativeWindowHandle,{
    param($handle,$unused)
    if([FixturePicker]::Class($handle) -eq 'Edit' -and [FixturePicker]::IsWindowVisible($handle) -and [FixturePicker]::Class([FixturePicker]::GetParent($handle)) -eq '#32770'){
        $edits.Add($handle)
    }
    return $true
},[IntPtr]::Zero)
if($edits.Count -ne 1){throw "Expected a unique native folder field, found $($edits.Count)"}
# WM_NEXTDLGCTL, EM_SETSEL and WM_CHAR target only this process and field.
$handle=$dialog.Current.NativeWindowHandle
[void][FixturePicker]::SendMessage($handle,40,$edits[0],[IntPtr]1)
[void][FixturePicker]::SendMessage($edits[0],177,[IntPtr]0,[IntPtr](-1))
foreach($char in $Fixture.ToCharArray()){
    [void][FixturePicker]::SendMessage($edits[0],258,[IntPtr]([int]$char),[IntPtr]1)
}
Start-Sleep -Milliseconds 250
$value=[Text.StringBuilder]::new(1024)
[void][FixturePicker]::SendMessage($edits[0],13,1024,$value)
if($value.ToString() -ne $Fixture){throw 'Fixture field mismatch'}
$select=$dialog.FindAll($scope::Descendants,[System.Windows.Automation.Condition]::TrueCondition) | Where-Object {$_.Current.Name -eq 'Select Folder' -and $_.Current.ClassName -eq 'Button'} | Select-Object -First 1
if(!$select.Current.NativeWindowHandle){throw 'Expected Select Folder button'}
# BM_CLICK after validating the entire path via WM_GETTEXT.
[void][FixturePicker]::SendMessage($select.Current.NativeWindowHandle,245,[IntPtr]0,[IntPtr]0)

