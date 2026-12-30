# Shared UI Automation helpers scoped to one verified test binary.
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
[IO.Directory]::CreateDirectory((Join-Path $root '.checks\runs')) | Out-Null
$exe=Join-Path $root '.checks\window-lab\AppZero-lab-window.exe'
$markers=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe))
foreach($marker in @('--lab-transport','--fixture-remove','AppZeroLab-')){
    if(!$markers.Contains($marker)){throw 'This test requires the isolated native lab.'}
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$nodes=[Windows.Automation.TreeScope]::Descendants
$buttons=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Button)
function Get-ReinstallElement([string]$Name,[switch]$Button,[switch]$Prefix){
    $byName=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
    $condition=if($Button){[Windows.Automation.AndCondition]::new($byName,$buttons)}else{$byName}
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do {
        $process.Refresh()
        if($process.HasExited){throw "Lab exited looking for $Name"}
        if($process.MainWindowHandle -ne [IntPtr]::Zero){
            $window=[Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
            if($Prefix) {
                foreach($node in $window.FindAll($nodes,$buttons)){
                    if ($node.Current.IsEnabled -and $node.Current.Name.StartsWith($Name)) {return $node}
                }
            } else {
                $control=$window.FindFirst($nodes,$condition)
                if ($control -and $control.Current.IsEnabled){return $control}
            }
        }
        Start-Sleep -Milliseconds 85
    } while ($clock.Elapsed.TotalSeconds -lt 21)
    $available=$window.FindAll($nodes,$buttons) | ForEach-Object {$_.Current.Name} | Select-Object -Last 14
    throw "Lab element missing: $Name. Buttons: $($available -join ' | ')"
}
function Invoke-ReinstallButton([string]$Name,[switch]$Prefix){
    $control=Get-ReinstallElement $Name -Button -Prefix:$Prefix
    $available=$control.GetSupportedPatterns().ProgrammaticName
    if ($available -contains 'InvokePatternIdentifiers.Pattern') {
        $control.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    } elseif ($available -contains 'TogglePatternIdentifiers.Pattern') {
        $control.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
    } elseif ($available -contains 'ExpandCollapsePatternIdentifiers.Pattern') {
        # WebView2 may expose an aria-haspopup trigger as an expandable button.
        $control.GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand()
    } else {
        throw "Unavailable action for $Name ($($available -join ', '))"
    }
    Start-Sleep -Milliseconds 345
}
function Select-ReinstallSetting([string]$Name) {
    $box=Get-ReinstallElement $Name
    $toggle=$box.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern)
    if($toggle.Current.ToggleState -ne [Windows.Automation.ToggleState]::Off){throw "Preselected data: $Name"}
    $toggle.Toggle()
    Start-Sleep -Milliseconds 285
}
