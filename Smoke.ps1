# Check normal startup and persistence with a temporary settings root.
param([string]$Executable = "$PSScriptRoot/dist/Kimmix Desktop Pet.exe")
# PowerShell 7.4 or newer supplies the per-process Environment parameter.
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path -LiteralPath $Executable).Path
$root = Join-Path $PSScriptRoot ("target/smoke-" + [guid]::NewGuid())
$settings = Join-Path $root KimmixPet-Rust/settings.json
$envOverride = @{LOCALAPPDATA=$root}
function Start-IsolatedPet {
    Start-Process -FilePath $exe -Environment $envOverride -WindowStyle Hidden -PassThru
}
function Invoke-IsolatedPet([switch] $CheckDuplicate) {
    $pet = Start-IsolatedPet
    try {
        Start-Sleep -Milliseconds 1200
        $pet.Refresh()
        if ($pet.HasExited -or !$pet.MainWindowHandle) { throw 'Could not start the isolated pet. Check for a running Kimmix.' }
        if ($CheckDuplicate) {
            $duplicate = Start-IsolatedPet
            if (!$duplicate.WaitForExit(3000) -or $duplicate.ExitCode -ne 0) { throw 'Single-instance guard failed' }
        }
    } finally {
        if (!$pet.HasExited) {
            if (!$pet.CloseMainWindow() -or !$pet.WaitForExit(4000)) { throw 'Isolated pet failed to close' }
        }
    }
    if ($pet.ExitCode -ne 0) { throw 'Unexpected exit from the isolated pet' }
}
Invoke-IsolatedPet -CheckDuplicate
$result = Get-Content -Raw $settings | ConvertFrom-Json
if ($result.Size -ne 3 -or !$result.Typing -or $result.PrintScreen -ne $true -or $result.Music -ne 'MUSIC_DJ' -or !$result.Gravity -or $result.GravityLevel -ne 'Normal' -or $result.Quiet -ne $false) { throw 'Default settings failed' }

# Behaviour switches of older versions are ignored and no longer written.
'{"CursorAwareness":false,"Mood":false,"IdleDetails":false,"WindowClimbing":false,"Size":1.25,"Roam":false,"Typing":false,"PrintScreen":false,"Music":"MUSIC_BASS","Gravity":false,"HideFullscreen":false,"Quiet":true,"X":230,"Y":180}' | Set-Content $settings
Invoke-IsolatedPet
$result = Get-Content -Raw $settings | ConvertFrom-Json
if ($result.Size -ne 1.25 -or $result.Typing -or $result.PrintScreen -ne $false -or $result.Gravity -or $result.HideFullscreen -or !$result.Quiet) { throw 'Saved settings failed' }
$old = 'Roam', 'CursorAwareness', 'Mood', 'IdleDetails', 'WindowClimbing'
if ($result.PSObject.Properties.Name | Where-Object { $_ -in $old }) { throw 'Removed switches were saved' }
if (Test-Path (Join-Path $root KimmixPet-Rust/settings.invalid.json)) { throw 'Old settings were treated as invalid' }
if ($result.Music -ne 'Off') { throw 'Removed music preference fallback failed' }
'Isolated startup, duplicate guard, settings defaults, persistence and music fallback passed.'
