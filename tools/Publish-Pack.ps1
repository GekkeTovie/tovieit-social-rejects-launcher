<#
.SYNOPSIS
    Publishes a StillBell or SocialRejectsSMP modpack snapshot to tovie.it.com/launcher/
    with content-addressed SHA-256 blobs (only changed/new files are uploaded) and an
    atomic manifest.json update.

.EXAMPLE
    .\tools\Publish-Pack.ps1 -Pack stillbell -Version 0.1.0 -Changelog "Initial standalone StillBell release"
    .\tools\Publish-Pack.ps1 -Pack socialrejectssmp -Version 0.1.0 -Changelog "Clean Fabric 26.3 performance + Simple Voice Chat pack"
#>
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("stillbell", "socialrejectssmp")]
    [string]$Pack,

    [Parameter(Mandatory = $true)]
    [string]$Version,

    [string]$Changelog = "",

    [string]$SshHost = "tovie.it.com",
    [string]$RemoteRoot = "",
    [string]$PublicBaseUrl = "https://tovie.it.com/launcher",
    [string]$VerifyDevCode = "",

    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

$specPath = Join-Path $PSScriptRoot "packs\$Pack.json"
if (-not (Test-Path -LiteralPath $specPath)) {
    throw "Pack spec not found: $specPath"
}
$spec = Get-Content -Raw -LiteralPath $specPath | ConvertFrom-Json
$isPrivateDev = ($spec.PSObject.Properties.Name -contains "private_dev_channel") -and [bool]$spec.private_dev_channel
if (-not $RemoteRoot) {
    $RemoteRoot = if ($isPrivateDev) { "/home/tovieit/sites/tovie-launcher/private" } else { "/home/tovieit/sites/tovie-launcher/public" }
}
$blobUrlPrefix = if ($isPrivateDev) { "$PublicBaseUrl/api/$Pack/blobs" } else { "$PublicBaseUrl/blobs" }

$prismRoot = Join-Path $env:APPDATA "PrismLauncher"
$instDir = Join-Path $prismRoot ("instances\" + $spec.prism_instance)
$mcDir = Join-Path $instDir "minecraft"
if (-not (Test-Path -LiteralPath $mcDir)) {
    $mcDir = Join-Path $instDir ".minecraft"
}
if (-not (Test-Path -LiteralPath $mcDir)) {
    throw "Prism instance minecraft folder not found: $instDir"
}

Write-Host "Scanning Prism instance (read-only): $mcDir"

function Test-AnyPattern {
    param([string]$Name, [object[]]$Patterns)
    if (-not $Patterns -or $Patterns.Count -eq 0) { return $false }
    foreach ($pat in $Patterns) {
        if ($Name -like $pat) { return $true }
    }
    return $false
}

$entries = New-Object System.Collections.Generic.List[object]
$blobMap = @{}

foreach ($rule in $spec.include_dirs) {
    $srcDir = Join-Path $mcDir $rule.dir
    if (-not (Test-Path -LiteralPath $srcDir)) {
        Write-Warning "Directory missing in instance (skipping): $srcDir"
        continue
    }
    $files = if ($rule.recursive) {
        Get-ChildItem -LiteralPath $srcDir -Recurse -File
    } else {
        Get-ChildItem -LiteralPath $srcDir -File
    }
    foreach ($f in ($files | Sort-Object FullName)) {
        $name = $f.Name
        if ($rule.extensions -and -not ($rule.extensions -contains "*")) {
            $extOk = $false
            foreach ($ext in $rule.extensions) {
                if ($name.ToLowerInvariant().EndsWith($ext.ToLowerInvariant())) {
                    $extOk = $true
                    break
                }
            }
            if (-not $extOk) { continue }
        }
        if ($rule.PSObject.Properties.Name -contains "allowlist_patterns" -and $rule.allowlist_patterns.Count -gt 0) {
            if (-not (Test-AnyPattern -Name $name -Patterns $rule.allowlist_patterns)) {
                continue
            }
        }
        if (Test-AnyPattern -Name $name -Patterns $rule.exclude_patterns) {
            continue
        }

        $rel = $f.FullName.Substring($mcDir.Length).TrimStart('\', '/').Replace('\', '/')
        $hash = (Get-FileHash -LiteralPath $f.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
        $prefix = $hash.Substring(0, 2)
        $blobUrl = "$blobUrlPrefix/$prefix/$hash"

        $entries.Add([pscustomobject][ordered]@{
            path               = $rel
            sha256             = $hash
            size               = [int64]$f.Length
            url                = $blobUrl
            preserve_if_exists = [bool]$rule.preserve_if_exists
        })
        if (-not $blobMap.ContainsKey($hash)) {
            $blobMap[$hash] = $f.FullName
        }
    }
}

$totalBytes = ($entries | Measure-Object -Property size -Sum).Sum
Write-Host ("Collected {0} files ({1} unique blobs, {2:N1} MB)" -f $entries.Count, $blobMap.Count, ($totalBytes / 1MB))

if ($entries.Count -eq 0) {
    throw "No files matched the pack rules; aborting."
}

$manifestObj = [ordered]@{
    schema_version = 1
    pack_id        = $spec.pack_id
    name           = $spec.name
    version        = $Version
    published_at   = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
    changelog      = if ($Changelog) { $Changelog } else { "Release $Version" }
    minecraft      = [ordered]@{
        mc_version         = $spec.minecraft.mc_version
        lwjgl_version      = $spec.minecraft.lwjgl_version
        asset_index        = $spec.minecraft.asset_index
        loader_type        = $spec.minecraft.loader_type
        loader_version     = $spec.minecraft.loader_version
        neoform_version    = $spec.minecraft.neoform_version
        recommended_ram_mb = [int]$spec.minecraft.recommended_ram_mb
        min_ram_mb         = [int]$spec.minecraft.min_ram_mb
        jvm_args           = $spec.minecraft.jvm_args
        quick_play_server  = $spec.minecraft.quick_play_server
    }
    managed_dirs   = @($spec.managed_dirs)
    server_name    = if ($spec.PSObject.Properties.Name -contains "server_name") { $spec.server_name } else { $null }
    server_address = if ($spec.PSObject.Properties.Name -contains "server_address") { $spec.server_address } else { $null }
    files          = $entries
}

$manifestJson = $manifestObj | ConvertTo-Json -Depth 8

if ($DryRun) {
    Write-Host "--- DRY RUN: first 10 files ---"
    $entries | Select-Object -First 10 | ForEach-Object { Write-Host ("  {0} ({1:N1} KB) {2}" -f $_.path, ($_.size / 1KB), $_.sha256.Substring(0, 12)) }
    Write-Host "Dry run complete; nothing uploaded."
    exit 0
}

Write-Host "Checking existing blobs on $SshHost..."
$existingRaw = & ssh -o BatchMode=yes $SshHost "find '$RemoteRoot/blobs' -type f -printf '%f\n' 2>/dev/null || true"
if ($LASTEXITCODE -ne 0) { throw "Failed to query remote blobs via SSH." }
$existingSet = New-Object System.Collections.Generic.HashSet[string]
foreach ($line in ($existingRaw -split "`r?`n")) {
    $t = $line.Trim().ToLowerInvariant()
    if ($t.Length -eq 64) { [void]$existingSet.Add($t) }
}

$missingHashes = New-Object System.Collections.Generic.List[string]
foreach ($h in $blobMap.Keys) {
    if (-not $existingSet.Contains($h)) {
        $missingHashes.Add($h)
    }
}

$uploadBytes = 0L
foreach ($h in $missingHashes) {
    $uploadBytes += (Get-Item -LiteralPath $blobMap[$h]).Length
}
Write-Host ("Blobs to upload: {0} new ({1:N1} MB), {2} already on VPS" -f $missingHashes.Count, ($uploadBytes / 1MB), ($blobMap.Count - $missingHashes.Count))

$stageDir = Join-Path ([System.IO.Path]::GetTempPath()) ("tovieit-pack-stage-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Force -Path $stageDir | Out-Null
try {
    if ($missingHashes.Count -gt 0) {
        $blobsStage = Join-Path $stageDir "blobs"
        foreach ($h in $missingHashes) {
            $pDir = Join-Path $blobsStage $h.Substring(0, 2)
            New-Item -ItemType Directory -Force -Path $pDir | Out-Null
            Copy-Item -LiteralPath $blobMap[$h] -Destination (Join-Path $pDir $h) -Force
        }
        $tarPath = Join-Path $stageDir "blobs.tar"
        Write-Host "Packing new blobs into uncompressed tar stream..."
        & tar -cf $tarPath -C $stageDir blobs
        if ($LASTEXITCODE -ne 0) { throw "Failed to create tar archive of blobs." }

        Write-Host "Uploading new blobs to $SshHost..."
        cmd /c "type `"$tarPath`" | ssh -o BatchMode=yes $SshHost `"tar -xf - -C '$RemoteRoot' && chmod -R a+rX '$RemoteRoot/blobs'`""
        if ($LASTEXITCODE -ne 0) { throw "Blob upload to VPS failed." }
    }

    $localManifest = Join-Path $stageDir "manifest.json"
    [System.IO.File]::WriteAllText($localManifest, $manifestJson, (New-Object System.Text.UTF8Encoding($false)))

    Write-Host "Publishing manifest.json atomically..."
    $remotePackDir = if ($isPrivateDev) { "$RemoteRoot/$Pack" } else { "$RemoteRoot/packs/$Pack" }
    $fileMode = if ($isPrivateDev) { "600" } else { "a+r" }
    & ssh -o BatchMode=yes $SshHost "mkdir -p '$remotePackDir'"
    & scp -q -o BatchMode=yes $localManifest "${SshHost}:$remotePackDir/manifest.json.tmp"
    if ($LASTEXITCODE -ne 0) { throw "Failed to scp manifest.json.tmp" }
    & ssh -o BatchMode=yes $SshHost "chmod $fileMode '$remotePackDir/manifest.json.tmp' && mv -f '$remotePackDir/manifest.json.tmp' '$remotePackDir/manifest.json'"
    if ($LASTEXITCODE -ne 0) { throw "Failed to finalize remote manifest.json" }

    if ($isPrivateDev) {
        $verifyUrl = "$PublicBaseUrl/api/$Pack/manifest"
        if ($VerifyDevCode) {
            $live = Invoke-RestMethod -Uri $verifyUrl -Headers @{ "X-Dev-Code" = $VerifyDevCode } -TimeoutSec 15
            if ($live.version -ne $Version -or $live.files.Count -ne $entries.Count) {
                throw "Verification mismatch on $verifyUrl (got version=$($live.version), files=$($live.files.Count))"
            }
            Write-Host ("SUCCESS (Private Dev): {0} v{1} live at {2} ({3} files)" -f $spec.name, $Version, $verifyUrl, $entries.Count)
        } else {
            Write-Host ("SUCCESS (Private Dev): {0} v{1} uploaded to {2} ({3} files). Pass -VerifyDevCode to verify via HTTPS." -f $spec.name, $Version, $verifyUrl, $entries.Count)
        }
    } else {
        $verifyUrl = "$PublicBaseUrl/packs/$Pack/manifest.json"
        $live = Invoke-RestMethod -Uri $verifyUrl -TimeoutSec 15
        if ($live.version -ne $Version -or $live.files.Count -ne $entries.Count) {
            throw "Verification mismatch on $verifyUrl (got version=$($live.version), files=$($live.files.Count))"
        }
        Write-Host ("SUCCESS: {0} v{1} live at {2} ({3} files)" -f $spec.name, $Version, $verifyUrl, $entries.Count)
    }
} finally {
    Remove-Item -LiteralPath $stageDir -Recurse -Force -ErrorAction SilentlyContinue
}
