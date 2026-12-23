param(
    [string]$Master = (Join-Path $PSScriptRoot '..\Kimmix-Complete.aseprite'),
    [string]$Aseprite = 'C:\Program Files (x86)\Steam\steamapps\common\Aseprite\Aseprite.exe'
)

$ErrorActionPreference = 'Stop'
$source = (Resolve-Path -LiteralPath $Master).Path
$ase = (Resolve-Path -LiteralPath $Aseprite).Path
$assets = Join-Path $PSScriptRoot 'assets'
Add-Type -AssemblyName System.Drawing

function Write-PetIcon([string]$SheetPath, [string]$IconPath) {
    $sheet = [Drawing.Bitmap]::new($SheetPath)
    try {
        # Center the original 42 x 32 idle crop at 3x with crisp pixel edges.
        $icon = [Drawing.Bitmap]::new(128, 128)
        for ($x = 0; $x -lt 126; $x++) {
            for ($y = 0; $y -lt 96; $y++) {
                $pixel = $sheet.GetPixel(16 + [Math]::Floor($x / 3), 18 + [Math]::Floor($y / 3))
                $icon.SetPixel($x + 1, $y + 16, $pixel)
            }
        }
        $png = [IO.MemoryStream]::new()
        $icon.Save($png, [Drawing.Imaging.ImageFormat]::Png)
        $writer = [IO.BinaryWriter]::new([IO.File]::Create($IconPath))
        # One 32-bit PNG image following the 6-byte ICO header and 16-byte entry.
        $writer.Write([byte[]](0,0,1,0,1,0,128,128,0,0,1,0,32,0))
        $writer.Write([int]$png.Length)
        $writer.Write([int]22)
        $writer.Write($png.ToArray())
    } finally {
        if ($writer) { $writer.Dispose() }
        if ($png) { $png.Dispose() }
        if ($icon) { $icon.Dispose() }
        $sheet.Dispose()
    }
}

# Stage the complete export first so a failed Aseprite run leaves the app intact.
$stage = New-Item -ItemType Directory -Path (Join-Path $PSScriptRoot ('target\export-' + [guid]::NewGuid()))
$files = 'sheet.png', 'frames.json', 'pet.ico'
try {
    Push-Location -LiteralPath $stage.FullName
    try {
        & $ase -b $source --sheet sheet.png --sheet-columns 10 --data frames.json --format json-array --list-tags | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "Aseprite export failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
    $data = Get-Content -Raw -LiteralPath (Join-Path $stage.FullName 'frames.json') | ConvertFrom-Json
    if (!$data.frames.Count -or !$data.meta.frameTags.Count -or
        ($data.frames | Where-Object { $_.frame.w -ne 80 -or $_.frame.h -ne 68 -or $_.duration -le 0 })) {
        throw 'Expected tagged 80 x 68 frames with positive durations.'
    }
    Write-PetIcon (Join-Path $stage.FullName 'sheet.png') (Join-Path $stage.FullName 'pet.ico')
    New-Item -ItemType Directory -Force -Path $assets | Out-Null
    foreach ($name in $files) {
        $from = Join-Path $stage.FullName $name
        $to = Join-Path $assets $name
        if (!(Test-Path -LiteralPath $to) -or (Get-FileHash -LiteralPath $from).Hash -ne (Get-FileHash -LiteralPath $to).Hash) {
            Copy-Item -LiteralPath $from -Destination $to
        }
    }
    Write-Output "Exported $($data.frames.Count) frames and $($data.meta.frameTags.Count) tags to $assets"
} finally {
    foreach ($name in $files) {
        $path = Join-Path $stage.FullName $name
        if (Test-Path -LiteralPath $path) { Remove-Item -LiteralPath $path }
    }
    [IO.Directory]::Delete($stage.FullName)
}
