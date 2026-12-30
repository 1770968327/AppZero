# Native two-session rehearsal. Both WebView2 profiles and registry branches are
# isolated. All UIA calls target one process owned here. No system-wide input.
[CmdletBinding()]
param([switch]$AcrossVolumes)
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window-lab.ps1"
$stage=(New-Item -ItemType Directory -Path (Join-Path $root ('.checks\runs\package-'+[guid]::NewGuid().ToString('N')))).FullName
$travel=Join-Path $stage '仅带走这个包.azpack'
$key='Native-test-'+[guid]::NewGuid().ToString('N')
$desk=[Windows.Automation.AutomationElement]::RootElement
# Some PowerShell builds expose classic dialog controls as panes until
# the bundled Win32 providers are registered in this test process.
if(Test-Path -LiteralPath (Join-Path $PSHOME 'UIAutomationClientSideProviders.dll')) {
    [void]$desk.Current.ControlType
    Add-Type -AssemblyName UIAutomationClientSideProviders
    $providers=[UIAutomationClientsideProviders.UIAutomationClientSideProviders]::ClientSideProviderDescriptionTable
    [Windows.Automation.ClientSettings]::RegisterClientSideProviders($providers)
}
function Read-LabPicker {
    $kind=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ClassNameProperty,'#32770')
    $owner=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty,$process.Id)
    $condition=[Windows.Automation.AndCondition]::new($kind,$owner)
    $dlg=$desk.FindFirst([Windows.Automation.TreeScope]::Children,$condition)
    if ($dlg){return $dlg}
    $process.Refresh()
    if(!$process.HasExited -and $process.MainWindowHandle -ne [IntPtr]::Zero){
        $frame=[Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
        return $frame.FindFirst($nodes,$condition)
    }
    return $null
}
function Get-LabPickerElement([Windows.Automation.AutomationElement]$Window,[string]$ControlId) {
    $byId=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::AutomationIdProperty,$ControlId)
    return $Window.FindFirst($nodes,[Windows.Automation.AndCondition]::new($byId,$buttons))
}
function Set-LabPicker([string]$Desired) {
    if(!$Desired.StartsWith($fixture+'\') -or !(Test-Path -LiteralPath $Desired)){throw 'Dialog test must stay within the fixture'}
    $timer=[Diagnostics.Stopwatch]::StartNew()
    do {
        $window=Read-LabPicker
        if($window){break}
        Start-Sleep -Milliseconds 90
    }while($timer.Elapsed.TotalSeconds -lt 9)
    if(!$window){throw 'No Windows picker for this lab process'}
    # The shell can publish the search edit and file list before the name field.
    $isEdit=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
    $timer.Restart()
    do {
        Start-Sleep -Milliseconds 140
        $edits=$window.FindAll($nodes,$isEdit)
        $field=$edits | Where-Object {$_.Current.AutomationId -in @('1001','1152','1148') -and $_.Current.IsEnabled -and $_.GetSupportedPatterns().ProgrammaticName -contains 'ValuePatternIdentifiers.Pattern'} | Select-Object -First 1
    }while(!$field -and $timer.Elapsed.TotalSeconds -lt 8)
    if(!$field){
        $found=($edits | ForEach-Object {$_.Current.AutomationId} | Sort-Object -Unique) -join ' '
        throw "Name field not available in picker: $found"
    }
    Write-Verbose "Native input $($field.Current.AutomationId)"
    $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Desired)
    Start-Sleep -Milliseconds 230
    $btn=Get-LabPickerElement $window '1'
    if(!$btn -or !$btn.Current.IsEnabled){throw 'Selection action unavailable'}
    Write-Verbose "Native button $($btn.Current.Name) $($btn.GetSupportedPatterns().ProgrammaticName)"
    $btn.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 440
    if(Read-LabPicker){throw 'Native picker did not accept fixture path'}
}
function Set-LabPassword([string]$Label) {
    $byName=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Label)
    $kind=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Edit)
    $window=[Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
    $input=$window.FindFirst($nodes,[Windows.Automation.AndCondition]::new($byName,$kind))
    if(!$input -or !$input.Current.IsPassword){throw "No password edit: $Label"}
    $input.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($key)
    Start-Sleep -Milliseconds 180
}
foreach($step in @('source','destination')) {
    $work=(New-Item -ItemType Directory -Path (Join-Path $stage $step)).FullName
    $temp=(New-Item -ItemType Directory -Path (Join-Path $work 'tmp')).FullName
    if ($AcrossVolumes -and $step -eq 'source') {
        $osTemp=[IO.Path]::GetTempPath()
        $volume=[IO.DriveInfo]::new([IO.Path]::GetPathRoot($osTemp))
        if($volume.DriveType -ne [IO.DriveType]::Fixed -or $volume.AvailableFreeSpace -lt 1GB -or $volume.Name -eq [IO.Path]::GetPathRoot($stage)) {
            throw 'Use -AcrossVolumes only when the system temporary folder is on a separate local disk with sufficient space'
        }
        $temp=(New-Item -ItemType Directory -Path (Join-Path $osTemp ('AppZeroRehearsal-'+[guid]::NewGuid().ToString('N')))).FullName
    }
    $process=Start-Process -FilePath $exe -PassThru -WindowStyle Hidden -Environment @{
        TEMP=$temp
        TMP=$temp
        WEBVIEW2_USER_DATA_FOLDER=(Join-Path $work 'WebView2')
    }
    try {
        Get-ReinstallElement '隔离测试' | Out-Null
        Get-ReinstallElement '查看 Prism Studio' -Button | Out-Null
        $sample=@(Get-ChildItem -LiteralPath $temp -Directory | Where-Object {$_.Name -match '^AppZeroLab-[a-f0-9]{32}$'})
        if($sample.Count -ne 1){throw 'Expected a unique isolated fixture'}
        $fixture=$sample[0].FullName
        $mock=Join-Path $fixture 'Applications\Prism Studio\remove.exe'
        if((Get-FileHash -LiteralPath $mock).Hash -ne (Get-FileHash -LiteralPath $exe).Hash){throw 'Fixture does not belong to this lab binary'}
        $folder=Join-Path $fixture 'User\Local\Prism Studio'
        $note=Join-Path $folder '春日手记.txt'
        $cfg=Join-Path $folder 'settings.ini'
        $untouched=(Get-FileHash -LiteralPath $cfg).Hash
        if ($AcrossVolumes) {Write-Output "Fixture $step on $([IO.Path]::GetPathRoot($folder))"}
        if($step -eq 'source'){
            $destination=(New-Item -ItemType Directory -Path (Join-Path $fixture '保留的硬盘')).FullName
            [IO.File]::WriteAllBytes($note,[Text.Encoding]::UTF8.GetBytes('轻卸 · 两个独立用户目录之间的中文资料。'))
            $expected=(Get-FileHash -LiteralPath $note).Hash
            Invoke-ReinstallButton '查看 Prism Studio'
            Invoke-ReinstallButton '备份资料与重装保护'
            Invoke-ReinstallButton '独立加密包' -Prefix
            Invoke-ReinstallButton '检查资料'
            Select-ReinstallSetting '选择 春日手记.txt'
            Invoke-ReinstallButton '确认范围'
            Invoke-ReinstallButton '请选择不会被重装清除的位置' -Prefix
            Set-LabPicker $destination
            Set-LabPassword '设置独立密码'
            Set-LabPassword '再次输入密码'
            Invoke-ReinstallButton '创建并校验'
            Get-ReinstallElement '检查恢复' -Button | Out-Null
            $files=@(Get-ChildItem -LiteralPath $destination -File -Filter '*.azpack')
            if($files.Count -ne 1){throw 'No distinct export'}
            $sha=(Get-FileHash -LiteralPath $files[0].FullName).Hash
            Copy-Item -LiteralPath $files[0].FullName -Destination $travel
            if((Get-FileHash -LiteralPath $note).Hash -ne $expected){throw 'Backup altered the source document'}
            Write-Output 'PASS first native session wrote and verified a portable backup via the Windows folder picker'
        } else {
            if((Test-Path -LiteralPath $note) -or (Test-Path -LiteralPath $oldFixture)){throw 'Unexpected source in new session'}
            $recv=Join-Path $fixture '从旧电脑带过来的文件.azpack'
            Copy-Item -LiteralPath $travel -Destination $recv
            Invoke-ReinstallButton '搬家与备份'
            Invoke-ReinstallButton '恢复资料'
            Invoke-ReinstallButton '选择 .azpack' -Prefix
            Set-LabPicker $recv
            Set-LabPassword '迁移包密码'
            Invoke-ReinstallButton '验证并打开'
            Invoke-ReinstallButton '查看资料'
            Select-ReinstallSetting '选择 春日手记.txt'
            Invoke-ReinstallButton '恢复所选'
            Invoke-ReinstallButton '确认恢复'
            Invoke-ReinstallButton '继续核对'
            if((Get-FileHash -LiteralPath $note).Hash -ne $expected){throw 'Restored document hash mismatch'}
            if((Get-FileHash -LiteralPath $recv).Hash -ne $sha){throw 'Imported package changed'}
            Write-Output 'PASS second native session restored the selected data, source unavailable, checksums matched'
        }
        if((Get-FileHash -LiteralPath $cfg).Hash -ne $untouched){throw 'Unselected local configuration changed'}
        Invoke-ReinstallButton '退出轻卸'
        if(!$process.WaitForExit(12000) -or $process.ExitCode -ne 0){throw 'Native fixture failed to exit'}
        $oldFixture=$fixture
        $subkey=$sample[0].Name.Replace('AppZeroLab-','AppZero.Test-')
        if((Test-Path -LiteralPath $fixture) -or (Test-Path -LiteralPath "HKCU:\Software\$subkey")){throw 'Native session retained user data'}
        if ($AcrossVolumes -and $step -eq 'source' -and (Split-Path -Leaf $temp) -match '^AppZeroRehearsal-[a-f0-9]{32}$' -and
            [IO.Path]::GetFullPath((Split-Path -Parent $temp)) -eq [IO.Path]::GetFullPath($osTemp).TrimEnd('\') -and
            !(Get-ChildItem -LiteralPath $temp -Force)){
            [IO.Directory]::Delete($temp,$false)
        }
        Write-Output "PASS $step released temporary data and registry"
    } finally {
        if(!$process.HasExited){
            $picker=Read-LabPicker
            if($picker){
                $cancel=Get-LabPickerElement $picker '2'
                if($cancel){$cancel.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 1200}
            }
            $process.CloseMainWindow() | Out-Null
            if(!$process.WaitForExit(5500)){Write-Warning "Inspect isolated test process $($process.Id)"}
        }
    }
}
