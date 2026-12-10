$ErrorActionPreference = "Stop"

# Builds the release exe (with size gate) and wraps it in a per-user MSI.
# Requires: WiX 5 CLI (`dotnet tool install --global wix --version 5.0.2`)
#           and the UI extension 5.0.2 (`wix extension add -g WixToolset.UI.wixext/5.0.2`).
# No administrator rights are needed for either step.

Push-Location (Join-Path $PSScriptRoot "..")
try {
    $mingw = Join-Path $env:USERPROFILE "tools\mingw64\bin"
    $cargoBin = Join-Path $env:USERPROFILE ".cargo\bin"
    $dotnetTools = Join-Path $env:USERPROFILE ".dotnet\tools"
    foreach ($dir in @($mingw, $cargoBin, $dotnetTools)) {
        if (Test-Path $dir) {
            $env:PATH = "$dir;$env:PATH"
        }
    }

    & powershell -ExecutionPolicy Bypass -File (Join-Path $PSScriptRoot "build-release.ps1")
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $dist = Join-Path (Get-Location) "dist"
    New-Item -ItemType Directory -Force -Path $dist | Out-Null
    $msi = Join-Path $dist "MinimalAITranslator-1.0.0-x64.msi"

    & wix build -arch x64 installer\minimal-ai-translator.wxs -o $msi -d ReleaseDir=target\release -ext WixToolset.UI.wixext
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    $sizeMb = [Math]::Round((Get-Item $msi).Length / 1MB, 2)
    "MSI: $msi ($sizeMb MB)"
    exit 0
}
finally {
    Pop-Location
}
