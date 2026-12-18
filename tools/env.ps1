# Optional workspace-local MSVC / SDK / Rust. Never changes the global PATH.
param([switch]$ForRelease)
$LocalTools = Join-Path (Split-Path $PSScriptRoot -Parent) '.tools'
if (Test-Path -LiteralPath "$LocalTools\cargo\bin\cargo.exe") {
    $env:CARGO_HOME = "$LocalTools\cargo"
    $env:RUSTUP_HOME = "$LocalTools\rustup"
    $env:Path = "$env:CARGO_HOME\bin;$env:Path"
}
if (Test-Path -LiteralPath "$LocalTools\buildtools\VC\Tools\MSVC") {
    $VC = (Get-ChildItem "$LocalTools\buildtools\VC\Tools\MSVC" -Directory | Sort-Object Name -Descending | Select-Object -First 1).FullName
    $SDK = "$LocalTools\microsoft.windows.sdk.cpp\c"
    $SDKLib = "$LocalTools\microsoft.windows.sdk.cpp.x64\c"
    $Version = (Get-ChildItem "$SDK\Include" -Directory | Select-Object -First 1).Name
    $Inc = "$SDK\Include\$Version"
    $env:WindowsSdkDir = "$SDK\"
    $env:WindowsSDKVersion = "$Version\"
    $env:VCToolsInstallDir = "$VC\"
    $env:Path = "$VC\bin\Hostx64\x64;$SDK\bin\$Version\x64;$env:Path"
    $env:INCLUDE = "$VC\include;$Inc\ucrt;$Inc\um;$Inc\shared;$Inc\winrt;$Inc\cppwinrt"
    $env:LIB = "$VC\lib\x64;$SDKLib\ucrt\x64;$SDKLib\um\x64"
    $env:RC = "$SDK\bin\$Version\x64\rc.exe"
}
$env:CARGO_NET_RETRY = "5"
$env:CARGO_HTTP_TIMEOUT = "180"
$env:CARGO_TERM_COLOR="never"
if ($ForRelease) {
    # Keep rustc source locations useful without including the build machine's
    # user name or workspace path. Encoded flags also support spaces in paths.
    $flags = @()
    if ($env:CARGO_ENCODED_RUSTFLAGS) {
        $flags = @($env:CARGO_ENCODED_RUSTFLAGS -split [char]31)
    } elseif ($env:RUSTFLAGS) {
        $flags = @($env:RUSTFLAGS -split '\s+' | Where-Object {$_})
    }
    $flags += @('-C','target-feature=+crt-static')
    $prefixes = [ordered]@{
        user = $env:USERPROFILE
        appzero = (Split-Path $PSScriptRoot -Parent)
        cargo = $env:CARGO_HOME
        rustup = $env:RUSTUP_HOME
    }
    foreach ($prefix in $prefixes.Keys) {
        if ($prefixes[$prefix]) {
            $native = [System.IO.Path]::GetFullPath($prefixes[$prefix])
            $flags += "--remap-path-prefix=$native=/$prefix"
            $flags += "--remap-path-prefix=$($native.Replace('\','/'))=/$prefix"
        }
    }
    $env:CARGO_ENCODED_RUSTFLAGS = $flags -join [char]31
}
