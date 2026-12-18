# Build an embedded, per-user Windows Installer package using Windows SDK system tools.
# All MSI actions are standard except the type-51 ARP location property setter.
[CmdletBinding()]
param([switch]$Lab, [string]$FixtureVersion)
$ErrorActionPreference='Stop'
$root=(Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$version=(Get-Content -Raw -LiteralPath (Join-Path $root 'package.json') | ConvertFrom-Json).version
$exe=Get-Item -LiteralPath (Join-Path $root 'AppZero.exe')
if($exe.VersionInfo.ProductVersion -ne $version -or
   (Get-FileHash -LiteralPath $exe.FullName).Hash -ne (Get-FileHash -LiteralPath (Join-Path $root 'src-tauri\target\release\AppZero.exe')).Hash){
    throw 'Build the matching production AppZero.exe before packaging'
}
if($FixtureVersion){
    if(!$Lab -or $FixtureVersion -notmatch '^\d+\.\d+\.\d+$'){throw 'Only lab packages can override the version'}
    $version=$FixtureVersion
}
$flavor=if($Lab){'AppZeroSetupLab'}else{'AppZero'}
$work=if($Lab){Join-Path $root ".checks\runs\setup-010\msi-$version"}else{Join-Path $root 'out\staging\installer'}
[IO.Directory]::CreateDirectory($work)|Out-Null
# Stable identities per product version, independent of local build paths and timestamps.
function Get-SetupGuid([string]$Name) {
    $bytes=[Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes("cn.appzero.$flavor.$Name"))
    $bytes[7]=($bytes[7] -band 15) -bor 80
    $bytes[8]=($bytes[8] -band 63) -bor 128
    [Guid]::new([byte[]]$bytes[0..15]).ToString('B').ToUpperInvariant()
}
$product=Get-SetupGuid "product-$version"
$upgrade=Get-SetupGuid 'upgrade'
$title=if($Lab){'AppZero Setup Lab'}else{'AppZero 净空'}
$menuName=if($Lab){'AppZero Setup Lab'}else{'AppZero 净空'}
$desktopName=if($Lab){'AppZero Setup Lab'}else{'AppZero 净空（安装版）'}
$msi=Join-Path $work 'AppZero.msi'
$package=[Guid]::NewGuid().ToString('B').ToUpperInvariant()
$files=@(
    @{Id='AppBinary';Source='AppZero.exe';Dir='INSTALLDIR';Short='APPZERO.EXE'},
    @{Id='Notices';Source='out\staging\THIRD-PARTY-NOTICES.txt';Dir='INSTALLDIR';Short='NOTICES.TXT'},
    @{Id='Guide';Source='docs\AppZero-迁移与换盘.md';Dir='Guides';Short='MOVE.MD'},
    @{Id='Card';Source='docs\AppZero-重装核对表.html';Dir='Guides';Short='CHECK.HTM'},
    @{Id='TraceHelp';Source='docs\AppZero-跟踪组件.md';Dir='Guides';Short='TRACE.MD'}
)
function Invoke-SetupSql([string]$Sql, $Row=$null){
    $view=$db.OpenView($Sql)
    try {if($null -eq $Row){$view.Execute()}else{$view.Execute($Row)}} finally {$view.Close()}
}
$tables=@{}
function New-SetupTable([string]$Name,[string]$Schema,[string]$Key){
    $fields=$Schema.Split(',')|ForEach-Object { $_.Trim() -split ' ',2 |Select-Object -First 1 }
    $sql=$Schema -replace '(^|,)\s*(\w+) ', '$1`$2` '
    $primary=($Key.Split(',')|ForEach-Object {'`'+$_+'`'}) -join ','
    Invoke-SetupSql ('CREATE TABLE `'+$Name+'` ('+$sql+' PRIMARY KEY '+$primary+')')
    $tables[$Name]=@($fields)
}
function Add-SetupRow([string]$Table,[object[]]$Values){
    $columns=$tables[$Table]
    if($Values.Count -ne $columns.Count){throw "Wrong field count in $Table ($($Values.Count) vs $($columns.Count))"}
    $names=($columns|ForEach-Object {'`'+$_+'`'}) -join ','
    $row=$wi.CreateRecord($columns.Count)
    for($n=1;$n -le $columns.Count;$n++){
        $value=$Values[$n-1]
        if($null -eq $value){continue}
        if($value -is [int]){$row.IntegerData($n)=$value}
        elseif($value -is [IO.FileInfo]){$row.SetStream($n,$value.FullName)}
        else{$row.StringData($n)=[string]$value}
    }
    $markers=(@('?')*$columns.Count) -join ','
    Invoke-SetupSql ('INSERT INTO `'+$Table+'` ('+$names+') VALUES ('+$markers+')') $row
}
Push-Location $work
try {
    $ddf=@('.OPTION EXPLICIT','.Set Cabinet=on','.Set Compress=on','.Set CabinetNameTemplate=AppZero.cab',
       '.Set DiskDirectoryTemplate=.','.Set MaxDiskSize=0','.Set MaxCabinetSize=0','.Set CompressionType=MSZIP')
    $total=0
    foreach($f in $files){
        $path=Join-Path $root $f.Source
        Copy-Item -LiteralPath $path -Destination $f.Id -Force
        $f.Length=[int](Get-Item -LiteralPath $path).Length
        $total+=$f.Length
        $ddf+=$f.Id
    }
    $ddf|Set-Content -LiteralPath 'setup.ddf' -Encoding ascii
    makecab.exe /F setup.ddf |Out-Null
    if($LASTEXITCODE){throw 'Could not compress application files'}
    $wi=New-Object -ComObject WindowsInstaller.Installer
    $db=$wi.OpenDatabase($msi,3)
    [IO.File]::WriteAllText((Join-Path $work 'lang.idt'),"`r`n`r`n936`t_ForceCodepage`r`n",[Text.Encoding]::ASCII)
    $db.Import($work,'lang.idt')
    $summary=$db.SummaryInformation(16)
    $summary.Property(1)=936
    $summary.Property(2)='Installation Database'
    $summary.Property(3)=$title
    $summary.Property(4)='AppZero'
    $summary.Property(7)='x64;2052'
    $summary.Property(9)=$package
    $summary.Property(14)=500
    $summary.Property(15)=10
    $summary.Property(18)='AppZero Setup'
    $summary.Property(19)=2
    $summary.Persist()
    New-SetupTable Property 'Property CHAR(72) NOT NULL, Value CHAR(0) NOT NULL' Property
    $props=[ordered]@{
        ProductName=$title;ProductCode=$product;UpgradeCode=$upgrade;Manufacturer='AppZero'
        ProductVersion=$version;ProductLanguage='2052';ARPPRODUCTICON='App.ico'
        ARPNOMODIFY='1';ARPNOREPAIR='1';INSTALLLEVEL='1';REBOOT='ReallySuppress'
        SecureCustomProperties='INSTALLDIR;AZOLDER;AZNEWER';MSIRESTARTMANAGERCONTROL='DisableShutdown'
    }
    foreach($p in $props.GetEnumerator()){Add-SetupRow Property @($p.Key,$p.Value)}
    New-SetupTable Icon 'Name CHAR(72) NOT NULL, Data OBJECT NOT NULL' Name
    Add-SetupRow Icon @('App.ico',(Get-Item -LiteralPath (Join-Path $root 'src-tauri\icons\icon.ico')))
    New-SetupTable Directory 'Directory CHAR(72) NOT NULL, Directory_Parent CHAR(72), DefaultDir CHAR(255) NOT NULL' Directory
    Add-SetupRow Directory @('TARGETDIR',$null,'SourceDir')
    Add-SetupRow Directory @('LocalAppDataFolder','TARGETDIR','.')
    Add-SetupRow Directory @('UserPrograms','LocalAppDataFolder','Programs')
    Add-SetupRow Directory @('INSTALLDIR','UserPrograms',$flavor)
    Add-SetupRow Directory @('Guides','INSTALLDIR','docs')
    if($Lab){
        Add-SetupRow Directory @('DeskLab','INSTALLDIR','Desktop')
        Add-SetupRow Directory @('MenuLab','INSTALLDIR','Menu')
    }else{
        Add-SetupRow Directory @('DesktopFolder','TARGETDIR','.')
        Add-SetupRow Directory @('ProgramMenuFolder','TARGETDIR','.')
    }
    New-SetupTable Feature 'Feature CHAR(38) NOT NULL, Feature_Parent CHAR(38), Title CHAR(64), Description CHAR(255), Display SHORT, Level SHORT NOT NULL, Directory_ CHAR(72), Attributes SHORT NOT NULL' Feature
    Add-SetupRow Feature @('Core',$null,'AppZero',$null,1,1,'INSTALLDIR',16)
    Add-SetupRow Feature @('DesktopLink',$null,'Desktop',$null,2,2,$null,0)
    Add-SetupRow Feature @('MenuLink',$null,'Start menu',$null,3,2,$null,0)
    New-SetupTable FeatureComponents 'Feature_ CHAR(38) NOT NULL, Component_ CHAR(72) NOT NULL' 'Feature_,Component_'
    New-SetupTable Component 'Component CHAR(72) NOT NULL, ComponentId CHAR(38), Directory_ CHAR(72) NOT NULL, Attributes SHORT NOT NULL, Condition CHAR(255), KeyPath CHAR(72)' Component
    New-SetupTable File 'File CHAR(72) NOT NULL, Component_ CHAR(72) NOT NULL, FileName CHAR(255) NOT NULL, FileSize LONG NOT NULL, Version CHAR(72), Language CHAR(20), Attributes SHORT, Sequence SHORT NOT NULL' File
    $seq=0
    foreach($f in $files){
        $seq++
        $name=Split-Path $f.Source -Leaf
        if($name -ine $f.Short){$name=$f.Short+'|'+$name}
        $fileVersion=if($f.Id -eq 'AppBinary'){$exe.VersionInfo.FileVersion}else{$null}
        Add-SetupRow Component @($f.Id,(Get-SetupGuid $f.Id),$f.Dir,256,$null,$f.Id)
        Add-SetupRow FeatureComponents @('Core',$f.Id)
        Add-SetupRow File @($f.Id,$f.Id,$name,$f.Length,$fileVersion,$null,512,$seq)
    }
    New-SetupTable Registry 'Registry CHAR(72) NOT NULL, Root SHORT NOT NULL, Key CHAR(255) NOT NULL, Name CHAR(255), Value CHAR(0), Component_ CHAR(72) NOT NULL' Registry
    New-SetupTable Shortcut 'Shortcut CHAR(72) NOT NULL, Directory_ CHAR(72) NOT NULL, Name CHAR(128) NOT NULL, Component_ CHAR(72) NOT NULL, Target CHAR(72) NOT NULL, Arguments CHAR(255), Description CHAR(255), Hotkey SHORT, Icon_ CHAR(72), IconIndex SHORT, ShowCmd SHORT, WkDir CHAR(72)' Shortcut
    foreach($kind in @('DesktopLink','MenuLink')){
        $desk=$kind -eq 'DesktopLink'
        $dir=if($desk){if($Lab){'DeskLab'}else{'DesktopFolder'}}else{if($Lab){'MenuLab'}else{'ProgramMenuFolder'}}
        $name=if($desk){$desktopName}else{$menuName}
        Add-SetupRow Component @($kind,(Get-SetupGuid $kind),$dir,260,$null,$kind)
        Add-SetupRow Registry @($kind,1,"Software\$flavor\Setup",$kind,'#1',$kind)
        Add-SetupRow FeatureComponents @($kind,$kind)
        Add-SetupRow Shortcut @($kind,$dir,('AZLINK|'+$name),$kind,'[#AppBinary]',$null,$title,$null,$null,$null,1,'INSTALLDIR')
    }
    New-SetupTable Media 'DiskId SHORT NOT NULL, LastSequence SHORT NOT NULL, DiskPrompt CHAR(64), Cabinet CHAR(255), VolumeLabel CHAR(32), Source CHAR(72)' DiskId
    Add-SetupRow Media @(1,$seq,$null,'#AppZero.cab',$null,$null)
    $tables['_Streams']=@('Name','Data')
    Add-SetupRow _Streams @('AppZero.cab',(Get-Item -LiteralPath 'AppZero.cab'))
    New-SetupTable CustomAction 'Action CHAR(72) NOT NULL, Type SHORT NOT NULL, Source CHAR(72), Target CHAR(0)' Action
    Add-SetupRow CustomAction @('SetLocation',51,'ARPINSTALLLOCATION','[INSTALLDIR]')
    New-SetupTable Upgrade 'UpgradeCode CHAR(38) NOT NULL, VersionMin CHAR(20), VersionMax CHAR(20), Language CHAR(255), Attributes LONG NOT NULL, Remove CHAR(255), ActionProperty CHAR(72) NOT NULL' 'UpgradeCode,VersionMin,VersionMax,Language,Attributes'
    Add-SetupRow Upgrade @($upgrade,'0.0.0',$version,$null,256,$null,'AZOLDER')
    Add-SetupRow Upgrade @($upgrade,$version,$null,$null,2,$null,'AZNEWER')
    New-SetupTable LaunchCondition 'Condition CHAR(255) NOT NULL, Description CHAR(255) NOT NULL' Condition
    Add-SetupRow LaunchCondition @('NOT AZNEWER','A newer AppZero version is already installed.')
    Add-SetupRow LaunchCondition @('NOT ALLUSERS','This installer is for the current user only.')
    New-SetupTable InstallExecuteSequence 'Action CHAR(72) NOT NULL, Condition CHAR(255), Sequence SHORT' Action
    $sequence=[ordered]@{
        FindRelatedProducts=25; LaunchConditions=100; ValidateProductID=700; CostInitialize=800
        FileCost=900; CostFinalize=1000; SetLocation=1050; InstallValidate=1400; InstallInitialize=1500
        RemoveExistingProducts=1510; ProcessComponents=1600; UnpublishFeatures=1800; RemoveRegistryValues=2600
        RemoveShortcuts=3200; RemoveFiles=3500; InstallFiles=4000; CreateShortcuts=4500
        WriteRegistryValues=5000; RegisterUser=6000; RegisterProduct=6100; PublishFeatures=6300
        PublishProduct=6400; InstallFinalize=6600
    }
    foreach($a in $sequence.GetEnumerator()){
        $cond=if($a.Key -eq 'RemoveExistingProducts'){'AZOLDER AND NOT Installed'}else{$null}
        Add-SetupRow InstallExecuteSequence @($a.Key,$cond,$a.Value)
    }
    $db.Commit()
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($summary)
    [void][Runtime.InteropServices.Marshal]::FinalReleaseComObject($db)
    $summary=$null
    $db=$null
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
    $info=[ordered]@{product=$product;upgrade=$upgrade;version=$version;bytes=$total;desktop=$desktopName;menu=$menuName
        sha256=(Get-FileHash -LiteralPath $msi).Hash.ToLowerInvariant()
        appHash=(Get-FileHash -LiteralPath $exe.FullName).Hash.ToLowerInvariant()}
    $info|ConvertTo-Json|Set-Content -LiteralPath 'payload.json' -Encoding utf8
    Write-Output "Packaged $title $version ($total installed bytes)"
} catch {
    if($wi){try {$err=$wi.LastErrorRecord(); if($err){Write-Warning $err.FormatText()}}catch{}}
    throw
} finally {
    $summary=$null
    $db=$null
    $wi=$null
    [GC]::Collect()
    [GC]::WaitForPendingFinalizers()
    Pop-Location
}
