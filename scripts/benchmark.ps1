param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('background-idle', 'visible')]
    [string]$Phase,

    [ValidateRange(10, 3600)]
    [int]$DurationSeconds = 60,

    [ValidateRange(0, 120)]
    [int]$StartDelaySeconds = 0,

    [ValidateRange(250, 5000)]
    [int]$IntervalMilliseconds = 1000,

    [string]$CsvPath
)

$ErrorActionPreference = 'Stop'
if ($CsvPath) {
    $csvParent = Split-Path -Parent $CsvPath
    if ($csvParent -and -not (Test-Path -LiteralPath $csvParent)) {
        New-Item -ItemType Directory -Path $csvParent -Force | Out-Null
    }
    if (Test-Path -LiteralPath $CsvPath) {
        throw "Refusing to overwrite existing CSV: $CsvPath"
    }
}

$processes = @(Get-Process -Name 'cuty' -ErrorAction SilentlyContinue)
if ($processes.Count -ne 1) {
    throw "Expected exactly one running cuty.exe process; found $($processes.Count)."
}

$process = $processes[0]
$executablePath = $process.Path
if ([string]::IsNullOrWhiteSpace($executablePath)) {
    $executablePath = $process.MainModule.FileName
}
$binaryBytes = (Get-Item -LiteralPath $executablePath).Length

if ($StartDelaySeconds -gt 0) {
    Write-Host "Sampling starts in $StartDelaySeconds second(s)."
    Start-Sleep -Seconds $StartDelaySeconds
}

$samples = [System.Collections.Generic.List[object]]::new()
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$previousElapsed = 0.0
$previousCpu = $process.TotalProcessorTime.TotalSeconds
$processorCount = [Environment]::ProcessorCount

while ($clock.Elapsed.TotalSeconds -lt $DurationSeconds) {
    Start-Sleep -Milliseconds $IntervalMilliseconds
    $process.Refresh()

    $elapsed = $clock.Elapsed.TotalSeconds
    $wallSeconds = $elapsed - $previousElapsed
    $cpuSeconds = $process.TotalProcessorTime.TotalSeconds
    $cpuPercent = 100.0 * ($cpuSeconds - $previousCpu) / ($wallSeconds * $processorCount)

    $samples.Add([pscustomobject]@{
        TimestampUtc     = [DateTime]::UtcNow.ToString('o')
        Phase            = $Phase
        ProcessId        = $process.Id
        WorkingSetBytes  = $process.WorkingSet64
        PrivateBytes     = $process.PrivateMemorySize64
        CpuPercent       = [Math]::Round($cpuPercent, 3)
    })

    $previousElapsed = $elapsed
    $previousCpu = $cpuSeconds
}

if ($CsvPath) {
    $samples | Export-Csv -LiteralPath $CsvPath -Encoding utf8
}

$workingSet = @($samples | Sort-Object WorkingSetBytes | ForEach-Object { [double]$_.WorkingSetBytes })
$privateBytes = @($samples | Sort-Object PrivateBytes | ForEach-Object { [double]$_.PrivateBytes })
$cpuValues = @($samples | ForEach-Object { [double]$_.CpuPercent })
$p95Index = [int][Math]::Max(0, [Math]::Ceiling($samples.Count * 0.95) - 1)

function Get-Median([double[]]$Values) {
    $middle = [int][Math]::Floor($Values.Count / 2)
    if (($Values.Count % 2) -eq 1) {
        return $Values[$middle]
    }
    return ($Values[$middle - 1] + $Values[$middle]) / 2
}

[pscustomobject]@{
    Phase                    = $Phase
    DurationSeconds          = [Math]::Round($clock.Elapsed.TotalSeconds, 1)
    Samples                  = $samples.Count
    Executable               = $executablePath
    BinaryMiB                = [Math]::Round($binaryBytes / 1MB, 2)
    WorkingSetMedianMiB      = [Math]::Round((Get-Median $workingSet) / 1MB, 2)
    WorkingSetP95MiB         = [Math]::Round($workingSet[$p95Index] / 1MB, 2)
    PrivateBytesMedianMiB    = [Math]::Round((Get-Median $privateBytes) / 1MB, 2)
    PrivateBytesP95MiB       = [Math]::Round($privateBytes[$p95Index] / 1MB, 2)
    CpuAveragePercentOfHost  = [Math]::Round(($cpuValues | Measure-Object -Average).Average, 3)
    CpuP95PercentOfHost      = [Math]::Round((@($cpuValues | Sort-Object))[$p95Index], 3)
} | Format-List

if ($CsvPath) {
    Write-Output "Raw samples: $CsvPath"
}
