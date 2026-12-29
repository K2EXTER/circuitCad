# Regenerates the pictures used by README.md (docs/images/*.png) with the app's own --screenshot option:
#   powershell -File tools/gen_screenshots.ps1               # all of them
#   powershell -File tools/gen_screenshots.ps1 -Only waveform  # one (name without .png)
#   powershell -File tools/gen_screenshots.ps1 -Lang en        # the English screen, into docs/images/en (README.en.md)
#   powershell -File tools/gen_screenshots.ps1 -Guide          # the walkthrough's pictures, into docs/images/guide (needs ccad: cargo build -p cli)
# After the README's pictures the crops of the web page (spot/) are cut from them, by tools/gen_spots.py.
# Needs a built app: cargo build -p app   (or -Exe path\to\circuitCad.exe, e.g. a release build).
# Add a picture by adding a line to $shots: name, then the app's arguments (see crates/app/src/args/).
param(
    [string]$Exe = "",
    [string]$Only = "",
    [string]$Lang = "",
    [switch]$Guide
)

$root = Split-Path -Parent $PSScriptRoot
if ($Exe -eq "") {
    # the most recently built one (a forgotten old build would take the pictures of an old screen)
    $found = @("target\debug\circuitCad.exe", "target\release\circuitCad.exe") | ForEach-Object { Join-Path $root $_ } | Where-Object { Test-Path $_ } | Sort-Object { (Get-Item $_).LastWriteTime } -Descending
    if ($found) { $Exe = @($found)[0] }
}
if (-not (Test-Path $Exe)) { throw "circuitCad.exe not found: $Exe (build it first: cargo build -p app)" }

$ex = Join-Path $root "docs\examples"
$out = Join-Path $root "docs\images"
if ($Lang -ne "") {
    $out = Join-Path $out $Lang
    New-Item -ItemType Directory -Force $out | Out-Null
}

# name -> arguments (the file to open comes first)
$shots = [ordered]@{
    "schematic-dc"           = @("$ex\series_regulator.schjson", "--dc")
    "waveform"               = @("$ex\ne555_blinker.schjson", "--tran", "3", "5m", "--signals", "VCC,TH,CT,OUT")
    "bode"                   = @("$ex\rc_lowpass.schjson", "--ac", "10", "1Meg", "100")
    "board"                  = @("$ex\mixed_signal.ccproj", "--drc")
    "view3d"                 = @("$ex\mixed_signal.ccproj", "--3d")
    "order"                  = @("$ex\mixed_signal.ccproj", "--order")
    "guide"                  = @("--guide")
    "lesson"                 = @("--lesson", "divider", "--dc")
    "analysis-panel"         = @("$ex\series_regulator.schjson", "--dc", "--analyze")
    "requirements-buck"      = @("$ex\buck_converter.schjson", "--requirements")
    "mixed-signal-schematic" = @("$ex\mixed_signal.schjson")
    "mixed-signal-waveform"  = @("$ex\mixed_signal.schjson", "--tran", "8m", "10u", "--signals", "CLK,Q1,Q2,FILT")
    "prototype"              = @("$ex\pot_dimmer.schjson", "--proto", "--proto-power")
    "bench"                  = @("$ex\mixed_signal.ccproj", "--bench-tab", "power_on")
    "blocks"                 = @("$ex\arduino_blocks.schjson", "--proto", "--proto-sketch", "U1")
}

if ($Guide) {
    # the walkthrough "docs/first-board.html": one circuit from the schematic to the first power-on
    Push-Location $root
    & "target\debug\ccad.exe" "tools\first_board.ccad" | Out-Null
    $ok = $LASTEXITCODE -eq 0
    Pop-Location
    if (-not $ok) { throw "tools\first_board.ccad failed (cargo build -p cli)" }
    $out = Join-Path $out "guide"
    $first = Join-Path $root "target\first_board.ccproj"
    $shots = [ordered]@{
        "schematic" = @("$ex\pot_dimmer.schjson")
        "dc"        = @("$ex\pot_dimmer.schjson", "--dc")
        "proto"     = @("$ex\pot_dimmer.schjson", "--proto", "--proto-power")
        "board"     = @($first, "--drc")
        "3d"        = @($first, "--3d")
        "order"     = @($first, "--order")
        "assemble"  = @($first, "--bench-tab", "assemble")
        "poweron"   = @($first, "--bench-tab", "power_on")
    }
}

# the pointer out of the way: a net under it would light up in the picture
Add-Type -AssemblyName System.Windows.Forms
[System.Windows.Forms.Cursor]::Position = New-Object System.Drawing.Point(0, 5000)

$failed = @()
foreach ($name in $shots.Keys) {
    if ($Only -ne "" -and $name -ne $Only) { continue }
    $png = Join-Path $out "$name.png"
    $argv = @($shots[$name]) + @("--screenshot", $png, "--paper")
    if ($Lang -ne "") { $argv += @("--lang", $Lang) }
    $p = Start-Process -FilePath $Exe -ArgumentList $argv -PassThru
    if (-not $p.WaitForExit(120000)) {
        $p.Kill()
        $failed += $name
        Write-Host "TIMEOUT  $name"
    } elseif ($p.ExitCode -ne 0 -or -not (Test-Path $png)) {
        $failed += $name
        Write-Host "FAILED   $name (exit $($p.ExitCode))"
    } else {
        Write-Host ("ok       {0}  ({1:N0} KB)" -f $name, ((Get-Item $png).Length / 1KB))
    }
}
if (-not $Guide -and $Only -eq "") { python (Join-Path $PSScriptRoot "gen_spots.py") }
if ($failed.Count -gt 0) { exit 1 }

