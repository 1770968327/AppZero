# Build the portable application. Run with PowerShell 7 on Windows x64.
[CmdletBinding()]
param([switch]$SkipInstall)
$ErrorActionPreference='Stop'
$originalFlags=$env:CARGO_ENCODED_RUSTFLAGS
$originalPin=$env:APPZERO_TRACE_SHA256
$originalSize=$env:APPZERO_TRACE_SIZE
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    . "$PSScriptRoot\env.ps1" -ForRelease
    if (-not $SkipInstall) {
        pnpm.cmd install --frozen-lockfile
        if ($LASTEXITCODE) {throw 'pnpm install failed'}
    }
    $sourceDigest = node tools/release-version.mjs prepare
    if ($LASTEXITCODE -or $sourceDigest -notmatch '^[a-f0-9]{64}$') {throw 'Release version preparation failed'}
    # This sidecar is distributed separately. Embed the exact hash in the main program.
    Push-Location src-tauri
    try {
        cargo build --locked --release --package appzero-trace --bin AppZeroTrace
        if ($LASTEXITCODE) {throw 'Optional service build failed'}
    } finally {Pop-Location}
    $trace = Get-Item -LiteralPath 'src-tauri\target\release\AppZeroTrace.exe'
    $env:APPZERO_TRACE_SHA256=(Get-FileHash -LiteralPath $trace.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
    $env:APPZERO_TRACE_SIZE=[string]$trace.Length
    $traceBytes=[IO.File]::ReadAllBytes($trace.FullName)
    $tracePe=[BitConverter]::ToInt32($traceBytes,60)
    if ([BitConverter]::ToUInt16($traceBytes,$tracePe+4) -ne 0x8664 -or [BitConverter]::ToUInt16($traceBytes,$tracePe+24+68) -ne 2) {throw 'Wrong component PE target'}
    $traceAscii=[Text.Encoding]::ASCII.GetString($traceBytes)
    pnpm.cmd exec tauri build --no-bundle --config src-tauri/tauri.production.conf.json -- --locked
    if ($LASTEXITCODE) {throw 'AppZero release build failed'}
    $file = Get-Item -LiteralPath 'src-tauri\target\release\AppZero.exe'
    $config = Get-Content -LiteralPath 'src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json
    if (($file.VersionInfo.ProductVersion -ne $config.version) -or ($file.VersionInfo.ProductName -ne 'AppZero')) {
        throw 'Unexpected executable version information'
    }
    $bytes = [System.IO.File]::ReadAllBytes($file.FullName)
    $pe = [System.BitConverter]::ToInt32($bytes,60)
    if ([System.BitConverter]::ToUInt16($bytes,$pe+4) -ne 0x8664) {throw 'Not an x64 executable'}
    if ([System.BitConverter]::ToUInt16($bytes,$pe+24+68) -ne 2) {throw 'Not a GUI executable'}
    $ascii = [System.Text.Encoding]::ASCII.GetString($bytes)
    if (-not $ascii.Contains($env:APPZERO_TRACE_SHA256)) {throw 'The production app does not contain the component hash'}
    if ($trace.VersionInfo.ProductName -ne 'AppZero Trace' -or $trace.VersionInfo.ProductVersion -notin @($config.version,($config.version+'.0'))) {throw 'Component version differs from the app'}
    foreach ($testOnly in @('--lab-transport','--fixture-setup','--fixture-remove','AppZero-acceptance.exe','AppZeroLab-','127.0.0.1:1420','native-drop','trace_draft_test')) {
        if ($ascii.Contains($testOnly) -or $traceAscii.Contains($testOnly)) {throw "Development marker present in binary: $testOnly"}
    }
    foreach($root in @($PWD.Path,$env:USERPROFILE)) {
        if ($root -and ($ascii.Contains($root,[StringComparison]::OrdinalIgnoreCase) -or $traceAscii.Contains($root,[StringComparison]::OrdinalIgnoreCase))) {throw 'Found a private build path in the executable'}
    }
    if (-not $ascii.Contains('--approved-action')) {throw 'Missing production entry point'}
    node tools/notices.mjs
    if ($LASTEXITCODE) {throw 'Could not collect third-party notices'}
    $dest = Join-Path $PWD 'AppZero.exe'
    if (Get-Process -Name AppZero -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $dest }) {
        throw 'AppZero.exe is open. Exit it before updating the portable build.'
    }
    node tools/release-version.mjs check $sourceDigest
    if ($LASTEXITCODE) {throw 'Release inputs changed during the build'}
    Copy-Item -LiteralPath $trace.FullName -Destination 'out\staging\AppZeroTrace.exe' -Force
    if ((Get-FileHash -LiteralPath 'out\staging\AppZeroTrace.exe' -Algorithm SHA256).Hash -ne $env:APPZERO_TRACE_SHA256) {throw 'Component copy differs'}
    Copy-Item -LiteralPath $file.FullName -Destination 'AppZero.exe' -Force
    $hash = (Get-FileHash -LiteralPath AppZero.exe -Algorithm SHA256).Hash
    if ($hash -ne (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash) {throw 'Binary copy differs'}
    node tools/release-version.mjs record $sourceDigest
    if ($LASTEXITCODE) {throw 'Could not record the published version'}
    Write-Output "AppZeroTrace $($config.version) / x64 / $($trace.Length) bytes / SHA-256 $env:APPZERO_TRACE_SHA256"
    Write-Output "AppZero $($config.version) / x64 / $($file.Length) bytes / SHA-256 $hash"
} finally {
    $env:APPZERO_TRACE_SHA256=$originalPin
    $env:APPZERO_TRACE_SIZE=$originalSize
    $env:CARGO_ENCODED_RUSTFLAGS=$originalFlags
    Pop-Location
}
