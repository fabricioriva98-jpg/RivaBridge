# Compila o RivaBridge Desktop/CLI nativo e valida cross-check em WASM, RISC-V 64 e ARM
Set-Location $PSScriptRoot

$env:RUSTFLAGS = ""

Write-Host "1/3 Executando cargo test e clippy no RivaBridge..."
cargo test --workspace
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

cargo clippy --workspace --all-targets -- -D warnings
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Write-Host "2/3 Compilando RivaBridge.exe (release)..."
cargo build -p bridge-cli --release
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$exeSrc = "C:\cargo-target\riva-bridge\release\riva-bridge.exe"
$exeDst = Join-Path $PSScriptRoot "RivaBridge.exe"
Copy-Item $exeSrc $exeDst -Force
$sizeKb = [math]::Round(((Get-Item $exeDst).Length / 1KB), 1)
Write-Host "[EXE OK] RivaBridge.exe: $exeDst ($sizeKb KB)"

Write-Host "3/3 Validando cross-check do bridge-core para WASM, RISC-V 64 e ARM..."
foreach ($t in @(
    "wasm32-unknown-unknown",
    "riscv64gc-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "armv7-unknown-linux-musleabihf"
)) {
    cargo check -p bridge-core --target $t
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    Write-Host "  [CHECK OK] bridge-core -> $t"
}

Write-Host "Build e verificacoes do RivaBridge concluidos."
