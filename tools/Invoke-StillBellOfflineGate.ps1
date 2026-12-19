$ErrorActionPreference = "Stop"
if ($env:GITHUB_ACTIONS -ne "true" -or $env:RUNNER_ENVIRONMENT -ne "github-hosted") {
    throw "The firewall gate runs only on a disposable GitHub-hosted runner."
}
$principal = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "The Windows runner cannot enforce outbound isolation."
}

function Test-ExternalTcp {
    param([System.Net.IPAddress]$Address)
    $client = [System.Net.Sockets.TcpClient]::new($Address.AddressFamily)
    try {
        $client.ConnectAsync($Address, 443).Wait([TimeSpan]::FromSeconds(3)) -and $client.Connected
    } catch {
        $false
    } finally {
        $client.Dispose()
    }
}

# Select a public canary while the runner still has its preparatory network access.
$probe = [System.Net.Dns]::GetHostAddresses("github.com") |
    Where-Object { -not [System.Net.IPAddress]::IsLoopback($_) -and (Test-ExternalTcp $_) } |
    Select-Object -First 1
if (-not $probe) { throw "No reachable public canary for the firewall verification." }

$ruleName = "StillBell-compat-" + [Guid]::NewGuid().ToString("N")
# Cover public and private routes while leaving IPv4 and IPv6 loopback available.
$nonLoopback = @(
    "0.0.0.0-126.255.255.255",
    "128.0.0.0-255.255.255.255",
    "::2-ffff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"
)
try {
    New-NetFirewallRule -Name $ruleName -DisplayName $ruleName -Direction Outbound -Action Block -Profile Any -RemoteAddress $nonLoopback | Out-Null
    $activeRule = Get-NetFirewallRule -PolicyStore ActiveStore -Name $ruleName
    if ($activeRule.Enabled -ne "True" -or $activeRule.Action -ne "Block" -or (Test-ExternalTcp $probe)) {
        throw "External TCP remained available after applying the isolation rule."
    }
    Write-Host "External TCP blocked. Running the compatibility test with offline Cargo and a loopback fixture."
    $runner = Join-Path $PSScriptRoot "Test-StillBellLauncherUpgrade.ps1"
    & pwsh -NoProfile -NonInteractive -File $runner -Mode Verify
    if ($LASTEXITCODE -ne 0) { throw "StillBell compatibility gate failed with exit code $LASTEXITCODE." }
} finally {
    Get-NetFirewallRule -Name $ruleName -ErrorAction SilentlyContinue | Remove-NetFirewallRule
}
