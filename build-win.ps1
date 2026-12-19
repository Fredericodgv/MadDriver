# Compila o MAD68 Driver (100% Rust Nativo - egui + hidapi) para Windows (x86_64-pc-windows-msvc) via WSL + cargo-xwin
$ErrorActionPreference = "Stop"

Write-Host "Compilando MAD68 Driver Native (Windows x86_64 MSVC via WSL)..." -ForegroundColor Cyan
wsl -e bash -lc 'cd /mnt/e/Windows/Projetos/MAD68 && CARGO_TARGET_DIR=/tmp/mad68-target cargo xwin build --release --target x86_64-pc-windows-msvc'
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

New-Item -ItemType Directory -Force -Path "$PSScriptRoot\dist" | Out-Null
wsl -e bash -lc 'cp -f /tmp/mad68-target/x86_64-pc-windows-msvc/release/mad68-driver.exe /mnt/e/Windows/Projetos/MAD68/dist/mad68-driver-native.exe'

$exe = Get-Item "$PSScriptRoot\dist\mad68-driver-native.exe"
$sizeMB = [math]::Round($exe.Length / 1MB, 2)
Write-Host "Build concluído: $($exe.FullName) ($sizeMB MB)" -ForegroundColor Green
