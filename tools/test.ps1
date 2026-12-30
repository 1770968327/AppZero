# Run isolated UI scenarios plus the Rust unit / Windows integration suite.
[CmdletBinding()]
param([switch]$Native,[switch]$SecondPass,[switch]$Quick,[switch]$NativeOnly)
$ErrorActionPreference='Stop'
$previousHash=$env:APPZERO_LAB_HASH
Push-Location (Split-Path -Parent $PSScriptRoot)
try {
    . "$PSScriptRoot\env.ps1"
    New-Item -ItemType Directory -Path '.checks\drivers' -Force | Out-Null
    node tools/check-layout.mjs
    if ($LASTEXITCODE) {throw 'Project layout or documentation links are invalid'}
    if (-not $NativeOnly) {
        pnpm.cmd test
        if ($LASTEXITCODE) {throw 'Frontend tests failed'}
        pnpm.cmd build
        if ($LASTEXITCODE) {throw 'Frontend build failed'}
        Push-Location src-tauri
        try {
            if (!(Test-Path -LiteralPath '..\out\staging\AppZero-迁移演练.azpack')) {
                cargo run --locked --example portable_sample
                if ($LASTEXITCODE) {throw 'Rehearsal sample could not be created'}
            }
            cargo test --locked --workspace -- --nocapture
            if ($LASTEXITCODE) {throw 'Rust tests failed'}
            cargo clippy --locked --workspace --all-targets -- -D warnings
            if ($LASTEXITCODE) {throw 'Rust checks failed'}
            cargo build --locked --features lab
            if ($LASTEXITCODE) {throw 'Could not build the isolated test driver'}
            # Windows locks a running executable. Parallel scenarios can safely use their own immutable build.
            $env:APPZERO_LAB_HASH=(Get-FileHash -LiteralPath 'target\debug\AppZero.exe' -Algorithm SHA256).Hash
            $lab="..\.checks\drivers\lab-$env:APPZERO_LAB_HASH.exe"
            if (-not (Test-Path -LiteralPath $lab)){
                Copy-Item -LiteralPath 'target\debug\AppZero.exe' -Destination $lab
            }
            if ((Get-FileHash -LiteralPath $lab -Algorithm SHA256).Hash -ne $env:APPZERO_LAB_HASH) {throw 'Incorrect lab executable'}
            $env:APPZERO_LAB_HASH | Set-Content -LiteralPath '..\.checks\drivers\current.sha256' -Encoding ascii
        } finally {Pop-Location}
        pnpm.cmd setup:ui
        if ($LASTEXITCODE) {throw 'Installer UI build failed'}
        node tests/ui/installer.mjs
        if ($LASTEXITCODE) {throw 'Installer UI checks failed'}
        node tests/ui/checklist.mjs
        if ($LASTEXITCODE) {throw 'Printable checklist layout failed'}
        node tests/ui/recycle.mjs
        if ($LASTEXITCODE) {throw 'Recycle Bin workflow failed'}
        node tests/ui/videos.mjs
        if ($LASTEXITCODE) {throw 'Video library and archive workflow failed'}
        node tests/ui/games.mjs
        if ($LASTEXITCODE) {throw 'Local game library workflow failed'}
        node tests/ui/games.mjs --motion-off
        if ($LASTEXITCODE) {throw 'Game cards did not respect the app motion preference'}
        node tests/ui/game-art.mjs
        if ($LASTEXITCODE) {throw 'Local cover resolution workflow failed'}
        node tests/ui/highlights.mjs
        if ($LASTEXITCODE) {throw 'Unexpected scrolling during selection changes'}
        node tests/ui/shell-motion.mjs
        if ($LASTEXITCODE) {throw 'Desktop motion preferences, interaction or transition cleanup failed'}
        node tests/ui/release-notes.mjs
        if ($LASTEXITCODE) {throw 'Release history and unread state failed'}
        node tests/migration/migrate-sample.mjs
        if ($LASTEXITCODE) {throw 'Published sample verification failed'}
        node tests/migration/migrate-machine.mjs
        if ($LASTEXITCODE) {throw 'Offline two-process migration failed'}
        node tests/migration/migrate-open.mjs
        if ($LASTEXITCODE) {throw 'Opening a backup from the desktop failed'}
        node tests/migration/migration-guide.mjs
        if ($LASTEXITCODE) {throw 'Migration sample walkthrough failed'}
        node tests/migration/migrate-partial.mjs
        if ($LASTEXITCODE) {throw 'Locked file and selective backup retry failed'}
        node tests/migration/migrate-withdraw.mjs
        if ($LASTEXITCODE) {throw 'Batch restore journal failed'}
        if ($Quick) {
            node tests/ui/workflows.mjs uninstall batch startup mods interruption typography connections migration personal rehearsal relocate
        } else {
            node tests/ui/workflows.mjs
        }
        if ($LASTEXITCODE) {throw 'Desktop workflows failed'}
        if ($SecondPass) {
            node tests/migration/migrate-batch.mjs
            if ($LASTEXITCODE) {throw 'Large batch migration failed'}
            node tests/migration/migrate-withdraw.mjs --short --large --reduce
            if ($LASTEXITCODE) {throw 'Batch restore journal at large font size failed'}
            node tests/ui/workflows.mjs --small --reduce
            if ($LASTEXITCODE) {throw 'Small layout / reduced motion failed'}
            node tests/ui/workflows.mjs --short --large
            if ($LASTEXITCODE) {throw 'Short layout / maximum font size failed'}
            node tests/ui/font-matrix.mjs
            if ($LASTEXITCODE) {throw 'Font and scale combinations failed'}
            node tests/ui/recycle.mjs --small --large
            if ($LASTEXITCODE) {throw 'Recycle Bin compact layout failed'}
            node tests/ui/video-layout.mjs
            if ($LASTEXITCODE) {throw 'Video navigation or page boundary check failed'}
            node tests/ui/video-search.mjs --large --reduce
            if ($LASTEXITCODE) {throw 'Background video search, checkpoint or incremental refresh failed'}
            node tests/ui/videos.mjs --small --large --reduce --bulk
            if ($LASTEXITCODE) {throw 'Video library compact layout failed'}
            node tests/ui/games.mjs --small --large --reduce
            if ($LASTEXITCODE) {throw 'Compact local game library failed'}
            node tests/ui/game-frame.mjs --small
            if ($LASTEXITCODE) {throw 'Cover tone or frame settings failed'}
            node tests/ui/game-motion.mjs
            if ($LASTEXITCODE) {throw 'Game card motion, keyboard or long collection failed'}
            node tests/ui/game-motion.mjs --reduce
            if ($LASTEXITCODE) {throw 'Game card interactions with Windows reduced motion failed'}
            node tests/ui/game-motion.mjs --motion-off
            if ($LASTEXITCODE) {throw 'Game card motion opt-out failed'}
            node tests/ui/highlights.mjs --small --large
            if ($LASTEXITCODE) {throw 'Unexpected scrolling at minimum window size'}
            node tests/ui/release-notes.mjs --small --large --reduce
            if ($LASTEXITCODE) {throw 'Release history at minimum window size failed'}
            node tests/ui/screens.mjs --short --large
            if ($LASTEXITCODE) {throw 'Visual overflow checks failed'}
        }
        node tests/ui/stress.mjs
        if ($LASTEXITCODE) {throw 'Virtualized list test failed'}
    }
    if ($Native -or $NativeOnly) {
        # Read-only real Windows inventory. A screenshot with local names stays under .checks only.
        pnpm.cmd exec tauri build --no-bundle --config src-tauri/tauri.production.conf.json --features acceptance -- --locked
        if ($LASTEXITCODE) {throw 'Could not build the read-only verification harness'}
        $dir=New-Item -ItemType Directory -Path '.checks\native-portable' -Force
        $name=Join-Path $dir.FullName 'AppZero-acceptance.exe'
        Copy-Item -LiteralPath 'src-tauri\target\release\AppZero.exe' -Destination $name -Force
        $since=(Get-Date).AddSeconds(-1)
        $app=Start-Process -FilePath $name -WindowStyle Hidden -PassThru
        if (-not $app.WaitForExit(90000)) {throw 'Timed out waiting for the WebView2 harness'}
        if ($app.ExitCode -or (Get-Item -LiteralPath '.checks\native.json').LastWriteTime -lt $since) {throw 'No current native result'}
        $report=Get-Content -LiteralPath '.checks\native.json' -Raw | ConvertFrom-Json
        $report
        if (-not $report.walkPassed -or $report.fontCheck -ne 'ok' -or $report.screenshot -ne 'ok') {throw 'WebView2 checks failed'}
        foreach($name in @('exe','lnk','folder','me3','text','cancel','channel','exitGuard')) {
            if ($report.dropChecks.$name -ne $true) {throw "Native input check failed: $name"}
        }
        & .\tests\windows\exit-guards.ps1
        & .\tests\windows\window-migration.ps1
        & .\tests\windows\window-portable.ps1
        Write-Output 'After native testing, use tools/build.ps1 for the release build. Never distribute the test harness.'
    }
} finally {$env:APPZERO_LAB_HASH=$previousHash;Pop-Location}
