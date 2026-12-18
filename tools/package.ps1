# Copies only the reviewed files into the distributable archives.
[CmdletBinding()]
param([switch]$SourceOnly)
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    [IO.Directory]::CreateDirectory((Join-Path $PWD 'out')) | Out-Null
    function Write-AppZeroArchive([string]$Destination,[hashtable]$Members) {
        $path = [IO.Path]::GetFullPath((Join-Path $PWD $Destination))
        $stream = [IO.File]::Open($path,[IO.FileMode]::Create,[IO.FileAccess]::ReadWrite)
        $zip = [IO.Compression.ZipArchive]::new($stream,[IO.Compression.ZipArchiveMode]::Create,$false,[Text.Encoding]::UTF8)
        try {
            foreach ($entry in ($Members.Keys|Sort-Object)) {
                $source = (Resolve-Path -LiteralPath $Members[$entry]).Path
                [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip,$source,$entry,[IO.Compression.CompressionLevel]::Optimal) | Out-Null
            }
        } finally {$zip.Dispose();$stream.Dispose()}
        $read = [IO.Compression.ZipFile]::OpenRead($path)
        try {
            if ($read.Entries.Count -ne $Members.Count) {throw "Incorrect zip member count in $Destination"}
            foreach ($item in $read.Entries) {
                $inputStream=$item.Open()
                try {
                    $actual = (Get-FileHash -InputStream $inputStream -Algorithm SHA256).Hash
                } finally {$inputStream.Dispose()}
                if ($actual -ne (Get-FileHash -LiteralPath $Members[$item.FullName] -Algorithm SHA256).Hash) {
                    throw "Zip verification failed for $($item.FullName)"
                }
            }
        } finally {$read.Dispose()}
        Write-Output "$Destination verified ($($Members.Count) entries)"
    }
    $walkthrough=@('01-搬家与备份','02-打开演练包','03-匹配与路径','04-选择试还原','05-勾选三项','06-核验结果','07-撤回演练')
    if (!$SourceOnly) {
        node tools/release-version.mjs check
        if ($LASTEXITCODE) {throw 'Build the current release before packaging'}
        $binary=(Get-FileHash -LiteralPath AppZero.exe -Algorithm SHA256).Hash
        if ($binary -ne (Get-FileHash -LiteralPath 'src-tauri\target\release\AppZero.exe' -Algorithm SHA256).Hash) {
            throw 'Run tools/build.ps1 first. Only package the matching production executable.'
        }
        $pin=(Get-FileHash -LiteralPath 'out\staging\AppZeroTrace.exe' -Algorithm SHA256).Hash.ToLowerInvariant()
        if (-not [Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes((Join-Path $PWD 'AppZero.exe'))).Contains($pin)) {
            throw 'The sidecar hash is not the one embedded in the portable app'
        }
        # The portable guide omits source-only links. Keep the two editions in sync.
        $sections=(Get-Content -LiteralPath 'README.md' -Raw -Encoding utf8) -split '<!-- source-only -->',2
        if ($sections.Count -ne 2) {throw 'Missing portable README boundary'}
        [IO.File]::WriteAllText((Join-Path $PWD 'out\staging\README.md'), $sections[0].TrimEnd()+[Environment]::NewLine)
        # Build the standalone setup with the same verified AppZero.exe.
        & "$PSScriptRoot\build-installer.ps1"
        $portable = @{
          'AppZero.exe'='AppZero.exe'
          'LICENSE'='LICENSE'
          'README.md'='out\staging\README.md'
          'docs/README.md'='docs\README.md'
          'docs/AppZero-迁移与换盘.md'='docs\AppZero-迁移与换盘.md'
          'docs/AppZero-重装核对表.html'='docs\AppZero-重装核对表.html'
          'docs/AppZero-视频管理.md'='docs\AppZero-视频管理.md'
          'docs/AppZero-跟踪组件.md'='docs\AppZero-跟踪组件.md'
          'docs/reports/AppZero-验收报告.md'='docs\reports\AppZero-验收报告.md'
          'docs/AppZero-功能核对.md'='docs\AppZero-功能核对.md'
          'THIRD-PARTY-NOTICES.txt'='out\staging\THIRD-PARTY-NOTICES.txt'
          'licenses/OFL-Nunito.txt'='src\fonts\OFL-Nunito.txt'
          'licenses/OFL-975Yuan.txt'='src\fonts\OFL-975Yuan.txt'
          'AppZero-使用说明.txt'='docs\packaging\AppZero-使用说明.txt'
        }
        $service = @{
          'AppZeroTrace.exe'='out\staging\AppZeroTrace.exe'
          'LICENSE'='LICENSE'
          'AppZero-跟踪组件.md'='docs\AppZero-跟踪组件.md'
          'THIRD-PARTY-NOTICES.txt'='out\staging\THIRD-PARTY-NOTICES.txt'
        }
        Write-AppZeroArchive -Destination 'out\AppZero-Trace-x64.zip' -Members $service
        $practice = @{
          'AppZero-迁移演练.azpack'='out\staging\AppZero-迁移演练.azpack'
          '先读我.txt'='docs\packaging\AppZero-迁移演练.txt'
          'AppZero-重装核对表.html'='docs\AppZero-重装核对表.html'
          'AppZero-迁移与换盘.md'='docs\AppZero-迁移与换盘.md'
        }
        # Only reviewed sample images, never local captures from .checks.
        foreach($step in $walkthrough) {
            $png = "docs\images\migration\$step.png"
            if (!(Test-Path -LiteralPath $png -PathType Leaf)) {throw "Missing walkthrough image $step"}
            $practice["步骤图/$step.png"] = $png
            $portable["docs/images/migration/$step.png"] = $png
        }
        Write-AppZeroArchive -Destination 'out\AppZero-x64-portable.zip' -Members $portable
        Write-AppZeroArchive -Destination 'out\AppZero-Migration-Demo.zip' -Members $practice
    }
    # The source archive deliberately excludes generated snapshots, Windows QA reports,
    # personal paths, downloaded toolchains, web caches and attachment directories.
    $root=(Resolve-Path -LiteralPath '.').Path
    $sourceSet=@{'AppZero/docs/AppZero-重装核对表.html'='docs\AppZero-重装核对表.html';'AppZero/LICENSE'='LICENSE'}
    foreach ($relative in @('.gitignore','.prettierrc','README.md','docs/planning/pdf/AppZero-规划速览.pdf','docs/planning/pdf/AppZero-十项扩展规划图解.pdf','index.html','installer/index.html','src-tauri/installer/Cargo.toml','src-tauri/installer/tauri.conf.json','src-tauri/installer/build.rs','package.json','pnpm-lock.yaml','pnpm-workspace.yaml','vite.config.ts','tsconfig.json','components.json','src-tauri/build.rs','src-tauri/Cargo.toml','src-tauri/Cargo.lock','src-tauri/rustfmt.toml','src-tauri/tauri.conf.json','src-tauri/tauri.production.conf.json','src-tauri/.cargo/config.toml')){
        $sourceSet['AppZero/'+$relative]=$relative
    }
    foreach($step in $walkthrough) {
        $sourceSet["AppZero/docs/images/migration/$step.png"]="docs\images\migration\$step.png"
    }
    foreach ($folder in @('src','installer','src-tauri/installer/src','src-tauri/installer/capabilities','licenses','docs','tools','tests','src-tauri/capabilities','src-tauri/icons','src-tauri/src','src-tauri/tracer','src-tauri/examples')){
        foreach ($file in (Get-ChildItem -LiteralPath $folder -Recurse -File)) {
            if ($file.Extension -notin @('.ts','.tsx','.mjs','.css','.woff2','.txt','.md','.svg','.rs','.json','.toml','.png','.ico','.ps1','.py')) {continue}
            # Do not include ad-hoc screenshots someone may have put in docs.
            if ($folder -eq 'docs' -and $file.Extension -notin @('.md','.txt')) {continue}
            $relative=[IO.Path]::GetRelativePath($root,$file.FullName).Replace('\','/')
            if ($relative -match '(^|/)\.\.?/|(^|/)\.[A-Za-z]+/|__pycache__|\.local\.') {continue}
            $sourceSet['AppZero/'+$relative]=$relative
        }
    }
    Write-AppZeroArchive -Destination 'out\AppZero-source.zip' -Members $sourceSet
    if ($SourceOnly) {
        # Refresh only the archive just produced. Leave all other release hashes intact.
        if (Test-Path -LiteralPath 'out\SHA256SUMS.txt') {
            $checksum=(Get-FileHash -LiteralPath 'out\AppZero-source.zip' -Algorithm SHA256).Hash.ToLowerInvariant()
            $lines = Get-Content -LiteralPath 'out\SHA256SUMS.txt' -Encoding utf8
            $lines -replace '^[0-9a-f]{64}  out/AppZero-source\.zip$', ($checksum+'  out/AppZero-source.zip') |
                Set-Content -LiteralPath 'out\SHA256SUMS.txt' -Encoding utf8
        }
        return
    }
    $fonts=@{}
    foreach($file in @('AppZeroRound-Regular.ttf','AppZeroRound-Medium.ttf','AppZeroRound-Bold.ttf','OFL-975Yuan.txt','OFL-Nunito.txt','字体说明.txt','字体样张.html')){
       $fonts["AppZero-Round/$file"]="out\staging\AppZero-Round\$file"
    }
    if (Test-Path -LiteralPath 'out\staging\AppZero-Round\字体样张.html') {
        Write-AppZeroArchive -Destination 'out\AppZero-Round.zip' -Members $fonts
    }
    $lines = foreach($item in @('AppZero.exe','out\AppZero-Setup-x64.exe','out\AppZero-x64-portable.zip','out\staging\AppZeroTrace.exe','out\AppZero-Trace-x64.zip','out\AppZero-Migration-Demo.zip','out\staging\AppZero-迁移演练.azpack','out\AppZero-Round.zip','out\AppZero-source.zip')){
        if (Test-Path -LiteralPath $item) {
            $hash=(Get-FileHash -LiteralPath $item -Algorithm SHA256).Hash.ToLowerInvariant()
            $hash+'  '+$item.Replace('\','/')
        }
    }
    $lines | Set-Content -LiteralPath 'out\SHA256SUMS.txt' -Encoding utf8
    $lines
} finally {Pop-Location}
