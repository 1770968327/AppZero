# Native WebView2 regression. Only a lab build with its own temporary registry,
# file system and generated inventory is accepted here.
[CmdletBinding()]
param([switch]$SkipBuild)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$dir=Join-Path $root '.checks\window-lab'
$exe=Join-Path $dir 'AppZero-lab-window.exe'
if (!$SkipBuild) {
    . "$root\tools\env.ps1"
    Push-Location "$root\src-tauri"
    try {
        cargo build --locked --features lab,tauri/custom-protocol
        if ($LASTEXITCODE) {throw 'Native lab build failed'}
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        Copy-Item -LiteralPath 'target\debug\AppZero.exe' -Destination $exe -Force
    } finally {Pop-Location}
}
$markers=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
if (!$markers.Contains('--fixture-remove') -or !$markers.Contains('AppZeroLab-') -or !$markers.Contains('--lab-transport')) {
    throw 'Not an isolated lab build'
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
function Find-LabControl([string]$Name, [switch]$Button) {
    $condition=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
    if ($Button) {
        $kind=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Button)
        $condition=[Windows.Automation.AndCondition]::new($condition,$kind)
    }
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    do {
        $app.Refresh()
        if ($app.HasExited) {throw "Premature exit while waiting for $Name"}
        if ($app.MainWindowHandle -ne [IntPtr]::Zero) {
            $window=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
            $element=$window.FindFirst([Windows.Automation.TreeScope]::Descendants,$condition)
            if ($element -and $element.Current.IsEnabled) {return $element}
        }
        Start-Sleep -Milliseconds 70
    } while ($deadline.Elapsed.TotalSeconds -lt 10)
    throw "Control not found in lab window $($app.Id): $Name"
}
function Invoke-LabButton([string]$Name) {
    $control=Find-LabControl $Name -Button
    # WebView2 exposes aria-pressed section buttons as toggles.
    $available=$control.GetSupportedPatterns().ProgrammaticName
    if ($available -contains 'InvokePatternIdentifiers.Pattern') {
        $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    } elseif ($available -contains 'TogglePatternIdentifiers.Pattern') {
        $control.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    } else {
        throw "Unsupported lab button: $Name"
    }
    Start-Sleep -Milliseconds 320
}
function Request-LabClose {
    $app.Refresh()
    if (!$app.CloseMainWindow()) {throw 'Lab window did not accept WM_CLOSE'}
    if ($app.WaitForExit(400)) {throw 'A protected operation was interrupted'}
}
$before=@(Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter 'AppZeroLab-*' | ForEach-Object Name)
$app=Start-Process -FilePath $exe -PassThru -WindowStyle Hidden -Environment @{
    WEBVIEW2_USER_DATA_FOLDER=(Join-Path $dir 'WebView2')
}
Write-Output "Temporary lab PID $($app.Id)"
Find-LabControl '隔离测试' | Out-Null
Find-LabControl '查看 Prism Studio' -Button | Out-Null
$binaryHash=(Get-FileHash -LiteralPath $exe).Hash
$sample=@(Get-ChildItem -LiteralPath $env:TEMP -Directory -Filter 'AppZeroLab-*' | Where-Object {
    if ($_.Name -in $before) {return $false}
    $mock=Join-Path $_.FullName 'Applications\Prism Studio\remove.exe'
    (Test-Path -LiteralPath $mock) -and (Get-FileHash -LiteralPath $mock).Hash -eq $binaryHash
})
if ($sample.Count -ne 1) {throw 'Missing unique test data directory'}
Invoke-LabButton '卸载 Prism Studio'
Invoke-LabButton '开始卸载'
Find-LabControl '继续卸载' -Button | Out-Null
Request-LabClose
Find-LabControl '继续卸载' -Button | Out-Null
Invoke-LabButton '取消'
Invoke-LabButton '关闭'
# A modal marks the outer live region aria-hidden until both dialogs close.
Find-LabControl '请先确认或取消当前对话框，再退出轻卸' | Out-Null
Find-LabControl '查看 Prism Studio' -Button | Out-Null
Write-Output 'PASS pending confirmation stayed open and was canceled'
Invoke-LabButton '安装跟踪'
Invoke-LabButton '手动跟踪'
Find-LabControl '结束并保存' -Button | Out-Null
Invoke-LabButton '退出轻卸'
Find-LabControl '保存并退出' -Button | Out-Null
Request-LabClose
Invoke-LabButton '取消'
Find-LabControl '结束并保存' -Button | Out-Null
Write-Output 'PASS repeated close and cancel kept the monitor running'
Request-LabClose
Invoke-LabButton '保存并退出'
if (!$app.WaitForExit(10000) -or $app.ExitCode -ne 0) {throw 'Save and exit failed'}
Write-Output 'PASS save and exit returned code 0'
$keyName=$sample[0].Name.Replace('AppZeroLab-', 'AppZero.Test-')
if ((Test-Path -LiteralPath $sample[0].FullName) -or (Test-Path -LiteralPath "HKCU:\Software\$keyName")) {
    throw 'Native exit did not release the temporary lab directory and registry'
}
Write-Output 'PASS temporary data released on exit'
