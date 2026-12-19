param(
    [ValidateSet("Prepare", "Verify")]
    [string]$Mode = "Verify",
    [string]$BaselineExe
)

$ErrorActionPreference = "Stop"
$repository = Split-Path -Parent $PSScriptRoot
if ($BaselineExe) {
    $baseline = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($BaselineExe)
} else {
    $baseline = Join-Path $repository "target/upgrade-fixture/tovieit-social-rejects-launcher-v0.5.4.exe"
}
Push-Location -LiteralPath $repository
try {
    $fixtures = Join-Path $repository "target/upgrade-fixture"
    $null = New-Item -ItemType Directory -Path $fixtures -Force
    $expected = "1CACD4FE3B17DEF5399037AE067B828278048E357B22DC52536CC84626B541A1"
    if (-not (Test-Path -LiteralPath $baseline)) {
        if ($Mode -ne "Prepare" -or $BaselineExe) {
            throw "Pinned v0.5.4 fixture is missing. Run Prepare first or supply the verified file."
        }
        $url = "https://github.com/GekkeTovie/tovieit-social-rejects-launcher/releases/download/v0.5.4/tovieit-social-rejects-launcher.exe"
        $downloadPath = "$baseline.partial"
        try {
            Invoke-WebRequest -Uri $url -OutFile $downloadPath -TimeoutSec 90
            if ((Get-FileHash -LiteralPath $downloadPath -Algorithm SHA256).Hash -ne $expected) {
                throw "Official v0.5.4 fixture checksum mismatch."
            }
            Move-Item -LiteralPath $downloadPath -Destination $baseline
        } finally {
            if (Test-Path -LiteralPath $downloadPath) { Remove-Item -LiteralPath $downloadPath -Force }
        }
    }
    if ((Get-FileHash -LiteralPath $baseline -Algorithm SHA256).Hash -ne $expected) {
        throw "Official v0.5.4 fixture checksum mismatch."
    }

    if ($Mode -eq "Prepare") {
        $toolchain = & rustc -vV
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        $hostTarget = ($toolchain | Where-Object { $_ -like "host: *" }) -replace '^host: ', ''
        if (-not $hostTarget) { throw "Could not determine the Windows Rust target." }
        cargo fetch --locked --target $hostTarget
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    cargo build --offline --locked --release --features stillbell-upgrade-fixture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    $candidate = Join-Path $fixtures "candidate.exe"
    Copy-Item -LiteralPath (Join-Path $repository "target/release/tovieit-social-rejects-launcher.exe") -Destination $candidate -Force
    if ($Mode -eq "Prepare") {
        cargo test --offline --locked --features stillbell-upgrade-fixture --no-run
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
        return
    }
    $env:STILLBELL_COMPAT_BASELINE_EXE = $baseline
    $env:STILLBELL_COMPAT_CANDIDATE_EXE = $candidate
    cargo test --offline --locked --features stillbell-upgrade-fixture windows_launcher_upgrade_preserves_stillbell_updates -- --nocapture
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
} finally {
    Pop-Location
}
