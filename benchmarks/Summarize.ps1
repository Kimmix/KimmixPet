param([Parameter(Mandatory)][string]$OutputDir)
$ErrorActionPreference = 'Stop'
$frames = (Get-Content -Raw "$PSScriptRoot/../assets/frames.json" | ConvertFrom-Json).frames
$logical = [Environment]::ProcessorCount
$rows = foreach ($run in Get-ChildItem -Directory -LiteralPath $OutputDir) {
    $samples = @(Import-Csv "$($run.FullName)/samples.csv")
    $timing = @(Import-Csv "$($run.FullName)/timings.csv")
    $first = $samples[0]
    $last = $samples[-1]
    if ($samples.Count -lt 60 -or [int]$last.ms -lt 60000 -or $timing[-1].stage -ne '11') { throw "Incomplete run $run" }
    $ws = $samples | Measure-Object workingSet -Average -Maximum
    $private = $samples | Measure-Object privateBytes -Average
    $handles = $samples | Measure-Object handles -Average
    $errors = @(
        for ($i=1; $i -lt $timing.Count; $i++) {
            $a=$timing[$i-1]
            $b=$timing[$i]
            if ($a.stage -ne $b.stage) { continue }
            $duration = [int]$frames[[int]$a.frame].duration
            [Math]::Abs([int]$b.ms - [int]$a.ms - $duration)
        }
    ) | Sort-Object
    $walk = @($timing | Where-Object tag -eq WALK)
    $walkTravel = 0.0
    for ($i=1; $i -lt $walk.Count; $i++) {
        if ($walk[$i-1].stage -eq $walk[$i].stage) {
            $walkTravel += [Math]::Abs([double]$walk[$i].x - [double]$walk[$i-1].x)
        }
    }
    [pscustomobject]@{
        Run=$run.Name
        LogicalCPUs=$logical
        CpuPercent=[Math]::Round(100*([double]$last.cpuMs-[double]$first.cpuMs)/([double]$last.ms-[double]$first.ms)/$logical,4)
        MeanMiB=[Math]::Round($ws.Average/1MB,2)
        PeakMiB=[Math]::Round($ws.Maximum/1MB,2)
        PrivateMiB=[Math]::Round($private.Average/1MB,2)
        Handles=[Math]::Round($handles.Average,1)
        Frames=$timing.Count
        UniqueFrames=@($timing.frame | Sort-Object -Unique).Count
        MeanAbsErrorMs=[Math]::Round(($errors | Measure-Object -Average).Average,2)
        P95AbsErrorMs=$errors[[Math]::Ceiling(0.95*$errors.Count)-1]
        OverOneFrameLate=@($errors | Where-Object { $_ -ge 100 }).Count
        WalkPixels=[Math]::Round($walkTravel)
    }
}
$rows | Export-Csv -LiteralPath "$OutputDir/summary.csv"
$rows | Format-Table -Property * -AutoSize | Out-String -Width 240
