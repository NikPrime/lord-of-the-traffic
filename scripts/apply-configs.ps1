$cfgDir = Join-Path $env:APPDATA "io.github.clash-verge-rev.clash-verge-rev"
$repoCfg = Join-Path $PSScriptRoot "..\config"

if (-not (Test-Path $cfgDir)) {
    New-Item -ItemType Directory -Force -Path $cfgDir | Out-Null
}

# Backup existing files if present
$bakDir = Join-Path $cfgDir ("backup_" + (Get-Date -Format "yyyyMMdd_HHmmss"))
New-Item -ItemType Directory -Force -Path $bakDir | Out-Null
foreach ($f in @("config.yaml", "dns_config.yaml", "verge.yaml")) {
    $src = Join-Path $cfgDir $f
    if (Test-Path $src) { Copy-Item $src $bakDir -Force }
}

Copy-Item (Join-Path $repoCfg "dns_config.yaml") (Join-Path $cfgDir "dns_config.yaml") -Force
Copy-Item (Join-Path $repoCfg "tun_config.yaml") (Join-Path $cfgDir "config.yaml") -Force

$mergeDst = Join-Path $cfgDir "profiles\Merge.yaml"
if (Test-Path (Split-Path $mergeDst)) {
    Copy-Item (Join-Path $repoCfg "sniffer_merge.yaml") $mergeDst -Force
}

Write-Host "Applied tuned DNS/TUN configs to $cfgDir (backup at $bakDir)." -ForegroundColor Green
Write-Host "Restart Lord of the traffic and enable DNS settings + hotkeys in verge.yaml if needed."
