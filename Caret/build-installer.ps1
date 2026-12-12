$ErrorActionPreference = "Stop"
Push-Location $PSScriptRoot
try {
    if (-not (Test-Path -LiteralPath "node_modules\monaco-editor")) {
        npm ci --ignore-scripts
        if ($LASTEXITCODE -ne 0) { throw "Could not install editor dependencies." }
    }

    Write-Host "Building the Rust editor and Windows setup..."
    cargo build --release --locked --workspace
    if ($LASTEXITCODE -ne 0) { throw "Could not build Caret and setup." }

    Write-Host "Packaging and verifying Caret..."
    cargo run --release --locked -p caret-installer --bin caret-pack -- (Join-Path $PSScriptRoot "Output")
    if ($LASTEXITCODE -ne 0) { throw "Could not package the installer." }
}
finally {
    Pop-Location
}
