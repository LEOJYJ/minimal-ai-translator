param(
    [string]$ExePath = ""
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrEmpty($ExePath)) {
    $ExePath = Join-Path $PSScriptRoot "..\target\release\minimal-ai-translator.exe"
}

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Output "FAIL missing binary: $ExePath"
    exit 1
}

$bytes = (Get-Item -LiteralPath $ExePath).Length
$limit = 15 * 1MB

if ($bytes -gt $limit) {
    Write-Output ("FAIL {0:N2}MB ({1} bytes) exceeds 15MB budget ({2} bytes)" -f ($bytes / 1MB), $bytes, $limit)
    exit 1
}

Write-Output ("OK {0:N2}MB ({1} bytes, budget {2} bytes)" -f ($bytes / 1MB), $bytes, $limit)
exit 0
