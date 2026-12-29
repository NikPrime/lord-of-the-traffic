param(
    [string]$OutPath = "$PSScriptRoot\..\LordOfTheTrafficWidget.exe"
)

$csc = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
$wpf = "C:\Windows\Microsoft.NET\Framework64\v4.0.30319\WPF"

if (-not (Test-Path $csc)) {
    Write-Error "csc.exe not found at $csc (.NET Framework 4.x required)."
    exit 1
}

$src = Join-Path $PSScriptRoot "..\widget\LordOfTheTrafficWidget.cs"
$ico = Join-Path $PSScriptRoot "..\assets\lord-of-the-traffic.ico"

& $csc /nologo /target:winexe /optimize+ /codepage:65001 `
    /win32icon:"$ico" `
    /out:"$OutPath" `
    /reference:"$wpf\PresentationFramework.dll" `
    /reference:"$wpf\PresentationCore.dll" `
    /reference:"$wpf\WindowsBase.dll" `
    /reference:System.Xaml.dll `
    /reference:System.Windows.Forms.dll `
    /reference:System.Drawing.dll `
    "$src"

if ($LASTEXITCODE -eq 0) {
    Write-Host "Built widget successfully: $OutPath" -ForegroundColor Green
} else {
    exit $LASTEXITCODE
}
