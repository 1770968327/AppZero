# Prepare a checked set of public downloads. No Git credentials or network access required.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    node tools/release-version.mjs check
    if ($LASTEXITCODE) { throw 'Build the current revision before preparing a release' }
    & "$PSScriptRoot\verify-package.ps1"
    $version = (Get-Content -LiteralPath package.json -Raw | ConvertFrom-Json).version
    if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'Unexpected release version' }
    $names = @(
        'AppZero-Setup-x64.exe',
        'AppZero-x64-portable.zip',
        'AppZero-source.zip',
        'AppZero-Trace-x64.zip',
        'AppZero-Migration-Demo.zip'
    )
    $manifest = Get-Content -LiteralPath out/SHA256SUMS.txt -Encoding utf8
    $target = Join-Path $PWD "out/staging/github/v$version"
    [IO.Directory]::CreateDirectory($target) | Out-Null
    foreach ($file in (Get-ChildItem -LiteralPath $target -Force)) {
        if ($file.PSIsContainer -or ($file.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
            ($file.Name -cnotin ($names + 'SHA256SUMS.txt'))) { throw "Unexpected release entry: $($file.Name)" }
    }
    $checksums = foreach ($name in $names) {
        $destination = Join-Path $target $name
        Copy-Item -LiteralPath "out/$name" -Destination $destination -Force
        $hash = (Get-FileHash -LiteralPath $destination -Algorithm SHA256).Hash.ToLowerInvariant()
        if ("$hash  out/$name" -cnotin $manifest) { throw "Checksum mismatch: $name" }
        "$hash  $name"
    }
    # Consumers download flat file names. Keep local staging paths out of the published manifest.
    Set-Content -LiteralPath (Join-Path $target 'SHA256SUMS.txt') -Value (($checksums -join "`n") + "`n") -NoNewline -Encoding ascii
    Write-Output "Prepared $($names.Count) downloads and SHA256SUMS.txt for v$version in $target"
} finally {
    Pop-Location
}
