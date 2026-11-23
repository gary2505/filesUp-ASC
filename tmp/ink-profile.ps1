param([string]$Path, [double]$From = 0.25, [double]$To = 0.9)
Add-Type -AssemblyName System.Drawing
$img = [System.Drawing.Image]::FromFile($Path)
$bmp = New-Object System.Drawing.Bitmap($img)
Write-Host ("size: " + $img.Width + "x" + $img.Height)
$y0 = [int]($img.Height * $From); $y1 = [int]($img.Height * $To)
$cols = New-Object 'int[]' $img.Width
for ($x = 0; $x -lt $img.Width; $x++) {
  $count = 0
  for ($y = $y0; $y -lt $y1; $y++) {
    $p = $bmp.GetPixel($x, $y)
    if (($p.R + $p.G + $p.B) -lt 380) { $count++ }
  }
  $cols[$x] = $count
}
$runs = New-Object System.Collections.ArrayList
$inRun = $false; $start = 0
for ($x = 0; $x -lt $img.Width; $x++) {
  if ($cols[$x] -gt 0 -and -not $inRun) { $start = $x; $inRun = $true }
  elseif ($cols[$x] -eq 0 -and $inRun) {
    $w = $x - $start
    if ($w -gt 3) { [void]$runs.Add(@($start, $x - 1)) }
    $inRun = $false
  }
}
Write-Host "ink runs (x ranges):"
foreach ($r in $runs) { Write-Host ("  " + $r[0] + " - " + $r[1] + "  width=" + ($r[1] - $r[0] + 1)) }
# row profile too: ink rows
$rows = New-Object 'int[]' $img.Height
for ($y = 0; $y -lt $img.Height; $y++) {
  $count = 0
  for ($x = 0; $x -lt $img.Width; $x++) {
    $p = $bmp.GetPixel($x, $y)
    if (($p.R + $p.G + $p.B) -lt 380) { $count++ }
  }
  $rows[$y] = $count
}
$rowRuns = New-Object System.Collections.ArrayList
$inRun = $false; $start = 0
for ($y = 0; $y -lt $img.Height; $y++) {
  if ($rows[$y] -gt 0 -and -not $inRun) { $start = $y; $inRun = $true }
  elseif ($rows[$y] -eq 0 -and $inRun) {
    if ($y - $start -gt 1) { [void]$rowRuns.Add(@($start, $y - 1)) }
    $inRun = $false
  }
}
Write-Host ("content rows span: " + $rowRuns[0][0] + " .. " + $rowRuns[$rowRuns.Count - 1][1] + " of " + $img.Height)
$bmp.Dispose(); $img.Dispose()
