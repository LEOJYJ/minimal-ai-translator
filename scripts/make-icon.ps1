# Generates assets/icon.ico (multi-size) and assets/icon-256.png.
# Run: powershell -ExecutionPolicy Bypass -File scripts/make-icon.ps1
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$assets = Join-Path $root 'assets'
New-Item -ItemType Directory -Force -Path $assets | Out-Null

$bgTop = [System.Drawing.ColorTranslator]::FromHtml('#24272C')
$bgBottom = [System.Drawing.ColorTranslator]::FromHtml('#141517')
$accent = [System.Drawing.ColorTranslator]::FromHtml('#4C9AFF')
$fg = [System.Drawing.ColorTranslator]::FromHtml('#F2F4F7')
$sizes = 16, 20, 24, 32, 40, 48, 64, 128, 256

function New-IconBitmap([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap($size, $size, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::AntiAlias
    $g.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.Clear([System.Drawing.Color]::Transparent)

    # Rounded square background.
    $r = [Math]::Max(2.0, $size * 0.22)
    $path = New-Object System.Drawing.Drawing2D.GraphicsPath
    $d = $r * 2
    $path.AddArc(0, 0, $d, $d, 180, 90)
    $path.AddArc($size - $d, 0, $d, $d, 270, 90)
    $path.AddArc($size - $d, $size - $d, $d, $d, 0, 90)
    $path.AddArc(0, $size - $d, $d, $d, 90, 90)
    $path.CloseFigure()
    $brush = New-Object System.Drawing.Drawing2D.LinearGradientBrush(
        (New-Object System.Drawing.Point(0, 0)),
        (New-Object System.Drawing.Point(0, $size)),
        $bgTop, $bgBottom)
    $g.FillPath($brush, $path)

    $penWidth = [Math]::Max(1.2, $size * 0.055)
    $pen = New-Object System.Drawing.Pen($accent, $penWidth)
    $pen.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
    $pen.EndCap = [System.Drawing.Drawing2D.LineCap]::Round

    if ($size -lt 32) {
        # Tiny sizes: a single bold double arrow, no glyphs.
        $y = $size * 0.5
        $x1 = $size * 0.2
        $x2 = $size * 0.8
        $thick = New-Object System.Drawing.Pen($accent, [Math]::Max(1.6, $size * 0.14))
        $thick.StartCap = [System.Drawing.Drawing2D.LineCap]::Round
        $thick.EndCap = [System.Drawing.Drawing2D.LineCap]::Round
        $g.DrawLine($thick, $x1, $y, $x2, $y)
        $h = $size * 0.17
        $g.DrawLine($thick, $x1, $y, $x1 + $h, $y - $h)
        $g.DrawLine($thick, $x1, $y, $x1 + $h, $y + $h)
        $g.DrawLine($thick, $x2, $y, $x2 - $h, $y - $h)
        $g.DrawLine($thick, $x2, $y, $x2 - $h, $y + $h)
        $thick.Dispose()
    } else {
        # A <-> 文, with a double arrow underneath.
        $fontSize = $size * 0.42
        $fontLatin = New-Object System.Drawing.Font('Segoe UI', $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
        $fontHan = New-Object System.Drawing.Font('Microsoft YaHei UI', $fontSize, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
        $sf = New-Object System.Drawing.StringFormat
        $sf.Alignment = [System.Drawing.StringAlignment]::Center
        $sf.LineAlignment = [System.Drawing.StringAlignment]::Center
        $glyphTop = $size * 0.06
        $glyphH = $size * 0.52
        $latinRect = New-Object System.Drawing.RectangleF(($size * 0.06), $glyphTop, ($size * 0.42), $glyphH)
        $hanRect = New-Object System.Drawing.RectangleF(($size * 0.52), $glyphTop, ($size * 0.42), $glyphH)
        $fgBrush = New-Object System.Drawing.SolidBrush($fg)
        $g.DrawString('A', $fontLatin, $fgBrush, $latinRect, $sf)
        $g.DrawString([char]0x6587, $fontHan, $fgBrush, $hanRect, $sf)
        $fgBrush.Dispose()
        $fontLatin.Dispose()
        $fontHan.Dispose()

        $y = $size * 0.78
        $x1 = $size * 0.2
        $x2 = $size * 0.8
        $g.DrawLine($pen, $x1, $y, $x2, $y)
        $h = $size * 0.10
        $g.DrawLine($pen, $x1, $y, $x1 + $h, $y - $h)
        $g.DrawLine($pen, $x1, $y, $x1 + $h, $y + $h)
        $g.DrawLine($pen, $x2, $y, $x2 - $h, $y - $h)
        $g.DrawLine($pen, $x2, $y, $x2 - $h, $y + $h)
    }

    $pen.Dispose()
    $brush.Dispose()
    $path.Dispose()
    $g.Dispose()
    return $bmp
}

$images = @()
foreach ($s in $sizes) {
    $bmp = New-IconBitmap $s
    $ms = New-Object System.IO.MemoryStream
    $bmp.Save($ms, [System.Drawing.Imaging.ImageFormat]::Png)
    $images += ,@($s, $ms.ToArray())
    if ($s -eq 256) { $bmp.Save((Join-Path $assets 'icon-256.png'), [System.Drawing.Imaging.ImageFormat]::Png) }
    $bmp.Dispose()
    $ms.Dispose()
}

# ICO container with PNG-compressed entries (Vista+).
$icoPath = Join-Path $assets 'icon.ico'
$fs = [System.IO.File]::Create($icoPath)
$bw = New-Object System.IO.BinaryWriter($fs)
$bw.Write([UInt16]0)
$bw.Write([UInt16]1)
$bw.Write([UInt16]$images.Count)
$offset = 6 + 16 * $images.Count
foreach ($img in $images) {
    $s = $img[0]
    $data = $img[1]
    $dim = if ($s -ge 256) { 0 } else { $s }
    $bw.Write([Byte]$dim)
    $bw.Write([Byte]$dim)
    $bw.Write([Byte]0)
    $bw.Write([Byte]0)
    $bw.Write([UInt16]1)
    $bw.Write([UInt16]32)
    $bw.Write([UInt32]$data.Length)
    $bw.Write([UInt32]$offset)
    $offset += $data.Length
}
foreach ($img in $images) { $bw.Write($img[1]) }
$bw.Flush()
$bw.Dispose()
$fs.Dispose()

$len = (Get-Item $icoPath).Length
"icon.ico written: $len bytes, $($images.Count) sizes"
