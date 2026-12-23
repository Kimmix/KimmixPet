# Check normal startup and persistence with a temporary settings root.
# PowerShell 7.4 or newer supplies the per-process Environment parameter.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path "$PSScriptRoot/dist/Kimmix Desktop Pet Rust.exe").Path
$root = Join-Path $PSScriptRoot ("target/smoke-" + [guid]::NewGuid())
$source = New-Item -ItemType Directory (Join-Path $root KimmixPet)
$settings = Join-Path $source.FullName settings.json
'{"Size":1.25,"Roam":false,"Typing":false,"Music":"Off","Gravity":false,"HideFullscreen":false,"X":230,"Y":180}' | Set-Content $settings
$hash = (Get-FileHash $settings).Hash
$envOverride = @{LOCALAPPDATA=$root}
function Start-IsolatedPet {
    Start-Process -FilePath $exe -Environment $envOverride -WindowStyle Hidden -PassThru
}
$pet = Start-IsolatedPet
try {
    Start-Sleep -Milliseconds 1200
    $pet.Refresh()
    if ($pet.HasExited -or !$pet.MainWindowHandle) { throw 'Could not start the isolated pet. Check for a running Rust pet.' }
    $duplicate = Start-IsolatedPet
    if (!$duplicate.WaitForExit(3000) -or $duplicate.ExitCode -ne 0) { throw 'Single-instance guard failed' }
} finally {
    if (!$pet.HasExited) {
        if (!$pet.CloseMainWindow() -or !$pet.WaitForExit(4000)) { throw 'Isolated pet failed to close' }
    }
}
if ($pet.ExitCode -ne 0 -or $hash -ne (Get-FileHash $settings).Hash) { throw 'Unexpected exit or change to the reference preferences' }
$result = Get-Content -Raw (Join-Path $root KimmixPet-Rust/settings.json) | ConvertFrom-Json
if ($result.Size -ne 1.25 -or $result.Roam -or $result.Typing -or $result.Music -ne 'Off' -or $result.Gravity -or !$result.WindowJumps) { throw 'Migration failed' }
'Isolated startup, duplicate guard, settings import, defaults and save passed.'
