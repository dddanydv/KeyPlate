$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

$root       = Split-Path -Parent $PSScriptRoot
$desktopSvg = Join-Path $root "assets\keyplate-icon.svg"
$mobileSvg  = Join-Path $root "assets\keyplate-icon-mobile.svg"
$desktopPng = Join-Path $root "assets\keyplate-icon-desktop.png"
$mobilePng  = Join-Path $root "assets\keyplate-icon-mobile.png"
$publicSvg  = Join-Path $root "apps\keyplate-ui\public\keyplate-icon.svg"
$iconsDir   = Join-Path $root "apps\keyplate-ui\src-tauri\icons"

$edge = @(
    "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe",
    "${env:ProgramFiles}\Microsoft\Edge\Application\msedge.exe"
) | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $edge) { throw "Microsoft Edge non trovato." }

function Render-SvgExact([string]$svgFile, [int]$px, [string]$outFile) {
    $svgText = Get-Content $svgFile -Raw -Encoding UTF8
    $tmpHtml = Join-Path $env:TEMP "kp-icon-$px.html"
    $tmpFull = Join-Path $env:TEMP "kp-icon-$px-raw.png"
    Remove-Item $tmpFull -ErrorAction SilentlyContinue

@"
<!doctype html>
<html>
<head>
<meta charset="utf-8">
<style>
  html, body { margin: 0; padding: 0; width: 1024px; height: 1024px; background: transparent; overflow: hidden; }
  svg { position: fixed; top: 0; left: 0; width: ${px}px; height: ${px}px; display: block; shape-rendering: geometricPrecision; }
</style>
</head>
<body>$svgText</body>
</html>
"@ | Set-Content -Encoding UTF8 $tmpHtml

    $uri = ([System.Uri]$tmpHtml).AbsoluteUri
    $args = @(
        "--headless=new",
        "--disable-gpu",
        "--force-device-scale-factor=1",
        "--hide-scrollbars",
        "--default-background-color=00000000",
        "--window-size=1024,1024",
        "--screenshot=$tmpFull",
        $uri
    )
    Start-Process -FilePath $edge -ArgumentList $args -Wait -NoNewWindow

    if (-not (Test-Path $tmpFull)) { throw "Render fallito per ${px}px" }

    $full = [System.Drawing.Bitmap]::new($tmpFull)
    try {
        if ($full.Width -eq $px -and $full.Height -eq $px) {
            $full.Save($outFile, [System.Drawing.Imaging.ImageFormat]::Png)
        } else {
            $rect = [System.Drawing.Rectangle]::new(0, 0, $px, $px)
            $cropped = $full.Clone($rect, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
            try {
                $cropped.Save($outFile, [System.Drawing.Imaging.ImageFormat]::Png)
            } finally {
                $cropped.Dispose()
            }
        }
    } finally {
        $full.Dispose()
        Remove-Item $tmpHtml, $tmpFull -ErrorAction SilentlyContinue
    }
}

# 1. Aggiorna SVG nella UI web e genera i master 1024x1024 (Desktop + Mobile)
Copy-Item $desktopSvg $publicSvg -Force
Render-SvgExact $desktopSvg 1024 $desktopPng
Render-SvgExact $mobileSvg  1024 $mobilePng

# 2. Genera l'intero set Tauri (.icns macOS, Store Windows, Android/iOS)
Push-Location (Join-Path $root "apps\keyplate-ui")
try {
    npm run tauri icon ..\..\assets\keyplate-icon-desktop.png
} finally {
    Pop-Location
}
# 3. Sovrascrive i PNG chiave e crea un icon.ico nativo a 9 taglie (100/125/150/200% DPI)
function Convert-PngToIcoFrame([string]$pngPath, [int]$size) {
    if ($size -ge 256) {
        return ,([System.IO.File]::ReadAllBytes($pngPath))
    }
    $bmp = [System.Drawing.Bitmap]::new($pngPath)
    $ms  = [System.IO.MemoryStream]::new()
    $bw  = [System.IO.BinaryWriter]::new($ms)
    try {
        $w = $bmp.Width
        $h = $bmp.Height
        $andStride = [int][Math]::Floor(($w + 31) / 32) * 4
        $imgSize = ($w * $h * 4) + ($andStride * $h)

        # BITMAPINFOHEADER (40 byte)
        $bw.Write([uint32]40)
        $bw.Write([int32]$w)
        $bw.Write([int32]($h * 2))
        $bw.Write([uint16]1)
        $bw.Write([uint16]32)
        $bw.Write([uint32]0)
        $bw.Write([uint32]$imgSize)
        $bw.Write([int32]0)
        $bw.Write([int32]0)
        $bw.Write([uint32]0)
        $bw.Write([uint32]0)

        # Pixel BGRA bottom-up
        for ($y = $h - 1; $y -ge 0; $y--) {
            for ($x = 0; $x -lt $w; $x++) {
                $px = $bmp.GetPixel($x, $y)
                $bw.Write([byte]$px.B)
                $bw.Write([byte]$px.G)
                $bw.Write([byte]$px.R)
                $bw.Write([byte]$px.A)
            }
        }

        # Maschera AND 1-bit bottom-up (padding a 4 byte)
        for ($y = $h - 1; $y -ge 0; $y--) {
            $row = New-Object byte[] $andStride
            for ($x = 0; $x -lt $w; $x++) {
                if ($bmp.GetPixel($x, $y).A -eq 0) {
                    $byteIdx = [int][Math]::Floor($x / 8)
                    $bitMask = 1 -shl (7 - ($x % 8))
                    $row[$byteIdx] = [byte]($row[$byteIdx] -bor $bitMask)
                }
            }
            $bw.Write($row)
        }

        $bw.Flush()
        return ,$ms.ToArray()
    } finally {
        $bw.Dispose()
        $ms.Dispose()
        $bmp.Dispose()
    }
}

$icoSizes = @(16, 20, 24, 32, 40, 48, 64, 128, 256)
$frames = @()
foreach ($s in $icoSizes) {
    $tmp = Join-Path $env:TEMP "kp-ico-$s.png"
    Render-SvgExact $desktopSvg $s $tmp
    [byte[]]$frameBytes = Convert-PngToIcoFrame $tmp $s
    Remove-Item $tmp -ErrorAction SilentlyContinue
    $frames += [pscustomobject]@{ Size = $s; Bytes = $frameBytes }
}

$icoPath = Join-Path $iconsDir "icon.ico"
$fs = [System.IO.File]::Create($icoPath)
$bw = [System.IO.BinaryWriter]::new($fs)
try {
    # Header ICONDIR
    $bw.Write([uint16]0)
    $bw.Write([uint16]1)
    $bw.Write([uint16]$frames.Count)

    $offset = [uint32](6 + 16 * $frames.Count)
    foreach ($f in $frames) {
        if ($f.Size -ge 256) { [byte]$dim = 0 } else { [byte]$dim = $f.Size }
        $bw.Write($dim)
        $bw.Write($dim)
        $bw.Write([byte]0)
        $bw.Write([byte]0)
        $bw.Write([uint16]1)
        $bw.Write([uint16]32)
        $bw.Write([uint32]$f.Bytes.Length)
        $bw.Write($offset)
        $offset += [uint32]$f.Bytes.Length
    }
    foreach ($f in $frames) {
        $bw.Write([byte[]]$f.Bytes)
    }
} finally {
    $bw.Dispose()
    $fs.Dispose()
}

# PNG desktop 1:1 per Linux (KDE/GNOME) e finestra Tauri
Render-SvgExact $desktopSvg  32 (Join-Path $iconsDir "32x32.png")
Render-SvgExact $desktopSvg 128 (Join-Path $iconsDir "128x128.png")
Render-SvgExact $desktopSvg 256 (Join-Path $iconsDir "128x128@2x.png")
Render-SvgExact $desktopSvg 512 (Join-Path $iconsDir "icon.png")

Write-Host "OK! Icone 1:1 generate per Windows (ICO 9 taglie), macOS (.icns), Linux (PNG) e Mobile (1024px opaco)."