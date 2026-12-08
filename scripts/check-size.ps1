$ErrorActionPreference = "Stop"

$exe = Join-Path $PSScriptRoot "..\target\release\ait.exe"
if (-not (Test-Path $exe)) {
    Write-Output "FAIL missing binary: $exe"
    exit 1
}

$bytes = (Get-Item $exe).Length
$mb = [math]::Round($bytes / 1MB, 2)

if ($mb -gt 15) {
    Write-Output "FAIL ${mb}MB > 15MB"
    exit 1
}

Write-Output "OK ${mb}MB (${bytes} bytes)"
exit 0
