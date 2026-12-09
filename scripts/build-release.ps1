$ErrorActionPreference = "Stop"

Push-Location (Join-Path $PSScriptRoot "..")
try {
    & cargo build --release
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "check-size.ps1")
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
