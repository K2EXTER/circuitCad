# One screenshot of the app, to look at a change (the app's own --screenshot: it draws a few frames, saves the PNG and quits).
#
#   powershell -File tools/shot.ps1 -AppArgs "docs\examples\ne555_blinker.schjson --proto --proto-kind perf" -Out shot.png
#   powershell -File tools/shot.ps1 -AppArgs "..." -Out shot.png -Crop 0,30,400,330 -Scale 2   # a part of it, enlarged
#   ... -NoBuild                                                                                 # the exe built already
#   powershell -File tools/shot.ps1 -AppArgs "--lib-part LM358 || --lib-part 1N4001" -Out parts.png    # several: parts-1.png, parts-2.png
#   ... -Join                                                                                    # and all of them side by side in parts.png
#
# Builds the app (cargo build -p app), copies the exe to a folder of its own in TEMP and starts that copy (a running exe cannot
# be replaced: the next build would stop), waits for the picture (60 s at most). The app's arguments are one string: a list
# passed with -File is split wrongly. More flags of the app (--proto-back, --proto-tool, --shot-frames, --shot-zoom, ...): see
# crates/app/src/args/. Paths in -AppArgs are from the repository's folder.
param(
    [Parameter(Mandatory = $true)][string]$AppArgs,
    [Parameter(Mandatory = $true)][string]$Out,
    [string]$Crop,
    [double]$Scale = 1,
    [int]$Frames = 120,
    [switch]$NoBuild,
    [switch]$Join
)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $NoBuild) {
    Push-Location $root
    cargo build -q -p app
    $built = $LASTEXITCODE
    Pop-Location
    if ($built -ne 0) { throw "cargo build failed" }
}
$dir = Join-Path $env:TEMP 'circuitcad-shot'
New-Item -ItemType Directory -Force $dir | Out-Null
# A copy of its own for each build (named by the time it was built): the copy of the shot before may still be closing, or be held
# by the virus scanner, and need not be written again. Copies of older builds go when nothing holds them.
$built = Get-Item (Join-Path $root 'target\debug\circuitCad.exe')
$exe = Join-Path $dir ("circuitCad-{0}.exe" -f $built.LastWriteTimeUtc.Ticks)
if (-not (Test-Path $exe) -or (Get-Item $exe).Length -ne $built.Length) { Copy-Item $built.FullName $exe -Force }
Get-ChildItem $dir -Filter 'circuitCad*.exe' | Where-Object { $_.FullName -ne $exe } | ForEach-Object { try { Remove-Item $_.FullName -Force -ErrorAction Stop } catch {} }

function Save-Shot([string]$ShotArgs, [string]$out) {
    if (Test-Path $out) { Remove-Item $out }
    $p = Start-Process -FilePath $exe -ArgumentList "$ShotArgs --shot-frames $Frames --screenshot `"$out`"" -PassThru -WorkingDirectory $root
    if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "the app did not finish in 60 s" }
    if (-not (Test-Path $out)) { throw "no picture (exit code $($p.ExitCode)): $ShotArgs" }
    if ($Crop) {
        # (x,y,width,height as one string: an int list passed with -File arrives as one string)
        $c = $Crop.Split(',') | ForEach-Object { [int]$_ }
        if ($c.Count -ne 4) { throw "-Crop wants x,y,width,height" }
        Add-Type -AssemblyName System.Drawing
        $img = [System.Drawing.Image]::FromFile($out)
        $w = [int]($c[2] * $Scale); $h = [int]($c[3] * $Scale)
        $cut = New-Object System.Drawing.Bitmap $w, $h
        $g = [System.Drawing.Graphics]::FromImage($cut)
        $g.InterpolationMode = 'HighQualityBicubic'
        $g.DrawImage($img, (New-Object System.Drawing.Rectangle 0, 0, $w, $h), (New-Object System.Drawing.Rectangle $c[0], $c[1], $c[2], $c[3]), 'Pixel')
        $g.Dispose(); $img.Dispose()
        $cut.Save($out); $cut.Dispose()
    }
}

$out = [System.IO.Path]::GetFullPath($Out)
$shots = @($AppArgs -split '\s*\|\|\s*' | Where-Object { $_ })
if ($shots.Count -le 1) {
    Save-Shot $AppArgs $out
    Write-Output $out
    return
}
$files = @()
for ($i = 0; $i -lt $shots.Count; $i++) {
    $f = Join-Path (Split-Path $out) ("{0}-{1}{2}" -f [System.IO.Path]::GetFileNameWithoutExtension($out), ($i + 1), [System.IO.Path]::GetExtension($out))
    Save-Shot $shots[$i] $f
    $files += $f
}
if ($Join) {
    Add-Type -AssemblyName System.Drawing
    $ims = @($files | ForEach-Object { [System.Drawing.Image]::FromFile($_) })
    $gap = 8
    $w = [int]($ims | Measure-Object Width -Sum).Sum + $gap * ($ims.Count - 1)
    $h = [int]($ims | Measure-Object Height -Maximum).Maximum
    $all = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($all)
    $x = 0
    foreach ($im in $ims) { $g.DrawImage($im, $x, 0, $im.Width, $im.Height); $x += $im.Width + $gap; $im.Dispose() }
    $g.Dispose(); $all.Save($out); $all.Dispose()
    $files | ForEach-Object { Remove-Item $_ }
    Write-Output $out
} else {
    Write-Output $files
}
