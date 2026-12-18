# Full UI Automation over a test-only setup package.
# The product code, upgrade family, shortcuts and installation location are isolated.
[CmdletBinding()]
param([switch]$SkipBuild,[switch]$Upgrade)
$ErrorActionPreference='Stop'
$root=Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
if(!$SkipBuild){& "$root\tools\build-installer.ps1" -Lab}
$base=Join-Path $root '.checks\runs\setup-010'
$build=Join-Path $base 'AppZeroSetup-Lab.exe'
$version=(Get-Content -LiteralPath "$root\package.json" -Raw|ConvertFrom-Json).version
$manifest=Get-Content -LiteralPath "$base\msi-$version\payload.json" -Raw|ConvertFrom-Json
$family='{26BB950D-3874-5CD3-92A6-252E213C7502}'
$binary=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($build))
if($manifest.upgrade -ne $family -or !$binary.Contains('AppZero Setup Lab') -or !$binary.Contains($manifest.sha256) -or $binary.Contains('{FA2A8983-BD79-5C84-9483-6D9C1636A8F5}')){throw 'Isolated setup required'}
$work=(New-Item -ItemType Directory -Path (Join-Path $base ('test-'+[Guid]::NewGuid().ToString('N')))).FullName
Write-Output $work
$exe=Join-Path $work 'AppZeroSetup-Lab.exe'
Copy-Item -LiteralPath $build -Destination $exe
$target=Join-Path $work '演练 目录\AppZero'
$program=Join-Path $target 'AppZero.exe'
$wi=New-Object -ComObject WindowsInstaller.Installer
$wsh=New-Object -ComObject WScript.Shell
$products=@($manifest.product)
if($Upgrade){
    & "$root\tools\installer\new-msi.ps1" -Lab -FixtureVersion '0.9.1'
    $old=Get-Content -LiteralPath "$base\msi-0.9.1\payload.json" -Raw |ConvertFrom-Json
    if($old.upgrade -ne $family){throw 'Unexpected upgrade family'}
    $products+=$old.product
}
if (@($wi.RelatedProducts($family)).Count -ne 0){throw 'A lab product was already registered'}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
function Wait-SetupControl([string]$Name,[switch]$Button,[int]$Seconds=18){
    $deadline=[Diagnostics.Stopwatch]::StartNew()
    $filter=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
    if($Button){
        $buttonType=[Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Button)
        $filter=[Windows.Automation.AndCondition]::new($filter,$buttonType)
    }
    do {
        $app.Refresh()
        if($app.HasExited){throw "Setup exited early with code $($app.ExitCode)"}
        if($app.MainWindowHandle -ne [IntPtr]::Zero){
            $win=[Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
            $control=$win.FindFirst([Windows.Automation.TreeScope]::Descendants,$filter)
            if($control -and $control.Current.IsEnabled){return $control}
        }
        Start-Sleep -Milliseconds 80
    }while($deadline.Elapsed.TotalSeconds -lt $Seconds)
    if($win){
        $text=$win.FindAll([Windows.Automation.TreeScope]::Descendants,[Windows.Automation.Condition]::TrueCondition) | ForEach-Object {$_.Current.Name} |Where-Object {$_}
        throw "Missing $Name in lab. $($text -join ' | ')"
    }
    throw "No setup window for $Name"
}
function Invoke-SetupControl([string]$Name){
    $item=Wait-SetupControl -Name $Name -Button
    $item.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Start-Sleep -Milliseconds 350
}
function Start-SetupTest {
    $script:app=Start-Process -FilePath $exe -WorkingDirectory $work -WindowStyle Hidden -PassThru -Environment @{WEBVIEW2_USER_DATA_FOLDER=(Join-Path $work 'WebView2')}
    Wait-SetupControl '隔离演练'|Out-Null
}
function Close-SetupTest {
    Invoke-SetupControl '关闭'
    if(!$app.WaitForExit(10000) -or $app.ExitCode){throw 'Setup did not close normally'}
}
function Confirm-SetupFiles {
    $installed=$wi.ProductInfo($manifest.product,'InstallLocation')
    if($installed.TrimEnd('\') -ne $target -or (Get-FileHash -LiteralPath $program).Hash -ne $manifest.appHash){throw 'Unexpected installed path or binary'}
    $links=@(Get-ChildItem -LiteralPath $target -Filter '*.lnk' -Recurse -File)
    $expected=if($Upgrade){1}else{2}
    if($links.Count -ne $expected){throw "Wrong lab shortcut count $($links.Count)"}
    foreach($link in $links) {
        $ref=$wsh.CreateShortcut($link.FullName)
        if ($ref.TargetPath -ne $program -or $ref.WorkingDirectory.TrimEnd('\') -ne $target){throw 'Incorrect shortcut'}
    }
    if(!(Test-Path -LiteralPath "$target\docs\AppZero-重装核对表.html")){throw 'Missing offline checklist'}
}
$script:app=$null
try{
    if ($Upgrade) {
        $msi="$base\msi-0.9.1\AppZero.msi"
        $p=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList "/i `"$msi`" INSTALLDIR=`"$target`" ADDLOCAL=Core,MenuLink /qn /norestart /l*v `"$work\older.log`"" -WindowStyle Hidden -Wait -PassThru
        if($p.ExitCode){throw "Fixture installation failed ($($p.ExitCode))"}
        Start-SetupTest
        Invoke-SetupControl '立即更新'
        Wait-SetupControl '更新完成' |Out-Null
        if($wi.ProductState($old.product) -eq 5){throw 'Older fixture still registered'}
    }else{
        Start-SetupTest
        Invoke-SetupControl '切换深色'
        Invoke-SetupControl '切换浅色'
        Invoke-SetupControl '立即安装'
        Wait-SetupControl '安装完成' |Out-Null
    }
    Confirm-SetupFiles
    Close-SetupTest
    Write-Output 'PASS actual setup UI, install or upgrade, program digest, location, shortcuts and offline checklist'
    $sentinel=Join-Path $target '用户新增.txt'
    [IO.File]::WriteAllText($sentinel,'keep')
    Start-SetupTest
    $handle=[IO.File]::Open($program,'Open','Read','None')
    try {
        Invoke-SetupControl '修复安装'
        Wait-SetupControl '刷新' -Button|Out-Null
    }finally{$handle.Dispose()}
    # Move only the deliberately installed fixture to exercise repair of a missing file.
    if ((Resolve-Path -LiteralPath $program).Path -ne "$work\演练 目录\AppZero\AppZero.exe"){throw 'Not the installed sample'}
    Move-Item -LiteralPath $program -Destination (Join-Path $work 'damaged-file.exe')
    Invoke-SetupControl '修复安装'
    Wait-SetupControl '修复完成'|Out-Null
    Confirm-SetupFiles
    Close-SetupTest
    Write-Output 'PASS locked-file warning, retry and missing-file repair'
    Start-SetupTest
    Invoke-SetupControl '卸载'
    Invoke-SetupControl '返回'
    Invoke-SetupControl '卸载'
    Invoke-SetupControl '确认卸载'
    Wait-SetupControl '卸载完成'|Out-Null
    Close-SetupTest
    if(@($wi.RelatedProducts($family)).Count -ne 0 -or (Test-Path -LiteralPath $program) -or
       (Get-ChildItem -LiteralPath $target -File -Recurse -Filter '*.lnk') -or
       [IO.File]::ReadAllText($sentinel) -ne 'keep'){throw 'Uninstall did not respect file ownership'}
    Write-Output 'PASS confirmation, uninstall, unrelated data retained and both test shortcuts removed'
} finally {
    if ($app -and !$app.HasExited){[void]$app.CloseMainWindow();[void]$app.WaitForExit(10000)}
    foreach($id in $products){
        if ($wi.ProductState($id) -eq 5 -and $wi.ProductInfo($id,'InstallLocation').TrimEnd('\') -eq $target) {
            $cleanup=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList "/x $id /qn /norestart /l*v `"$work\remove-$id.log`"" -Wait -PassThru -WindowStyle Hidden
            if($cleanup.ExitCode){throw "Unable to remove isolated fixture $id"}
        }
    }
}
