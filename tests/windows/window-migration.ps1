# Full native WebView2 > Tauri IPC > DPAPI backup/restore. Works only with
# the isolated debug build created in tests/windows/exit-guards.ps1.
[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
. "$PSScriptRoot/window-lab.ps1"
$work=(New-Item -ItemType Directory -Path (Join-Path $root ('.checks\runs\reinstall-'+[guid]::NewGuid().ToString('N')))).FullName
$temp=(New-Item -ItemType Directory -Path (Join-Path $work 'tmp')).FullName
$process=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -Environment @{
    TEMP=$temp
    TMP=$temp
    WEBVIEW2_USER_DATA_FOLDER=(Join-Path $work 'WebView2')
}
try {
    Get-ReinstallElement '隔离测试' | Out-Null
    Invoke-ReinstallButton '查看 Prism Studio'
    $sample=@(Get-ChildItem -LiteralPath $temp -Directory | Where-Object {$_.Name -match '^AppZeroLab-[a-f0-9]{32}$'})
    if($sample.Count -ne 1){throw 'No unique isolated native session'}
    $fixture=$sample[0].FullName
    $mock=Join-Path $fixture 'Applications\Prism Studio\remove.exe'
    if((Get-FileHash -LiteralPath $mock).Hash -ne (Get-FileHash -LiteralPath $exe).Hash){throw 'Wrong binary in native lab'}
    $src=Join-Path $fixture 'User\Local\Prism Studio\settings.ini'
    $kept=Join-Path $fixture 'original.ini'
    if([IO.File]::ReadAllText($src) -ne "[config]`nmode=2"){throw 'Unexpected fixture configuration'}
    $before=(Get-FileHash -LiteralPath $src).Hash
    Invoke-ReinstallButton '备份资料与重装保护'
    Invoke-ReinstallButton '同机重装软件' -Prefix
    Invoke-ReinstallButton '检查资料'
    Select-ReinstallSetting '选择 settings.ini'
    Invoke-ReinstallButton '确认范围'
    Invoke-ReinstallButton '创建并校验'
    Get-ReinstallElement '检查恢复' -Button | Out-Null
    $protected=@(Get-ChildItem -LiteralPath (Join-Path $fixture 'AppZero\Protection') -Filter '*.azlocal' -File)
    if($protected.Count -ne 1 -or $protected[0].Length -lt 200){throw 'No unique backup in fixture'}
    $backupHash=(Get-FileHash -LiteralPath $protected[0].FullName).Hash
    if((Get-FileHash -LiteralPath $src).Hash -ne $before){throw 'Original changed while backing up'}
    Write-Output 'PASS native WebView2 created and verified a local backup'
    # Only move the known generated .ini inside our new, unique fixture.
    foreach($relative in @('.','User','User\Local','User\Local\Prism Studio','User\Local\Prism Studio\settings.ini')){
        $item=Get-Item -LiteralPath (Join-Path $fixture $relative)
        if(($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -or !$item.FullName.StartsWith($temp+'\')){throw 'Fixture path changed'}
    }
    Move-Item -LiteralPath $src -Destination $kept
    Invoke-ReinstallButton '检查恢复'
    Invoke-ReinstallButton '验证并打开'
    Invoke-ReinstallButton '查看资料'
    Select-ReinstallSetting '选择 settings.ini'
    Invoke-ReinstallButton '恢复所选'
    Invoke-ReinstallButton '确认恢复'
    Invoke-ReinstallButton '继续核对'
    if((Get-FileHash -LiteralPath $src).Hash -ne $before){throw 'Reinstalled settings differ'}
    Write-Output 'PASS native WebView2 reopened the backup and restored byte-identical settings'
    Invoke-ReinstallButton '本机恢复记录与撤回'
    Select-ReinstallSetting '撤回 settings.ini'
    Invoke-ReinstallButton '撤回所选 · 1'
    Invoke-ReinstallButton '确认撤回'
    Invoke-ReinstallButton '完成'
    $undo=@(Get-ChildItem -LiteralPath (Split-Path -Parent $src) -Filter '*.azundo' -File)
    if((Test-Path -LiteralPath $src) -or $undo.Count -ne 1 -or (Get-FileHash -LiteralPath $undo[0].FullName).Hash -ne $before){throw 'Reversal did not retain tested bytes'}
    if((Get-FileHash -LiteralPath $kept).Hash -ne $before -or (Get-FileHash -LiteralPath $protected[0].FullName).Hash -ne $backupHash){throw 'Original or package changed'}
    Write-Output 'PASS native withdrawal kept the original, the reversible file and the intact package'
    Invoke-ReinstallButton '退出净空'
    if(!$process.WaitForExit(12000) -or $process.ExitCode -ne 0){throw 'Exit failed'}
    $keyName=$sample[0].Name.Replace('AppZeroLab-','AppZero.Test-')
    if((Test-Path -LiteralPath $fixture) -or (Test-Path -LiteralPath "HKCU:\Software\$keyName")){throw 'Native lab cleanup failed'}
    Write-Output 'PASS native reinstall fixture and registry released'
} finally {
    if(!$process.HasExited){
        try {
            $window=[Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
            foreach($label in @('取消','关闭记录','关闭','完成')){
                $byName=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$label)
                $element=$window.FindFirst($nodes,[Windows.Automation.AndCondition]::new($byName,$buttons))
                if($element -and $element.Current.IsEnabled){$element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke();Start-Sleep -Milliseconds 325}
            }
            $process.CloseMainWindow() | Out-Null
            if(!$process.WaitForExit(5000)){Write-Warning "Isolated native lab PID $($process.Id) still open"}
        } catch { Write-Warning "Verify isolated lab exit for PID $($process.Id)" }
    }
}
