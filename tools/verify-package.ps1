# Read-only checks for local release engineering. No entries are extracted or run.
[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    $allowed=@('AppZero.exe','out/AppZero-Setup-x64.exe','out/AppZero-x64-portable.zip','out/staging/AppZeroTrace.exe','out/AppZero-Trace-x64.zip',
        'out/AppZero-Migration-Demo.zip','out/staging/AppZero-迁移演练.azpack','out/AppZero-source.zip')
    $optional=@('out/AppZero-Round.zip')
    $files=@{}
    foreach($line in Get-Content -LiteralPath 'out/SHA256SUMS.txt' -Encoding utf8){
        if($line -cnotmatch '^([a-f0-9]{64})  (.+)$'){throw 'Invalid checksum line'}
        $name=$Matches[2]
        $expected=$Matches[1]
        if($files.ContainsKey($name) -or ($name -cnotin ($allowed+$optional))){throw "Unexpected release file: $name"}
        $item=Get-Item -LiteralPath $name
        if($item.Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unexpected link in release'}
        $actual=(Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        if($actual -cne $expected){throw "Checksum mismatch: $name"}
        $files[$name]=$actual
    }
    foreach($name in $allowed){if(!$files.ContainsKey($name)){throw "Missing file in checksum list: $name"}}
    Write-Output "PASS $($files.Count) file hashes match SHA256SUMS.txt"
    $version=(Get-Content -LiteralPath 'package.json' -Raw | ConvertFrom-Json).version
    foreach($binary in @('AppZero.exe','out/staging/AppZeroTrace.exe','out/AppZero-Setup-x64.exe')){
        $item=Get-Item -LiteralPath $binary
        if($item.VersionInfo.ProductVersion -notin @($version,($version+'.0'))){throw "Binary version differs: $binary"}
        $bytes=[IO.File]::ReadAllBytes($item.FullName)
        $ascii=[Text.Encoding]::ASCII.GetString($bytes)
        if($binary -eq 'AppZero.exe' -and !$ascii.Contains($files['out/staging/AppZeroTrace.exe'])){throw 'Trace component does not match this build'}
        if ($binary -eq 'out/AppZero-Setup-x64.exe') {
            $info=Get-Content -LiteralPath 'out/staging/installer/payload.json' -Raw |ConvertFrom-Json
            $msi=Get-Item -LiteralPath 'out/staging/installer/AppZero.msi'
            if($info.version -ne $version -or $info.upgrade -cne '{FA2A8983-BD79-5C84-9483-6D9C1636A8F5}' -or $info.appHash -cne $files['AppZero.exe'] -or
              (Get-FileHash -LiteralPath $msi.FullName).Hash -ne $info.sha256 -or !$ascii.Contains($info.sha256) -or $ascii.Contains('AppZero Setup Lab')){throw 'Setup payload mismatch'}
            $whole=[Text.Encoding]::Latin1.GetString($bytes)
            $payload=[Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($msi.FullName))
            if(!$whole.Contains($payload,[StringComparison]::Ordinal)){throw 'MSI is missing from the setup executable'}
            Write-Output 'PASS x64 installer includes the verified MSI and matching application digest'
        }
        foreach($pattern in @('--lab-transport','--fixture-setup','AppZeroLab-','AppZero-acceptance.exe','AppZero-Demo-2026','127.0.0.1:1420',$PWD.Path,$env:USERPROFILE)){
            if($pattern -and ($ascii.Contains($pattern,[StringComparison]::OrdinalIgnoreCase) -or $ascii.Contains(($pattern.ToCharArray() -join [char]0),[StringComparison]::OrdinalIgnoreCase))){
                throw "Private or development-only data in $binary"
            }
        }
    }
    Write-Output "PASS paired Windows build $version, no test entry points or local build paths found"
    $portable='out/AppZero-x64-portable.zip'
    $trace='out/AppZero-Trace-x64.zip'
    $demo='out/AppZero-Migration-Demo.zip'
    $source='out/AppZero-source.zip'
    $notices='out/staging/THIRD-PARTY-NOTICES.txt'
    $text=(Get-Content -LiteralPath $notices -Encoding utf8 -Raw).Replace("`r`n","`n")
    $license=(Get-Content -LiteralPath LICENSE -Encoding utf8 -Raw).Replace("`r`n","`n").Trim()
    if (!$license.Contains('SPDX-License-Identifier: LicenseRef-MITNC-1.0') -or !$text.Contains($license) -or
        !$text.Contains("https://github.com/1770968327/AppZero/releases/tag/v$version")) {throw 'Missing program license or source link'}
    $files[$notices]=(Get-FileHash -LiteralPath $notices).Hash.ToLowerInvariant()
    $files['LICENSE']=(Get-FileHash -LiteralPath LICENSE).Hash.ToLowerInvariant()
    if((Get-FileHash -LiteralPath 'out/staging/installer/Notices').Hash -ne $files[$notices]){throw 'Stale installer notices'}
    $expectedMembers=@{
        $portable=@('AppZero.exe','docs/AppZero-重装核对表.html','docs/AppZero-迁移与换盘.md','docs/AppZero-功能核对.md','docs/reports/AppZero-验收报告.md','docs/README.md','README.md','AppZero-使用说明.txt','THIRD-PARTY-NOTICES.txt')
        $trace=@('AppZeroTrace.exe','AppZero-跟踪组件.md','THIRD-PARTY-NOTICES.txt')
        $demo=@('AppZero-迁移演练.azpack','AppZero-重装核对表.html','AppZero-迁移与换盘.md','先读我.txt')
        $source=@('AppZero/docs/AppZero-重装核对表.html','AppZero/tests/windows/window-portable.ps1','AppZero/src/pages/Transfer.tsx','AppZero/src-tauri/src/transfer/format.rs','AppZero/src-tauri/tracer/Cargo.toml',
            'AppZero/src-tauri/tracer/src/main.rs','AppZero/src-tauri/examples/portable_sample.rs','AppZero/src-tauri/Cargo.lock',
            'AppZero/src/components/Activity.tsx','AppZero/src/interaction.css','AppZero/src/lib/appearance.ts',
            'AppZero/src/lib/media.ts','AppZero/src/lib/mirrorTheme.ts','AppZero/src/lib/mirrorTheme.css','AppZero/tests/ui/shell-motion.mjs',
            'AppZero/src/lib/deferredView.tsx','AppZero/src/lib/libraryOrder.ts','AppZero/tests/ui/game-motion.mjs',
            'AppZero/src/assets/card-facets.svg','AppZero/src/assets/dots.svg',
            'AppZero/installer/index.html','AppZero/installer/main.tsx','AppZero/installer/Artwork.tsx','AppZero/installer/vite.config.ts',
            'AppZero/src-tauri/installer/Cargo.toml','AppZero/src-tauri/installer/src/main.rs','AppZero/src-tauri/installer/src/msi.rs','AppZero/src-tauri/installer/build.rs',
            'AppZero/src-tauri/installer/tauri.conf.json','AppZero/src-tauri/installer/capabilities/setup.json','AppZero/tools/installer/new-msi.ps1',
            'AppZero/tools/build-installer.ps1','AppZero/tests/windows/installer.ps1','AppZero/tests/ui/installer.mjs',
            'AppZero/src/assets/appzero.svg','AppZero/README.md','AppZero/docs/development.md','AppZero/docs/README.md','AppZero/docs/reports/AppZero-验收报告.md',
            'AppZero/docs/planning/pdf/AppZero-规划速览.pdf','AppZero/docs/planning/pdf/AppZero-十项扩展规划图解.pdf','AppZero/tools/check-layout.mjs',
            'AppZero/tests/ui/workflows.mjs','AppZero/tests/support/browser.mjs','AppZero/tests/unit/extensions.test.ts',
            'AppZero/pnpm-lock.yaml','AppZero/tools/package.ps1','AppZero/tools/verify-package.ps1','AppZero/tests/windows/window-migration.ps1','AppZero/tests/migration/migrate-machine.mjs')
        'out/AppZero-Round.zip'=@('AppZero-Round/AppZeroRound-Regular.ttf','AppZero-Round/字体说明.txt')
    }
    foreach($step in @('01-搬家与备份','02-打开演练包','03-匹配与路径','04-选择试还原','05-勾选三项','06-核验结果','07-撤回演练')) {
        $expectedMembers[$demo]+="步骤图/$step.png"
        $expectedMembers[$portable]+="docs/images/migration/$step.png"
        $expectedMembers[$source]+="AppZero/docs/images/migration/$step.png"
    }
    $embedded=@{'AppZero.exe'='AppZero.exe';'AppZeroTrace.exe'='out/staging/AppZeroTrace.exe';'AppZero-迁移演练.azpack'='out/staging/AppZero-迁移演练.azpack'}
    $expectedMembers[$portable]+='LICENSE'
    $expectedMembers[$trace]+='LICENSE'
    $expectedMembers[$source]+='AppZero/LICENSE'
    $embedded['LICENSE']='LICENSE'
    $embedded['AppZero/LICENSE']='LICENSE'
    $embedded['THIRD-PARTY-NOTICES.txt']=$notices
    foreach($name in $expectedMembers.Keys){
        if(!$files.ContainsKey($name)){continue}
        $zip=[IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $name).Path)
        try {
            $entries=@{}
            foreach($entry in $zip.Entries) {
                $file=$entry.FullName
                if(!$file -or $entries.ContainsKey($file) -or $file -match '[:\\]|^/|//|(^|/)(\.|\.\.|\.tools|\.checks|\.codex-attachments|target|node_modules|\.git|__pycache__|\.env)(/|$)'){throw "Invalid archive member: $file"}
                $entries[$file]=$true
                if($name -eq $source -and !$file.StartsWith('AppZero/')){throw 'Unexpected source path'}
                if($file -match '\.(exe|dll|msi|cmd|bat|azlocal|azpack|log|sqlite3?|db|key|pfx)$' -and $file -cnotin $expectedMembers[$name]){throw "Unexpected archive payload: $file"}
                if($embedded.ContainsKey($file)){
                    $stream=$entry.Open()
                    try {
                        $digest=(Get-FileHash -InputStream $stream -Algorithm SHA256).Hash.ToLowerInvariant()
                        if($digest -cne $files[$embedded[$file]]){throw "Packed $file differs from release"}
                    } finally {$stream.Dispose()}
                }
                if($file -match '\.(md|toml|tsx?|ps1|mjs|txt|rs|json|ya?ml|py|css|html)$'){
                    $reader=[IO.StreamReader]::new($entry.Open())
                    try {
                        $body=$reader.ReadToEnd()
                        foreach($path in @($PWD.Path,$env:USERPROFILE)){
                            if(!$path -or $path.Length -lt 5){continue}
                            foreach($form in @($path,$path.Replace('\','/'),$path.Replace('\','\\'))){
                                if($body.Contains($form,[StringComparison]::OrdinalIgnoreCase)){throw "Local path in $file"}
                            }
                        }
                        if($file -match '(^|/)AppZero-验收报告\.md$' -and !$body.Contains($version)){throw 'Stale acceptance report'}
                    } finally {$reader.Dispose()}
                }
            }
            foreach($file in $expectedMembers[$name]){if(!$entries.ContainsKey($file)){throw "Missing $file in $name"}}
            Write-Output "PASS $name ($($entries.Count) entries)"
        } finally {$zip.Dispose()}
    }
} finally {Pop-Location}
