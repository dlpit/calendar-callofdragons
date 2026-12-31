# Thay icon app + icon khay hệ thống của Calendar Callofdragons bằng một ảnh bất kỳ .
#   powershell -ExecutionPolicy Bypass -File scripts\use-icon.ps1 -Image "C:\...\anh.png"
#   powershell -ExecutionPolicy Bypass -File scripts\use-icon.ps1 -Reset
# Ảnh không vuông được đặt giữa nền trong suốt; ảnh nhỏ được phóng lên 1024px bằng nội suy bicubic.
# Sau khi thay icon cần build lại (BUILD_WINDOWS.bat) để icon vào file .exe.
param([string]$Image = '', [switch]$Reset)

$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Drawing

$root = Split-Path -Parent $PSScriptRoot
$icons = Join-Path $root 'src-tauri\icons'
$defaults = Join-Path $PSScriptRoot 'icon-default'
$source = Join-Path $root 'app-icon.png'

function New-Canvas([int]$size) {
    $bmp = New-Object System.Drawing.Bitmap $size, $size, ([System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
    $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
    $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
    $g.CompositingQuality = [System.Drawing.Drawing2D.CompositingQuality]::HighQuality
    $g.Clear([System.Drawing.Color]::Transparent)
    return @($bmp, $g)
}

# Vẽ ảnh vừa khít khung vuông $size, giữ tỉ lệ; $attrs để vẽ bản xám cho icon "tạm tắt nhắc"
function Save-Square($img, [int]$size, [string]$path, $attrs = $null) {
    $bmp, $g = New-Canvas $size
    $scale = $size / [Math]::Max($img.Width, $img.Height)
    $w = [int][Math]::Round($img.Width * $scale)
    $h = [int][Math]::Round($img.Height * $scale)
    $rect = New-Object System.Drawing.Rectangle ([int](($size - $w) / 2)), ([int](($size - $h) / 2)), $w, $h
    if ($attrs) { $g.DrawImage($img, $rect, 0, 0, $img.Width, $img.Height, [System.Drawing.GraphicsUnit]::Pixel, $attrs) }
    else { $g.DrawImage($img, $rect, 0, 0, $img.Width, $img.Height, [System.Drawing.GraphicsUnit]::Pixel) }
    $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
}

if ($Reset) {
    Copy-Item (Join-Path $defaults 'app-icon.png') $source -Force
    Copy-Item (Join-Path $defaults 'tray.png') (Join-Path $icons 'tray.png') -Force
    Copy-Item (Join-Path $defaults 'tray-muted.png') (Join-Path $icons 'tray-muted.png') -Force
} else {
    if (-not $Image -or -not (Test-Path -LiteralPath $Image)) { throw "Không tìm thấy ảnh: $Image" }
    $img = [System.Drawing.Image]::FromFile((Resolve-Path -LiteralPath $Image).Path)
    try {
        Save-Square $img 1024 $source
        Save-Square $img 32 (Join-Path $icons 'tray.png')
        # Icon khay khi tạm tắt nhắc: ảnh xám, mờ còn 55%
        $m = New-Object System.Drawing.Imaging.ColorMatrix
        $m.Matrix00 = 0.30; $m.Matrix01 = 0.30; $m.Matrix02 = 0.30
        $m.Matrix10 = 0.59; $m.Matrix11 = 0.59; $m.Matrix12 = 0.59
        $m.Matrix20 = 0.11; $m.Matrix21 = 0.11; $m.Matrix22 = 0.11
        $m.Matrix33 = 0.55; $m.Matrix44 = 1
        $attrs = New-Object System.Drawing.Imaging.ImageAttributes
        $attrs.SetColorMatrix($m)
        Save-Square $img 32 (Join-Path $icons 'tray-muted.png') $attrs
    } finally { $img.Dispose() }
}

# Sinh lại bộ icon app (.ico nhiều cỡ, png, icns) từ app-icon.png
Push-Location $root
try {
    npx.cmd tauri icon app-icon.png -o src-tauri/icons
    if ($LASTEXITCODE -ne 0) { throw 'tauri icon lỗi' }
} finally { Pop-Location }
# Bản Windows không cần icon Android/iOS
foreach ($d in 'android', 'ios') { $p = Join-Path $icons $d; if (Test-Path $p) { Remove-Item $p -Recurse -Force } }
Write-Host 'Đã cập nhật icon. Build lại để áp dụng.' -ForegroundColor Green
