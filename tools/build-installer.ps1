# Build the setup UI and a per-user Windows Installer payload for the current release.
[CmdletBinding()]
param([switch]$Lab)
$ErrorActionPreference='Stop'
$before=@{}
foreach($key in @('APPZERO_MSI_DIR','CARGO_ENCODED_RUSTFLAGS','TAURI_CONFIG')){
    $before[$key]=[Environment]::GetEnvironmentVariable($key)
}
Push-Location (Split-Path $PSScriptRoot -Parent)
try {
    . "$PSScriptRoot\env.ps1" -ForRelease:(!$Lab)
    $appVersion=(Get-Content -LiteralPath 'package.json' -Raw|ConvertFrom-Json).version
    if((Get-Content -LiteralPath 'src-tauri/installer/tauri.conf.json' -Raw |ConvertFrom-Json).version -ne $appVersion){throw 'Setup version differs from the application'}
    $bin=Get-Item -LiteralPath 'AppZero.exe'
    $content=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($bin.FullName))
    if(!$content.Contains('--approved-action') -or $content.Contains('--lab-transport') -or $content.Contains('AppZero-acceptance.exe')){throw 'Use the production executable'}
    pnpm.cmd setup:ui
    if($LASTEXITCODE){throw 'Failed to compile setup UI'}
    & "$PSScriptRoot\installer\new-msi.ps1" -Lab:$Lab
    $labRoot=Join-Path $PWD '.checks\runs\setup-010'
    if($Lab) {
        $env:APPZERO_MSI_DIR=Join-Path $labRoot "msi-$appVersion"
        $env:TAURI_CONFIG='{"identifier":"cn.appzero.setup.lab"}'
        $dest=Join-Path $labRoot 'AppZeroSetup-Lab.exe'
    }else{
        $env:APPZERO_MSI_DIR=Join-Path $PWD 'out\staging\installer'
        $env:TAURI_CONFIG=$null
        $dest=Join-Path $PWD 'out\AppZero-Setup-x64.exe'
    }
    $manifest=Get-Content -LiteralPath (Join-Path $env:APPZERO_MSI_DIR 'payload.json') -Raw|ConvertFrom-Json
    if ($manifest.version -ne $appVersion -or $manifest.appHash -ne (Get-FileHash $bin.FullName).Hash) {throw 'Stale setup payload'}
    Push-Location src-tauri
    try {
        if($Lab){
            cargo build --locked -p appzero-setup --features setup-lab,tauri/custom-protocol
            $target='target\debug\AppZeroSetup.exe'
        }else{
            cargo build --release --locked -p appzero-setup --features payload,tauri/custom-protocol
            $target='target\release\AppZeroSetup.exe'
        }
        if($LASTEXITCODE){throw 'Setup build failed'}
        $file=Get-Item -LiteralPath $target
        if ($file.VersionInfo.ProductVersion -ne $appVersion){throw 'Unexpected setup file version'}
        $image=[IO.File]::ReadAllBytes($file.FullName)
        $pe=[BitConverter]::ToInt32($image,60)
        if ([BitConverter]::ToUInt16($image,$pe+4) -ne 0x8664 -or [BitConverter]::ToUInt16($image,$pe+24+68) -ne 2){throw 'Unexpected installer platform'}
        $ascii=[Text.Encoding]::ASCII.GetString($image)
        if(!$ascii.Contains($manifest.sha256) -or !$ascii.Contains($manifest.product)){throw 'Setup manifest missing'}
        if(!$Lab){
            foreach($private in @('AppZero Setup Lab','{26BB950D-3874-5CD3-92A6-252E213C7502}',(Split-Path $PSScriptRoot -Parent),$env:USERPROFILE,'127.0.0.1:1420')){
                if($private -and $ascii.Contains($private,[StringComparison]::OrdinalIgnoreCase)){throw 'Development marker found in installer'}
            }
        }
        Copy-Item -LiteralPath $file.FullName -Destination $dest -Force
        if((Get-FileHash $file.FullName).Hash -ne (Get-FileHash $dest).Hash){throw 'Installer copy mismatch'}
        Write-Output "$dest ($($image.Length) bytes)"
    } finally { Pop-Location }
} finally {
    foreach($key in $before.Keys){[Environment]::SetEnvironmentVariable($key,$before[$key])}
    Pop-Location
}
