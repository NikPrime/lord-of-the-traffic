param(
    [string]$Version = "1.2.0",
    [string]$OutDir = "$env:TEMP"
)

$repoDir = Split-Path $PSScriptRoot -Parent
$gpuiExe = "C:\Users\user\.gemini\antigravity\scratch\lord-of-the-traffic-gpui\target\release\lord-of-the-traffic-gpui.exe"
$vergeBase = "C:\Users\user\Documents\Codex\2026-12-26\hitdefy-v2-rayn\work\verge-source\clash-verge-rev-clash-verge-rev-4e26cac"

$iscc = @(
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
    "C:\Program Files\Inno Setup 6\ISCC.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1

if (-not $iscc) {
    Write-Error "Inno Setup 6 (ISCC.exe) not found."
    exit 1
}

$stage = Join-Path $env:TEMP "LottInnoStage"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$stage\resources", "$stage\config" | Out-Null

# Stage ONLY clean binaries & configs (zero user profiles or keys)
Copy-Item $gpuiExe "$stage\Lord of the traffic.exe" -Force
Copy-Item "$vergeBase\target\release\verge-mihomo.exe" "$stage\verge-mihomo.exe" -Force
Copy-Item "$repoDir\assets\lord-of-the-traffic.ico" "$stage\lord-of-the-traffic.ico" -Force
Copy-Item "$vergeBase\src-tauri\resources\*" "$stage\resources\" -Force
Copy-Item "$repoDir\config\*" "$stage\config\" -Force

& $iscc /Q "/DStageDir=$stage" "/DOutDir=$OutDir" "$repoDir\installer\lord-of-the-traffic.iss"
$code = $LASTEXITCODE
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue

if ($code -eq 0) {
    $outFile = Join-Path $OutDir "Lord-of-the-Traffic-Setup-v$Version.exe"
    $info = Get-Item $outFile
    Write-Host ("Built Inno Setup installer: " + $info.FullName + " (" + [math]::Round($info.Length/1MB, 2) + " MB)") -ForegroundColor Green
} else {
    exit $code
}
