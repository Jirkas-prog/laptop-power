using namespace System.Drawing
using namespace System.Drawing.Drawing2D
using namespace System.Drawing.Imaging
using namespace System.IO

# Rebuild the native multi-resolution icon from its vector paths.
[CmdletBinding()]
param(
    [string]$Output = (Join-Path $PSScriptRoot 'app.ico'),
    [string]$Preview
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

function New-PowerShield([single]$Scale, [single]$Shift) {
    $p = [GraphicsPath]::new()
    $p.AddArc(2,2,43,43,180,90)
    $p.AddArc(55,2,43,43,270,90)
    $p.AddArc(55,55,43,43,0,90)
    $p.AddArc(2,55,43,43,90,90)
    $p.CloseFigure()
    $t = [Matrix]::new($Scale,0,0,$Scale,50*(1-$Scale),50*(1-$Scale)+$Shift)
    $p.Transform($t)
    $t.Dispose()
    return $p
}

function New-PowerFrame([int]$Size) {
    $n = [Math]::Max(640,$Size*5)
    $canvas = [Bitmap]::new($n,$n, [PixelFormat]::Format32bppPArgb)
    $g = [Graphics]::FromImage($canvas)
    $g.ScaleTransform($n/100,$n/100)
    $g.SmoothingMode = [SmoothingMode]::AntiAlias
    $g.PixelOffsetMode = [PixelOffsetMode]::Half
    $small = $Size -le 24
    $edge = New-PowerShield 1 0
    $rim = New-PowerShield 0.974 -0.6
    $face = New-PowerShield $(if ($small) {0.974} else {0.925}) -0.2
    $ink = [LinearGradientBrush]::new([Point]::new(34,0),[Point]::new(66,98),
        [Color]::FromArgb(41,143,255),[Color]::FromArgb(1,48,153))
    $g.FillPath($ink,$edge)
    $ink.Dispose()
    if (!$small) {
        $rimLight = [LinearGradientBrush]::new([Point]::new(43,0),[Point]::new(57,95),
            [Color]::FromArgb(195,237,255),[Color]::FromArgb(36,111,241))
        $g.FillPath($rimLight,$rim)
        $rimLight.Dispose()
    }
    $blue = [LinearGradientBrush]::new([Point]::new(22,4),[Point]::new(78,93),
        [Color]::White,[Color]::Blue)
    $stops = [ColorBlend]::new(4)
    $stops.Colors = [Color[]]@([Color]::FromArgb(36,168,255),[Color]::FromArgb(11,115,253),
        [Color]::FromArgb(21,83,225),[Color]::FromArgb(4,44,154))
    $stops.Positions = [single[]]@(0,0.36,0.66,1)
    $blue.InterpolationColors = $stops
    $g.FillPath($blue,$face)
    $blue.Dispose()
    if (!$small) {
        $g.SetClip($face)
        $sweep = [GraphicsPath]::new()
        $sweep.AddBezier(4,82, 55,75, 79,56, 95,13)
        $sweep.AddLine(103,10, 102,99)
        $sweep.AddLine(102,99, 0,99)
        $sweep.CloseFigure()
        $light = [LinearGradientBrush]::new([Point]::new(14,86),[Point]::new(97,16),
            [Color]::FromArgb(20,0,38,172),[Color]::FromArgb(116,46,194,255))
        $g.FillPath($light,$sweep)
        $sweep.Dispose()
        $light.Dispose()
        $g.ResetClip()
    }
    $rim.Dispose()
    $face.Dispose()
    $edge.Dispose()

    $bolt=[GraphicsPath]::new()
    $bolt.AddPolygon([PointF[]]@([PointF]::new(54,13),[PointF]::new(22,56),[PointF]::new(46,56),[PointF]::new(38,88),[PointF]::new(79,40),[PointF]::new(54,40),[PointF]::new(67,13)))
    $bolt.CloseFigure()
    if (!$small) {
        $g.TranslateTransform(0,2)
        $shadow=[SolidBrush]::new([Color]::FromArgb(96,0,30,125))
        $g.FillPath($shadow,$bolt)
        $shadow.Dispose()
        $g.TranslateTransform(0,-2)
    }
    $g.FillPath([Brushes]::White,$bolt)
    $bolt.Dispose()
    $g.Dispose()

    $frame = [Bitmap]::new($Size,$Size,[PixelFormat]::Format32bppArgb)
    $out = [Graphics]::FromImage($frame)
    $out.InterpolationMode = [InterpolationMode]::HighQualityBicubic
    $out.PixelOffsetMode = [PixelOffsetMode]::Half
    $out.DrawImage($canvas,0,0,$Size,$Size)
    $out.Dispose()
    $canvas.Dispose()
    return $frame
}

# Use 32-bit DIBs with matching AND masks for small images and PNG for large ones.
function Get-PowerPayload([Bitmap]$Frame) {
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

$sizes = 16,20,24,28,32,36,40,42,44,48,56,60,64,70,72,80,96,128,256
$index = [MemoryStream]::new()
$writer = [BinaryWriter]::new($index)
$writer.Write([int]65536)
$writer.Write([uint16]$sizes.Count)
$frames = [MemoryStream]::new()
foreach ($s in $sizes) {
    $frame = New-PowerFrame $s
    $bytes = Get-PowerPayload $frame
    if ($s -eq 256 -and $Preview) { [File]::WriteAllBytes($Preview,$bytes) }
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
