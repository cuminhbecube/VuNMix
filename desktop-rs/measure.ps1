# Run this read-only sampler with one instance of VuNMix open.
param(
    [ValidateRange(0,4320)][int]$Minutes = 10,
    [ValidateRange(1,300)][int]$IntervalSeconds = 5,
    [string]$Output = "VuNMix-$(Get-Date -Format yyyyMMdd-HHmmss).csv"
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $Output) { throw "Choose a new CSV filename" }
$instances = @(Get-Process -Name 'VuNMix' -ErrorAction SilentlyContinue)
if ($instances.Count -ne 1) { throw "Start one copy of VuNMix.exe" }
$app = $instances[0]
$version = $app.MainModule.FileVersionInfo.ProductVersion
$clock = [Diagnostics.Stopwatch]::StartNew()
$last = 0.0
$cpu = $app.TotalProcessorTime.TotalSeconds
do {
    $app.Refresh()
    if ($app.HasExited) { throw "VuNMix closed before the test finished. Previous samples were kept." }
    $now = $clock.Elapsed.TotalSeconds
    $current = $app.TotalProcessorTime.TotalSeconds
    $usage = if ($last -gt 0) {
        [math]::Round(100 * ($current - $cpu) / (($now - $last) * [Environment]::ProcessorCount), 3)
    } else { $null }
    [pscustomobject]@{
        Time = (Get-Date).ToString('o')
        Version = $version
        PID = $app.Id
        ElapsedSeconds = [math]::Round($now, 3)
        CPUPercent = $usage
        PrivateBytes = $app.PrivateMemorySize64
        WorkingSetBytes = $app.WorkingSet64
        Handles = $app.HandleCount
        Threads = $app.Threads.Count
    } | Export-Csv -Path $Output -Append -NoTypeInformation -Encoding UTF8
    $last = $now
    $cpu = $current
    if ($now -ge (60 * $Minutes)) { break }
    Start-Sleep -Seconds ([math]::Min($IntervalSeconds, [math]::Ceiling($Minutes*60 - $now)))
} while ($true)
Write-Host "Saved $Output"
