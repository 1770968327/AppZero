# Requires Windows with UIAutomationClient. Exercises only the new
# process started here. No global keystrokes, mouse movements or forced exits.
[CmdletBinding()]
param(
    [string]$Binary = (Join-Path (Split-Path -Parent (Split-Path -Parent $PSScriptRoot)) 'AppZero.exe'),
    [ValidateSet('title','window','system','alt-f4','maximized','minimized','settings','early','open-package','running-package')]
    [string[]]$Cases = @('title','window','system','alt-f4','maximized','minimized','settings','early','open-package','running-package')
)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
if (!('AppZeroWindowTest' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class AppZeroWindowTest {
    [DllImport("user32.dll", SetLastError=true)]
    public static extern bool PostMessageW(IntPtr hwnd, uint msg, UIntPtr wp, IntPtr lp);
    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")]
    public static extern bool IsZoomed(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hwnd);
    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();
}
'@
}
function Get-TestWindowHandle([System.Diagnostics.Process]$App) {
    $App.Refresh()
    if ($App.HasExited) { throw 'The process exited before the close test' }
    $hwnd=$App.MainWindowHandle
    if ($hwnd -ne [IntPtr]::Zero) {
        # The single-instance plugin briefly creates its own IPC window.
        # Close only the actual user-facing window, even in the startup test.
        if (!$App.MainWindowTitle.StartsWith('AppZero ')) {return [IntPtr]::Zero}
        [uint32]$owner=0
        [void][AppZeroWindowTest]::GetWindowThreadProcessId($hwnd,[ref]$owner)
        if ($owner -ne $App.Id) { throw 'Unexpected window owner' }
    }
    return $hwnd
}
function Get-TestButton([System.Diagnostics.Process]$App, [string]$ClassName) {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty,$ClassName)
    do {
        $hwnd=Get-TestWindowHandle $App
        if ($hwnd -ne [IntPtr]::Zero) {
            $root=[Windows.Automation.AutomationElement]::FromHandle($hwnd)
            $result=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if ($result -and $result.Current.IsEnabled) { return $result }
        }
        Start-Sleep -Milliseconds 85
    } while ($timer.Elapsed.TotalSeconds -lt 12)
    throw "No enabled button $ClassName"
}
function Send-TestMessage([System.Diagnostics.Process]$App, [uint32]$Msg, [uint32]$Key, [int]$Bits=0) {
    $hwnd=Get-TestWindowHandle $App
    if ($hwnd -eq [IntPtr]::Zero -or ![AppZeroWindowTest]::PostMessageW($hwnd,$Msg,[UIntPtr]::new($Key),[IntPtr]::new($Bits))) {
        throw 'Cannot send window message to test process'
    }
}
function Invoke-TestButton([Windows.Automation.AutomationElement]$Button) {
    $Button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Test-OpenMigrationPackage([System.Diagnostics.Process]$App, [string]$File) {
    $picker=Get-TestButton $App 'azt-picker'
    if (!$picker.Current.Name.Contains([IO.Path]::GetFileName($File))) {throw 'Selected file differs from the sample'}
    $frame=[Windows.Automation.AutomationElement]::FromHandle((Get-TestWindowHandle $App))
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'迁移包密码')
    $editType=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
    $edit=$frame.FindFirst([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.AndCondition]::new($condition,$editType))
    if (!$edit -or !$edit.Current.IsPassword) {throw 'No protected migration password field'}
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'验证并打开')
    $verify=$frame.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
    if (!$verify -or $verify.Current.IsEnabled) {throw 'An external .azpack should wait for a password'}
}
$exe=(Get-Item -LiteralPath $Binary).FullName
if ((Get-Item -LiteralPath $exe).VersionInfo.ProductName -ne 'AppZero') {throw 'Expected the AppZero executable'}
foreach ($case in $Cases) {
    if (Get-Process -Name AppZero -ErrorAction SilentlyContinue) {throw 'An existing AppZero is running. Test skipped.'}
    $launch=@{FilePath=$exe;PassThru=$true;WindowStyle='Hidden'}
    if ($case -in @('open-package','running-package')) {
        $file=(Get-Item -LiteralPath (Join-Path $PSScriptRoot '..\..\out\staging\AppZero-迁移演练.azpack')).FullName
        $originalHash=(Get-FileHash -LiteralPath $file).Hash
        if($case -eq 'open-package') { $launch.ArgumentList=@('--inspect',('"'+$file+'"')) }
    }
    $app=Start-Process @launch
    try {
    $boot=[Diagnostics.Stopwatch]::StartNew()
    if ($case -eq 'early') {
        while ((Get-TestWindowHandle $app) -eq [IntPtr]::Zero) {
            if ($boot.Elapsed.TotalSeconds -gt 12) {throw 'No top-level window'}
            Start-Sleep -Milliseconds 15
        }
    } else {
        $button=Get-TestButton $app 'win-btn close-win'
        Start-Sleep -Milliseconds 300
        if ($case -eq 'maximized' -or $case -eq 'minimized') {
            if ($case -eq 'maximized') {Send-TestMessage $app 0x0112 0xf030}
            else {Send-TestMessage $app 0x0112 0xf020}
            Start-Sleep -Milliseconds 410
            $hwnd=Get-TestWindowHandle $app
            if ($case -eq 'minimized' -and ![AppZeroWindowTest]::IsIconic($hwnd)) {throw 'Minimize failed'}
            if ($case -eq 'maximized' -and ![AppZeroWindowTest]::IsZoomed($hwnd)) {throw 'Maximize failed'}
        }
        if ($case -eq 'settings') {
            $root=[Windows.Automation.AutomationElement]::FromHandle((Get-TestWindowHandle $app))
            $nav=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'偏好设置')
            $link=$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$nav)
            if (!$link -or $link.Current.ClassName -ne 'nav-btn') {throw 'Expected the settings navigation button'}
            Invoke-TestButton $link
            Start-Sleep -Milliseconds 650
            $type=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'界面字体')
            if(!$root.FindFirst([Windows.Automation.TreeScope]::Descendants,$type)){throw 'Settings page not loaded'}
        }
        if ($case -in @('open-package','running-package')) {
            if($case -eq 'running-package') {
                $secondary=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -ArgumentList @('--inspect',('"'+$file+'"'))
                if(!$secondary.WaitForExit(5000) -or $secondary.ExitCode){throw 'Single instance delivery failed'}
            }
            Test-OpenMigrationPackage $app $file
            $button=Get-TestButton $app 'win-btn close-win'
        }
        if ($case -eq 'alt-f4') {
            $hwnd=Get-TestWindowHandle $app
            if ([AppZeroWindowTest]::GetForegroundWindow() -ne $hwnd) {
                # A second launch uses the shipping single-instance handler
                # to activate this window without sending global input.
                $secondary=Start-Process -FilePath $exe -PassThru -WindowStyle Hidden
                if (!$secondary.WaitForExit(4000) -or $secondary.ExitCode) {throw 'Second launch was not handled'}
                Start-Sleep -Milliseconds 220
            }
        }
    }
    $webViews=@(Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) AND Name='msedgewebview2.exe'" | ForEach-Object {Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue})
    $timer=[Diagnostics.Stopwatch]::StartNew()
    switch ($case) {
        'system' {Send-TestMessage $app 0x0112 0xf060}
        'alt-f4' {
            if ([AppZeroWindowTest]::GetForegroundWindow() -ne (Get-TestWindowHandle $app)) {
                if ($app.CloseMainWindow()) { [void]$app.WaitForExit(3000) }
                throw 'Alt+F4 test requires foreground. No keystrokes were sent.'
            }
            # WM_SYSKEYDOWN, VK_F4, scan code 0x3e with the ALT context bit.
            Send-TestMessage $app 0x0104 0x73 0x203e0001
        }
        {$_ -in @('window','early','minimized')} {
            if (!$app.CloseMainWindow()) {throw 'Normal close was not posted'}
        }
        default {Invoke-TestButton $button}
    }
    if (!$app.WaitForExit(6000)) {throw "AppZero did not exit via $case (PID $($app.Id))"}
    $elapsed=$timer.ElapsedMilliseconds
    if ($app.ExitCode -ne 0) {throw "Abnormal exit via $case ($($app.ExitCode))"}
    foreach ($web in $webViews) {
        if (!$web.WaitForExit(6000)) {throw "WebView2 is still running after $case"}
    }
    if ($case -in @('open-package','running-package') -and (Get-FileHash -LiteralPath $file).Hash -ne $originalHash) {throw 'Sample changed'}
    [PSCustomObject]@{Case=$case;Pid=$app.Id;ExitCode=$app.ExitCode;ExitMs=$elapsed;WebViewHostsExited=$webViews.Count}
    } finally {
        if (!$app.HasExited -and (Get-TestWindowHandle $app) -ne [IntPtr]::Zero) {
            if($app.CloseMainWindow()) { [void]$app.WaitForExit(5000) }
        }
    }
}
