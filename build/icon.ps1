using namespace System.Drawing
using namespace System.Drawing.Drawing2D
using namespace System.Drawing.Imaging
using namespace System.IO

# The artwork uses a 100-unit square. Render each size separately for Windows.
[CmdletBinding()]
param(
    [string]$Output = (Join-Path $PSScriptRoot 'app.ico'),
    [string]$Preview
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, WindowsBase, PresentationCore

function New-Frame([int]$Size) {
    $canvas = [Windows.Media.DrawingVisual]::new()
    $dc = $canvas.RenderOpen()
    $s = [Math]::Max(256, $Size * 2)
    $dc.PushTransform([Windows.Media.ScaleTransform]::new($s/100.0,$s/100.0))
    function Paint-Path([string]$Color, [string]$Data, [double]$Width=0) {
        $brush = [Windows.Media.BrushConverter]::new().ConvertFromString("#$Color")
        $pen = $null
        if ($Width) {
            $pen = [Windows.Media.Pen]::new($brush,$Width)
            $pen.LineJoin = $pen.StartLineCap = $pen.EndLineCap = 'Round'
            $brush = $null
        }
        $dc.DrawGeometry($brush, $pen, [Windows.Media.Geometry]::Parse($Data))
    }
    function Paint-Dot($x,$y,$r,$color) {
        $dc.DrawEllipse([Windows.Media.BrushConverter]::new().ConvertFromString("#$color"),$null,[Windows.Point]::new($x,$y),$r,$r)
    }
    $ink='073F40'
    $tile=[Windows.Media.LinearGradientBrush]::new([Windows.Media.Color]'#CCFFF0',[Windows.Media.Color]'#52D4B5',67.0)
    $dc.DrawRoundedRectangle($tile,$null,[Windows.Rect]::new(1,1,98,98),24,24)
    $fine=$Size -ge 36
    $small=$Size -lt 24
    # A lightning bolt in the fold of a pair of leaves.
    Paint-Path $ink 'M20,67 Q3,41 28,12 Q57,14 69,33 Q80,29 89,30 Q89,81 51,86 Q33,86 24,76 L13,87 Q9,90 8,83 Z'
    Paint-Path '3CAC94' 'M25,63 Q10,41 30,19 Q51,23 62,36 L53,39 31,28 43,44 Z'
    Paint-Path '1B806F' 'M37,76 Q69,76 82,37 Q80,90 37,76'
    Paint-Path 'FCFFF7' 'M55,21 L23,57 43,57 32,83 73,40 51,40 63,21 Z'
    if ($fine) {
        Paint-Path 'F7FFDD' 'M78,7 L80,14 87,16 80,18 78,25 76,18 69,16 76,14 Z'
        Paint-Dot 15 20 2.4 'FFFFFF'
    }
    $dc.Pop()
    $dc.Close()
    $render=[Windows.Media.Imaging.RenderTargetBitmap]::new($s,$s,96,96,[Windows.Media.PixelFormats]::Pbgra32)
    $render.Render($canvas)
    $img=[Bitmap]::new($s,$s,[PixelFormat]::Format32bppPArgb)
    $mem=$img.LockBits([Rectangle]::new(0,0,$s,$s),[ImageLockMode]::WriteOnly,$img.PixelFormat)
    $render.CopyPixels([Windows.Int32Rect]::Empty,$mem.Scan0,$s*$mem.Stride,$mem.Stride)
    $img.UnlockBits($mem)
    $frame=[Bitmap]::new($Size,$Size)
    $g=[Graphics]::FromImage($frame)
    $g.InterpolationMode=[InterpolationMode]::HighQualityBicubic
    $g.PixelOffsetMode=[PixelOffsetMode]::Half
    $g.DrawImage($img,0,0,$Size,$Size)
    $g.Dispose()
    $img.Dispose()
    return $frame
}

# Use 32-bit DIBs with matching AND masks for small images and PNG for large ones.
function Get-Payload([Bitmap]$Frame) {
    $size = $Frame.Width
    $stream = [MemoryStream]::new()
    if ($size -gt 48) {
        $Frame.Save($stream,[ImageFormat]::Png)
    } else {
        $bin = [BinaryWriter]::new($stream)
        foreach ($v in @(40,$size,($size*2),0x00200001,0,($size*$size*4),0,0,0,0)) {
            $bin.Write([int]$v)
        }
        $stride = 4*[int][Math]::Ceiling($size/32)
        $mask = [byte[]]::new($size*$stride)
        for ($row=0;$row -lt $size;$row++) {
            for ($col=0;$col -lt $size;$col++) {
                $c = $Frame.GetPixel($col,$size-1-$row)
                $bin.Write($c.ToArgb())
                if ($c.A -eq 0) {
                    $position = $row*$stride+($col -shr 3)
                    $mask[$position] = $mask[$position] -bor (128 -shr ($col%8))
                }
            }
        }
        $bin.Write($mask)
        $bin.Flush()
        $bin.Dispose()
    }
    $bytes = $stream.ToArray()
    $stream.Dispose()
    return ,$bytes
}

if ($Preview) {
    $previewFrame = New-Frame 512
    $previewFrame.Save($Preview,[ImageFormat]::Png)
    $previewFrame.Dispose()
}
$sizes = 16,20,24,28,32,36,40,42,44,48,56,60,64,70,72,80,96,128,256
$index = [MemoryStream]::new()
$writer = [BinaryWriter]::new($index)
$writer.Write([int]65536)
$writer.Write([uint16]$sizes.Count)
$frames = [MemoryStream]::new()
foreach ($s in $sizes) {
    $frame = New-Frame $s
    $bytes = Get-Payload $frame
    $frame.Dispose()
    $writer.Write([byte]($s%256))
    $writer.Write([byte]($s%256))
    $writer.Write([uint16]0)
    $writer.Write([uint16]1)
    $writer.Write([uint16]32)
    $writer.Write([uint32]$bytes.Length)
    $writer.Write([uint32](6+16*$sizes.Count+$frames.Length))
    $frames.Write($bytes,0,$bytes.Length)
}
$writer.Write($frames.ToArray())
$writer.Flush()
[File]::WriteAllBytes($Output,$index.ToArray())
$writer.Dispose()
$frames.Dispose()
$index.Dispose()
