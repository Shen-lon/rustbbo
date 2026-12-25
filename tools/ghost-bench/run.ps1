# Run in PowerShell 7 from a Rustbbo checkout with OC_CACHE pointing at a populated cache.
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Reference,
    [Parameter(Mandatory)][string]$Optimized,
    [Parameter(Mandatory)][string]$IndividualPlugins,
    [Parameter(Mandatory)][string]$GroupPlugins,
    [Parameter(Mandatory)][string]$OutputDirectory,
    [ValidateRange(1,1000)][int]$Samples=20
)
$ErrorActionPreference = 'Stop'
if (Test-Path -LiteralPath $OutputDirectory) { throw 'Choose a new results directory.' }
$directory = (New-Item -ItemType Directory -Path $OutputDirectory).FullName
$before = (Get-Item -LiteralPath $Reference).FullName
$after = (Get-Item -LiteralPath $Optimized).FullName
$single = (Get-Item -LiteralPath $IndividualPlugins).FullName
$group = (Get-Item -LiteralPath $GroupPlugins).FullName
foreach ($folder in $single, $group) {
    $files = @(Get-ChildItem -LiteralPath $folder -Filter '*.plugin')
    if ($files.Count -ne 1 -or $files[0].Name -ne 'ghost-bench.plugin') {
        throw 'Use isolated folders containing only the benchmark plugin.'
    }
}
$env:RUST_LOG = 'warn,render::headless=info'
$env:OC_TICKET = $null
$env:OC_FINGERPRINT = $null
function Measure-GhostFrames([string]$Variant, [int]$Round) {
    $name = "$Variant-$Round"
    $exe = if ($Variant -eq 'before') { $before } else { $after }
    $folder = if ($Variant -eq 'group') { $group } else { $single }
    $out = Join-Path $directory "$name.csv"
    $log = Join-Path $directory "$name.err"
    Write-Output "Running $name"
    $params = @{
        FilePath = $exe
        ArgumentList = '"' + $folder + '" ' + $Samples + ' 500 1000 2000 5000'
        RedirectStandardOutput = $out
        RedirectStandardError = $log
        WorkingDirectory = (Get-Location).Path
        PassThru = $true
        Wait = $true
    }
    if ($IsWindows) { $params.WindowStyle = 'Hidden' }
    $result = Start-Process @params
    if ($result.ExitCode -ne 0) { Get-Content -LiteralPath $log -Tail 18; throw "Failed $name" }
    $checks = @(Get-Content -LiteralPath $log | Where-Object { $_ -match '^verified \d+ ghosts' })
    if ($checks.Count -ne 4) { throw "Missing verification in $name" }
    if (@(Get-Content -LiteralPath $out).Count -ne (24 * $Samples + 1)) { throw "Incomplete output in $name" }
    Write-Output "Verified $name"
}
$order = @('before', 'legacy', 'group')
for ($round=1; $round -le 3; $round++) {
    for ($i=0; $i -lt 3; $i++) {
        Measure-GhostFrames $order[($i + $round - 1) % 3] $round
    }
}
