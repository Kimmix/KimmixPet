param([string]$OutputDir = (Join-Path $PSScriptRoot ("audit-" + (Get-Date -Format yyyyMMdd-HHmmss))), [switch]$Resume)
$ErrorActionPreference='Stop'
$exe = (Resolve-Path "$PSScriptRoot/../dist/Kimmix Desktop Pet Rust.exe").Path
if (!$Resume) { New-Item -ItemType Directory -Path $OutputDir | Out-Null }
foreach ($run in 'rust1','rust2','rust3') {
    $path = Join-Path $OutputDir $run
    if ($Resume -and (Test-Path "$path/samples.csv") -and (Test-Path "$path/timings.csv")) { continue }
    New-Item -ItemType Directory -Path $path | Out-Null
    Write-Output "Running $run"
    $process = Start-Process -FilePath $exe -ArgumentList '--audit' -WorkingDirectory $path -WindowStyle Hidden -PassThru -Wait
    if ($process.ExitCode -ne 0 -or !(Test-Path "$path/samples.csv")) { throw "Failed audit $run. Check for another running audit." }
}
& "$PSScriptRoot/Summarize.ps1" -OutputDir $OutputDir
