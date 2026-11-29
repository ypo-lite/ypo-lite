# Spike S20: what a screen reader costs each list, and what it gets from it.
# See docs/spikes.md, "S20".
#
#   powershell -ExecutionPolicy Bypass -File y-plore\samples\s19-light\run-uia.ps1 -Folder <a folder>
#
# A window opens and closes for each run, while a second process reads its list
# as a screen reader would: do not touch the mouse or the keyboard meanwhile.
# Turn Narrator and other screen readers OFF for these runs. The folder is only
# read. The results file holds a few of its file names. -Summary <file> prints
# a file of results again.

param(
    [string]$Folder,
    [int]$Rows = 100000,
    [int]$Repeats = 3,
    [string]$Out = (Join-Path $env:TEMP ("s20-results-{0:yyyyMMdd-HHmmss}.txt" -f (Get-Date))),
    [string]$Summary
)

$ErrorActionPreference = 'Stop'
$Modes = 'today', 'light', 'light-uia'
$Stages = 'alone', 'read', 'walking', 'walked', 'gone'

# The middle one of some numbers (the lower of the two middle ones).
function Get-Middle([double[]]$Values) {
    $sorted = @($Values | Sort-Object)
    $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)]
}

function Show-Results([string]$Path) {
    $lines = @(Get-Content -LiteralPath $Path -Encoding UTF8 | ForEach-Object { , ($_ -split '\|') })
    # Fields: kind, mode, data, rows, stage or task, then the figures or what was said.
    $groups = $lines | Group-Object { '{0}, {1} rows' -f $_[2], $_[3] }
    foreach ($group in $groups) {
        ''
        "== $($group.Name) =="
        'Private working set of the list''s process, MB (middle of the runs); in brackets, against today:'
        $middle = @{}
        foreach ($line in @($group.Group | Where-Object { $_[0] -eq 'uia' })) {
            $key = "$($line[1])/$($line[4])"
            if (-not $middle.ContainsKey($key)) { $middle[$key] = @() }
            $middle[$key] += [double]$line[5] / 1MB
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
        'What the client got (every run, repeated lines once):'
        foreach ($mode in $Modes) {
            "  $mode"
            $group.Group |
                Where-Object { $_[0] -eq 'said' -and $_[1] -eq $mode } |
                ForEach-Object { ($_[5..($_.Count - 1)] -join '|') } |
                Where-Object { $_ -match '^(walk:|after Down|grid:|column headers|failed)' } |
                ForEach-Object { "    $_" } |
                Select-Object -Unique
        }
    }
    ''
    "All the figures and all that was said: $Path"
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

$total = $Repeats * $Modes.Count * $data.Count
$done = 0
foreach ($repeat in 1..$Repeats) {
    foreach ($set in $data) {
        foreach ($mode in $Modes) {
            $done++
            Write-Host "[$done/$total] $mode, $($set -join ' ')"
            $arguments = @("--$mode") + $set + @('--reader', '--out', "`"$Out`"")
            $process = Start-Process -FilePath $exe -ArgumentList $arguments -PassThru -Wait
            if ($process.ExitCode -ne 0) {
                throw "s19-light ended with code $($process.ExitCode)."
            }
            Start-Sleep -Seconds 1
        }
    }
}

Show-Results $Out
