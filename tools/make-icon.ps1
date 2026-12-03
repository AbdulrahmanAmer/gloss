# Draws the Gloss icon and writes assets/gloss.ico (16, 24, 32, 48, 64 as 32-bit BGRA; 256 as PNG).
# Run again at any time:  powershell -NoProfile -ExecutionPolicy Bypass -File tools\make-icon.ps1
# -PreviewDir <folder> also saves each size as gloss-<size>.png, plus the 16 px image enlarged 16 times.
param(
    [string]$OutIco = (Join-Path (Split-Path -Parent $PSScriptRoot) 'assets\gloss.ico'),
    [string]$PreviewDir = ''
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

$sizes = @(16, 24, 32, 48, 64, 256)

function New-Color([string]$hex) {
    [System.Drawing.Color]::FromArgb(255,
        [Convert]::ToInt32($hex.Substring(0, 2), 16),
        [Convert]::ToInt32($hex.Substring(2, 2), 16),
        [Convert]::ToInt32($hex.Substring(4, 2), 16))
}
$inkTop = New-Color '223A72'
$inkBottom = New-Color '111C3A'
$paper = New-Color 'FFFFFF'
$rule = New-Color 'A9B6D4'
$cover = New-Color '5C7AC4'
$warm = New-Color 'F5A524'

# The design is laid out on a 16 by 16 grid; every edge is snapped to a whole pixel of the size being drawn.
function New-Poly([double[]]$xy) {
    $pts = New-Object 'System.Drawing.PointF[]' ($xy.Length / 2)
    for ($i = 0; $i -lt $pts.Length; $i++) { $pts[$i] = New-Object System.Drawing.PointF ([single]$xy[2 * $i]), ([single]$xy[2 * $i + 1]) }
    , $pts
}

function New-GlossBitmap([int]$S) {
    $u = $S / 16.0
    $snap = { param($v) [Math]::Floor($v * $u + 0.5) }
    $bmp = New-Object System.Drawing.Bitmap $S, $S, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
    $g.Clear([System.Drawing.Color]::Transparent)

    # Rounded square.
    $r = [double](& $snap 3.25)
    $d = [single](2 * $r)
    $bg = New-Object System.Drawing.Drawing2D.GraphicsPath
    $bg.AddArc(0, 0, $d, $d, 180, 90)
    $bg.AddArc($S - $d, 0, $d, $d, 270, 90)
    $bg.AddArc($S - $d, $S - $d, $d, $d, 0, 90)
    $bg.AddArc(0, $S - $d, $d, $d, 90, 90)
    $bg.CloseFigure()
    $rect = New-Object System.Drawing.RectangleF 0, 0, $S, $S
    $ink = New-Object System.Drawing.Drawing2D.LinearGradientBrush $rect, $inkTop, $inkBottom, ([single]90)
    $g.FillPath($ink, $bg)

    # Open book: two pages that dip towards the spine.
    $cx = $S / 2.0
    $half = [Math]::Max(1.0, [Math]::Floor($S * 0.02 + 0.5))   # half of the gap at the spine
    $xo = [double](& $snap 2)          # outer edge of the left page
    $xi = $cx - $half                  # inner edge of the left page
    $yt = [double](& $snap 4)          # top of the page at its outer edge
    $yb = [double](& $snap 11)         # bottom of the page at its outer edge
    $dip = [double](& $snap 1)         # how far the page drops at the spine
    if ($S -lt 32) { $dip = 0.0 }      # a slope of one pixel only blurs a small image: keep every edge straight there
    # The cover shows as a band under the pages and in the gap at the spine.
    $band = [Math]::Max(1.0, [Math]::Floor(0.7 * $u + 0.5))
    $board = New-Object System.Drawing.SolidBrush $cover
    $g.FillPolygon($board, (New-Poly @($xo, ($yt + $band), $cx, ($yt + $dip + $band), ($S - $xo), ($yt + $band), ($S - $xo), ($yb + $band), $cx, ($yb + $dip + $band), $xo, ($yb + $band))))
    $board.Dispose()
    $white = New-Object System.Drawing.SolidBrush $paper
    $left = New-Poly @($xo, $yt, $xi, ($yt + $dip), $xi, ($yb + $dip), $xo, $yb)
    $right = New-Poly @(($S - $xo), $yt, ($S - $xi), ($yt + $dip), ($S - $xi), ($yb + $dip), ($S - $xo), $yb)
    $g.FillPolygon($white, $left)
    $g.FillPolygon($white, $right)

    # Lines of text, only where there are pixels to spare.
    if ($S -ge 48) {
        $grey = New-Object System.Drawing.SolidBrush $rule
        $t = [Math]::Max(1.0, [Math]::Floor(0.5 * $u + 0.5))
        $x1 = $xo + [double](& $snap 0.9)
        $x2 = $xi - [double](& $snap 0.8)
        foreach ($row in @(6.0, 7.75, 9.5)) {
            $y = [double](& $snap $row)
            $ya = $y + $dip * ($x1 - $xo) / ($xi - $xo)
            $yz = $y + $dip * ($x2 - $xo) / ($xi - $xo)
            $g.FillPolygon($grey, (New-Poly @($x1, $ya, $x2, $yz, $x2, ($yz + $t), $x1, ($ya + $t))))
            $g.FillPolygon($grey, (New-Poly @(($S - $x1), $ya, ($S - $x2), $yz, ($S - $x2), ($yz + $t), ($S - $x1), ($ya + $t))))
        }
        $grey.Dispose()
    }

    # The warm accent: a ribbon bookmark on the right page, standing a little above it.
    $bx1 = [double](& $snap 11)
    $bx2 = [double](& $snap 13)
    $by1 = [double](& $snap 3)
    $by2 = [double](& $snap 8)
    $amber = New-Object System.Drawing.SolidBrush $warm
    if ($S -ge 32) {
        $notch = ($bx2 - $bx1) / 2.0
        $g.FillPolygon($amber, (New-Poly @($bx1, $by1, $bx2, $by1, $bx2, ($by2 + $notch), (($bx1 + $bx2) / 2.0), $by2, $bx1, ($by2 + $notch))))
    } else {
        $g.FillRectangle($amber, [single]$bx1, [single]$by1, [single]($bx2 - $bx1), [single]($by2 - $by1))
    }

    $amber.Dispose(); $white.Dispose(); $ink.Dispose(); $bg.Dispose(); $g.Dispose()
    , $bmp
}

# One image of the .ico: a BITMAPINFOHEADER, the pixels bottom row first as BGRA, then an empty AND mask.
function Get-DibBytes([System.Drawing.Bitmap]$bmp) {
    $S = $bmp.Width
    $rect = New-Object System.Drawing.Rectangle 0, 0, $S, $S
    $data = $bmp.LockBits($rect, [System.Drawing.Imaging.ImageLockMode]::ReadOnly, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $pixels = New-Object byte[] ($S * $S * 4)
    for ($y = 0; $y -lt $S; $y++) {
        $row = [IntPtr]::Add($data.Scan0, $y * $data.Stride)
        [System.Runtime.InteropServices.Marshal]::Copy($row, $pixels, ($S - 1 - $y) * $S * 4, $S * 4)
    }
    $bmp.UnlockBits($data)
    $maskRow = [int]([Math]::Floor(($S + 31) / 32)) * 4
    $ms = New-Object System.IO.MemoryStream
    $w = New-Object System.IO.BinaryWriter $ms
    $w.Write([uint32]40); $w.Write([int32]$S); $w.Write([int32](2 * $S))
    $w.Write([uint16]1); $w.Write([uint16]32); $w.Write([uint32]0)
    $w.Write([uint32]($pixels.Length + $maskRow * $S))
    $w.Write([int32]0); $w.Write([int32]0); $w.Write([uint32]0); $w.Write([uint32]0)
    $w.Write($pixels)
    $w.Write((New-Object byte[] ($maskRow * $S)))
    $w.Flush()
    , $ms.ToArray()
}

function Get-PngBytes([System.Drawing.Bitmap]$bmp) {
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    , $ms.ToArray()
}

if ($PreviewDir) { New-Item -ItemType Directory -Force -Path $PreviewDir | Out-Null }
$images = @()
foreach ($S in $sizes) {
    $bmp = New-GlossBitmap $S
    if ($S -ge 256) { $bytes = Get-PngBytes $bmp } else { $bytes = Get-DibBytes $bmp }
    $images += , @{ Size = $S; Bytes = $bytes }
    if ($PreviewDir) {
        $bmp.Save((Join-Path $PreviewDir "gloss-$S.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        if ($S -eq 16) {
            $big = New-Object System.Drawing.Bitmap 256, 256, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
            $bg2 = [System.Drawing.Graphics]::FromImage($big)
            $bg2.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::NearestNeighbor
            $bg2.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::Half
            $bg2.DrawImage($bmp, 0, 0, 256, 256)
            $bg2.Dispose()
            $big.Save((Join-Path $PreviewDir 'gloss-16-x16.png'), [System.Drawing.Imaging.ImageFormat]::Png)
            $big.Dispose()
        }
    }
    $bmp.Dispose()
}

# The .ico file: ICONDIR, one ICONDIRENTRY per image, then the images.
New-Item -ItemType Directory -Force -Path (Split-Path -Parent $OutIco) | Out-Null
$out = New-Object System.IO.MemoryStream
$w = New-Object System.IO.BinaryWriter $out
$w.Write([uint16]0); $w.Write([uint16]1); $w.Write([uint16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($im in $images) {
    $side = [byte]($im.Size % 256)      # 256 is written as 0
    $w.Write($side); $w.Write($side); $w.Write([byte]0); $w.Write([byte]0)
    $w.Write([uint16]1); $w.Write([uint16]32)
    $w.Write([uint32]$im.Bytes.Length); $w.Write([uint32]$offset)
    $offset += $im.Bytes.Length
}
foreach ($im in $images) { $w.Write([byte[]]$im.Bytes) }
$w.Flush()
[System.IO.File]::WriteAllBytes($OutIco, $out.ToArray())
Write-Output ("wrote " + $OutIco + "  " + $out.Length + " bytes  sizes " + ($sizes -join ', '))
