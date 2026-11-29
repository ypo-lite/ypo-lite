# Spike S19: runs every mode on every set of data and window size, then prints
# what was measured. See docs/spikes.md, "S19".
#
#   powershell -ExecutionPolicy Bypass -File y-plore\samples\s19-light\run.ps1 -Folder <a folder>
#
# A window opens, scrolls by itself and closes, once for each run: do not
# touch the mouse or the keyboard meanwhile, and keep the screen on.
# The folder is only read. -Summary <file> prints a file of results again.

param(
    [string]$Folder,
    [int]$Rows = 100000,
    [int]$Repeats = 3,
    [string]$Out = (Join-Path $env:TEMP ("s19-results-{0:yyyyMMdd-HHmmss}.txt" -f (Get-Date))),
    [string]$Summary
)

$ErrorActionPreference = 'Stop'
$Modes = 'none', 'today', 'light', 'light-window'
$Stages = 'first', 'scrolled', 'selected', 'trimmed', 'repainted'

# The middle one of some numbers (the lower of the two middle ones).
function Get-Middle([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)]
}

function Show-Results([string]$Path) {
    $lines = @(Get-Content -LiteralPath $Path | ForEach-Object { , ($_ -split '\|') })
    # Fields: kind, mode, data, rows, window, then the figures.
    $groups = $lines | Group-Object { '{0}, {1} rows, {2} window' -f $_[2], $_[3], $_[4] }
    foreach ($group in $groups) {
        ''
        "== $($group.Name) =="
        'Private working set in MB (middle of the runs); in brackets, against today:'
        $middle = @{}
        foreach ($line in @($group.Group | Where-Object { $_[0] -eq 'memory' })) {
            $key = "$($line[1])/$($line[5])"
            if (-not $middle.ContainsKey($key)) { $middle[$key] = @() }
            $middle[$key] += [double]$line[6] / 1MB
        }
        $table = foreach ($mode in $Modes) {
            $row = [ordered]@{ mode = $mode }
            foreach ($stage in $Stages) {
                $key = "$mode/$stage"
                if (-not $middle.ContainsKey($key)) { $row[$stage] = '-'; continue }
                $value = Get-Middle $middle[$key]
                $text = '{0:N2}' -f $value
                if ($mode -ne 'today' -and $middle.ContainsKey("today/$stage")) {
                    $text += ' ({0:+0.00;-0.00;0.00})' -f ($value - (Get-Middle $middle["today/$stage"]))
                }
                $row[$stage] = $text
            }
            [pscustomobject]$row
        }
        $table | Format-Table -AutoSize | Out-String -Width 200
        'Scrolling to the end, one page at a time (ms for a page: mean, 99 in 100 under, worst):'
        $scrolls = foreach ($mode in $Modes) {
            $of = @($group.Group | Where-Object { $_[0] -eq 'scroll' -and $_[1] -eq $mode })
            if ($of.Count -eq 0) { continue }
            [pscustomobject]@{
                mode    = $mode
                pages   = $of[0][5]
                mean    = Get-Middle @($of | ForEach-Object { [double]$_[6] })
                under99 = Get-Middle @($of | ForEach-Object { [double]$_[7] })
                worst   = Get-Middle @($of | ForEach-Object { [double]$_[8] })
            }
        }
        $scrolls | Format-Table -AutoSize | Out-String -Width 200
        'The list, in pixels (and the scaling as DPI):'
        $group.Group | Where-Object { $_[0] -eq 'view' } |
            ForEach-Object { '  {0}: {1} by {2} at {3} DPI, {4} rows a page' -f $_[1], $_[6], $_[7], $_[5], $_[8] } |
            Select-Object -Unique
        $problems = @($group.Group | Where-Object { $_[0] -eq 'problem' })
        foreach ($problem in $problems) { "PROBLEM, $($problem[1]): $($problem[5])" }
    }
    ''
    "All the figures (private bytes, working set, peak too): $Path"
}

if ($Summary) {
    Show-Results $Summary
    return
}

$root = (Resolve-Path (Join-Path $PSScriptRoot '..\..\..')).Path
$manifest = Join-Path $root 'Cargo.toml'
cargo build --release -p y-plore --bin s19-light --manifest-path $manifest
if ($LASTEXITCODE -ne 0) { throw 'The build failed.' }
$metadata = cargo metadata --format-version 1 --no-deps --manifest-path $manifest | ConvertFrom-Json
$exe = Join-Path $metadata.target_directory 'release\s19-light.exe'

$data = @()
if ($Folder) {
    $resolved = (Resolve-Path -LiteralPath $Folder).Path
    # A trailing backslash would swallow the closing quote.
    if ($resolved.EndsWith('\')) { $resolved += '.' }
    $data += , @("`"$resolved`"")
} else {
    Write-Warning 'No -Folder: an ordinary folder is stood in for by 500 made-up rows.'
    $data += , @('--rows', '500')
}
$data += , @('--rows', "$Rows")

$total = $Repeats * $Modes.Count * $data.Count * 2
$done = 0
# One run of each in turn, so that what changes on the machine meanwhile is
# spread over all of them.
foreach ($repeat in 1..$Repeats) {
    foreach ($set in $data) {
        foreach ($size in 'normal', 'max') {
            foreach ($mode in $Modes) {
                $done++
                Write-Host "[$done/$total] $mode, $($set -join ' '), $size"
                $arguments = @("--$mode") + $set + @('--measure', '--out', "`"$Out`"")
                if ($size -eq 'max') { $arguments += '--max' }
                $process = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -Wait
                if ($process.ExitCode -ne 0) {
                    throw "s19-light ended with code $($process.ExitCode)."
                }
                Start-Sleep -Seconds 1
            }
        }
    }
}

Show-Results $Out
