$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    $target = 'x86_64-pc-windows-msvc'
    cargo test --locked --release --target $target
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    cargo build --locked --release --target $target
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    $exe = (Resolve-Path "target/$target/release/kimmix-pet.exe").Path
    $process = Start-Process -FilePath $exe -ArgumentList '--test' -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0) { throw 'Windows self-test failed' }
    New-Item -ItemType Directory -Force -Path dist | Out-Null
    Copy-Item -LiteralPath $exe -Destination 'dist/Kimmix Desktop Pet Rust.exe'
    Get-Item 'dist/Kimmix Desktop Pet Rust.exe'
} finally {
    Pop-Location
}
