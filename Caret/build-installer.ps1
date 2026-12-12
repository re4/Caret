$ErrorActionPreference = "Stop"
$installer = Join-Path $PSScriptRoot "CaretInstaller"
$project = Join-Path $installer "CaretInstaller.csproj"
$payload = Join-Path $installer "Payload.zip"
$output = Join-Path $PSScriptRoot "Output"
$publish = Join-Path $installer "bin\Release\publish"

Push-Location $PSScriptRoot
try {
    if (-not (Test-Path -LiteralPath "node_modules\monaco-editor")) {
        npm ci --ignore-scripts
        if ($LASTEXITCODE -ne 0) { throw "Could not install editor dependencies." }
    }

    Write-Host "Building the Rust editor..."
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw "Could not build Caret." }

    $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0) { throw "Could not read Cargo metadata." }
    $version = ($metadata.packages | Where-Object name -eq "caret").version
    $exe = Join-Path $metadata.target_directory "release\Caret.exe"
    $icon = Join-Path $PSScriptRoot "App.ico"
    Compress-Archive -LiteralPath $exe, $icon -DestinationPath $payload -Force

    Write-Host "Packaging Caret $version..."
    dotnet publish $project -c Release -r win-x64 --self-contained true -o $publish `
        -p:Version=$version -p:PublishSingleFile=true -p:IncludeNativeLibrariesForSelfExtract=true `
        -p:EnableCompressionInSingleFile=true -p:DebugType=none -p:DebugSymbols=false
    if ($LASTEXITCODE -ne 0) { throw "Could not publish the installer." }

    New-Item -ItemType Directory -Path $output -Force | Out-Null
    $destination = Join-Path $output "Caret_Setup_$version.exe"
    Copy-Item -LiteralPath (Join-Path $publish "CaretSetup.exe") -Destination $destination -Force
    Write-Host "Created $destination"
}
finally {
    Pop-Location
}
