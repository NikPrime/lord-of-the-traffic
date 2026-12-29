param(
    [string]$Version = "1.2.0",
    [string]$AppDir = "$env:LOCALAPPDATA\Lord of the traffic",
    [string]$OutExe = "$env:TEMP\Lord-of-the-Traffic-Setup-v1.2.0.exe"
)

$repoDir = Split-Path $PSScriptRoot -Parent
$stage = Join-Path $env:TEMP "LottSetupStage"
$payloadZip = Join-Path $env:TEMP "payload.zip"

Remove-Item $stage, $payloadZip, $OutExe -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force -Path "$stage\resources", "$stage\config" | Out-Null

# Copy ONLY clean binaries & configs (NEVER user profiles or keys)
Copy-Item "$AppDir\Lord of the traffic.exe" "$stage\" -Force
Copy-Item "$AppDir\verge-mihomo.exe" "$stage\" -Force
Copy-Item "$AppDir\lord-of-the-traffic.ico" "$stage\" -Force
Copy-Item "$AppDir\resources\*" "$stage\resources\" -Force
Copy-Item "$repoDir\config\*" "$stage\config\" -Force

Add-Type -AssemblyName System.IO.Compression.FileSystem
[System.IO.Compression.ZipFile]::CreateFromDirectory($stage, $payloadZip, [System.IO.Compression.CompressionLevel]::Optimal, $false)

$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$wpf = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF"

& $csc /nologo /target:winexe /optimize+ /codepage:65001 `
    /win32icon:"$repoDir\assets\lord-of-the-traffic.ico" `
    /resource:"$payloadZip,payload.zip" `
    /out:"$OutExe" `
    /reference:"$wpf\PresentationFramework.dll" `
    /reference:"$wpf\PresentationCore.dll" `
    /reference:"$wpf\WindowsBase.dll" `
    /reference:System.Xaml.dll `
    /reference:System.IO.Compression.dll `
    /reference:System.IO.Compression.FileSystem.dll `
    /reference:Microsoft.CSharp.dll `
    "$repoDir\installer\Setup.cs"

Remove-Item $stage, $payloadZip -Recurse -Force -ErrorAction SilentlyContinue

if ($LASTEXITCODE -eq 0) {
    $info = Get-Item $OutExe
    Write-Host ("Built 1-click installer: " + $info.FullName + " (" + [math]::Round($info.Length/1MB, 2) + " MB)") -ForegroundColor Green
} else {
    exit $LASTEXITCODE
}
