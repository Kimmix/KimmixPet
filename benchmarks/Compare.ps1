param([string]$OutputDir = (Join-Path $PSScriptRoot ("audit-" + (Get-Date -Format yyyyMMdd-HHmmss))), [switch]$Resume)
$ErrorActionPreference='Stop'
$rust = (Resolve-Path "$PSScriptRoot/../dist/Kimmix Desktop Pet Rust.exe").Path
$cs = (Resolve-Path "$PSScriptRoot/../../KimmixPet/bin/Release/net10.0-windows10.0.19041.0/win-x64/Kimmix Desktop Pet.exe").Path
if (!$Resume) { New-Item -ItemType Directory -Path $OutputDir | Out-Null }
foreach ($run in 'cs1','rust1','cs2','rust2','cs3','rust3') {
    $path = Join-Path $OutputDir $run
    if ($Resume -and (Test-Path "$path/samples.csv") -and (Test-Path "$path/timings.csv")) { continue }
    New-Item -ItemType Directory -Path $path | Out-Null
    $exe = if ($run.StartsWith('cs')) { $cs } else { $rust }
    Write-Output "Running $run"
    $process = Start-Process -FilePath $exe -ArgumentList '--audit' -WorkingDirectory $path -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0 -or !(Test-Path "$path/samples.csv")) { throw "Failed audit $run. Check for another running audit." }
}
& "$PSScriptRoot/Summarize.ps1" -OutputDir $OutputDir
