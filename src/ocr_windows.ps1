$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

function Reply($value) {
    [Console]::WriteLine((ConvertTo-Json -InputObject $value -Depth 6 -Compress))
}

try {
    $request = $env:HS_BG_OCR_REQUEST | ConvertFrom-Json
    Add-Type -AssemblyName System.Drawing
    $bitmap = $null
    $graphics = $null
    $regions = @()
    $testMode = $request.mode -in @('test', 'test-hero', 'test-deck')
    try {
        if ($testMode) {
            if ($request.mode -eq 'test-hero') {
                # A small banner in a full game-sized synthetic viewport. No game assets.
                $bitmap = New-Object System.Drawing.Bitmap(1280, 720)
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                $graphics.Clear([System.Drawing.Color]::FromArgb(13, 14, 20))
                $brush = New-Object System.Drawing.SolidBrush([System.Drawing.Color]::FromArgb(92, 29, 113))
                $title = New-Object System.Drawing.Font('Georgia', 19, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
                $tribes = New-Object System.Drawing.Font('Segoe UI', 12, [System.Drawing.FontStyle]::Bold, [System.Drawing.GraphicsUnit]::Pixel)
                $format = New-Object System.Drawing.StringFormat
                $format.Alignment = [System.Drawing.StringAlignment]::Center
                $graphics.TextRenderingHint = [System.Drawing.Text.TextRenderingHint]::AntiAliasGridFit
                try {
                    $graphics.FillRectangle($brush, 490, 55, 300, 100)
                    $graphics.DrawString('Choose a Hero', $title, [System.Drawing.Brushes]::White, 640, 72, $format)
                    $graphics.DrawString('Aberrations, Beasts,', $tribes, [System.Drawing.Brushes]::White, 640, 97, $format)
                    $graphics.DrawString('Dragons, Elementals,', $tribes, [System.Drawing.Brushes]::White, 640, 113, $format)
                    $graphics.DrawString('Quilboar', $tribes, [System.Drawing.Brushes]::White, 640, 129, $format)
                } finally { $brush.Dispose(); $title.Dispose(); $tribes.Dispose(); $format.Dispose() }
            } elseif ($request.mode -eq 'test-deck') {
                $bitmap = New-Object System.Drawing.Bitmap(1920, 1080)
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                $graphics.Clear([System.Drawing.Color]::FromArgb(46, 47, 48))
                $font = New-Object System.Drawing.Font('Segoe UI', 12)
                try {
                    $labels = @('In this game:', 'Beasts, Dragons, Murlocs,', 'Quilboar, Undead', 'Not in this game:', 'Aberrations, Demons,', 'Elementals, Mechs, Pirates')
                    for ($i=0; $i -lt $labels.Length; $i++) {
                        $y = 270 + $i * 27 + [int]($i -ge 3) * 35
                        $graphics.DrawString($labels[$i], $font, [System.Drawing.Brushes]::White, 1380, $y)
                        $graphics.DrawString('Roll 1', $font, [System.Drawing.Brushes]::White, 1180, $y)
                        $graphics.DrawString('Other text', $font, [System.Drawing.Brushes]::White, 1680, $y)
                    }
                } finally { $font.Dispose() }
            } else {
                # Test only: artificial text; no desktop capture or game assets.
                $bitmap = New-Object System.Drawing.Bitmap(600, 220)
                $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
                $graphics.Clear([System.Drawing.Color]::FromArgb(35, 38, 35))
                $font = New-Object System.Drawing.Font('Segoe UI', 18)
                try {
                    $graphics.DrawString('In this game:', $font, [System.Drawing.Brushes]::White, 20, 12)
                    $graphics.DrawString('Beasts, Dragons, Murlocs,', $font, [System.Drawing.Brushes]::White, 20, 44)
                    $graphics.DrawString('Quilboar, Undead', $font, [System.Drawing.Brushes]::White, 20, 75)
                    $graphics.DrawString('Not in this game:', $font, [System.Drawing.Brushes]::White, 20, 120)
                    $graphics.DrawString('Aberrations, Demons,', $font, [System.Drawing.Brushes]::White, 20, 150)
                    $graphics.DrawString('Elementals, Mechs, Pirates', $font, [System.Drawing.Brushes]::White, 20, 180)
                } finally { $font.Dispose() }
            }
            $width = $bitmap.Width; $height = $bitmap.Height
            $cursorX = [int]($width * 0.9); $cursorY = [int]($height * 0.5)
            if ($request.mode -eq 'test-deck') { $cursorX = 1620; $cursorY = 380 }
        } else {
            if ($request.mode -notin @('hero', 'deck')) { throw 'Invalid capture mode' }
            Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class HsOcrWindow {
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left,Top,Right,Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hwnd, ref Point point);
    [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
}
"@
            try { $null = [HsOcrWindow]::SetProcessDpiAwarenessContext([IntPtr](-4)) } catch {}
            $window = [IntPtr]([long]$request.hwnd)
            function Is-GameForeground {
                $owner = [uint32]0
                $null = [HsOcrWindow]::GetWindowThreadProcessId($window, [ref]$owner)
                return ($window -ne [IntPtr]::Zero -and [HsOcrWindow]::GetForegroundWindow() -eq $window -and $owner -eq [uint32]$request.pid)
            }
            if (-not (Is-GameForeground)) { Reply @{ scans = @(); note = 'game lost focus before capture' }; exit }
            $rect = New-Object HsOcrWindow+Rect
            $origin = New-Object HsOcrWindow+Point
            if (-not [HsOcrWindow]::GetClientRect($window, [ref]$rect) -or -not [HsOcrWindow]::ClientToScreen($window, [ref]$origin)) {
                Reply @{ scans = @(); note = 'could not locate the game client' }; exit
            }
            $width = $rect.Right - $rect.Left; $height = $rect.Bottom - $rect.Top
            if ($width -lt 100 -or $height -lt 100 -or [long]$width * $height -gt 30000000) {
                Reply @{ scans = @(); note = 'unsupported game client size' }; exit
            }
            $cursor = New-Object HsOcrWindow+Point
            if ([HsOcrWindow]::GetCursorPos([ref]$cursor)) {
                $cursorX = [Math]::Max(0, [Math]::Min($width - 1, $cursor.X - $origin.X))
                $cursorY = [Math]::Max(0, [Math]::Min($height - 1, $cursor.Y - $origin.Y))
            } else { $cursorX = [int]($width * 0.9); $cursorY = [int]($height * 0.5) }
            $bitmap = New-Object System.Drawing.Bitmap($width, $height, [System.Drawing.Imaging.PixelFormat]::Format32bppRgb)
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            if (-not (Is-GameForeground)) { Reply @{ scans = @(); note = 'game lost focus before capture' }; exit }
            # Capture immediately, before WinRT engine initialization. Screen data stays in memory.
            $graphics.CopyFromScreen($origin.X, $origin.Y, 0, 0, $bitmap.Size)
            if (-not (Is-GameForeground)) { Reply @{ scans = @(); note = 'game lost focus during capture' }; exit }
        }
        $graphics.Dispose(); $graphics = $null

        function Region([string]$kind, [double]$left, [double]$top, [double]$right, [double]$bottom, [double]$scale, [bool]$contrast) {
            $x = [int][Math]::Floor([Math]::Max(0, [Math]::Min($width - 1, $left)))
            $y = [int][Math]::Floor([Math]::Max(0, [Math]::Min($height - 1, $top)))
            $w = [int][Math]::Ceiling([Math]::Min($width, $right) - $x)
            $h = [int][Math]::Ceiling([Math]::Min($height, $bottom) - $y)
            if ($w -ge 20 -and $h -ge 20) {
                return @{ kind=$kind; rect=(New-Object System.Drawing.Rectangle($x,$y,$w,$h)); scale=$scale; contrast=$contrast }
            }
        }
        # Hearthstone centers a fixed playfield even on ultrawide displays.
        $field = [Math]::Min([double]$height, $width * 0.75)
        $cx = $width * 0.5
        $top = ($height - $field) * 0.5
        if ($request.mode -in @('hero', 'test-hero')) {
            $regions += Region 'hero-list' ($cx-$field*.134) ($top+$field*.132) ($cx+$field*.134) ($top+$field*.206) 5.0 $true
            $regions += Region 'hero' ($cx-$field*.18) ($top+$field*.085) ($cx+$field*.18) ($top+$field*.215) 3.2 $false
        } elseif ($request.mode -eq 'test') {
            $regions += Region 'deck' 0 0 $width $height 1.5 $false
        } else {
            # Isolate Bob's tooltip from neighbouring card text and the HUD.
            $regions += Region 'deck' ($cx+$field*.32) ($top+$field*.075) ($cx+$field*.61) ($top+$field*.65) 3.0 $false
            $regions += Region 'deck-contrast' ($cursorX-$field*.32) ($cursorY-$field*.31) ($cursorX+$field*.05) ($cursorY+$field*.31) 2.4 $true
        }
        Add-Type -AssemblyName System.Runtime.WindowsRuntime
        $null = [Windows.Media.Ocr.OcrEngine, Windows.Foundation, ContentType=WindowsRuntime]
        $null = [Windows.Globalization.Language, Windows.Foundation, ContentType=WindowsRuntime]
        $null = [Windows.Graphics.Imaging.BitmapDecoder, Windows.Foundation, ContentType=WindowsRuntime]
        $null = [Windows.Graphics.Imaging.SoftwareBitmap, Windows.Foundation, ContentType=WindowsRuntime]
        $asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
            $_.Name -eq 'AsTask' -and $_.IsGenericMethodDefinition -and
            $_.GetGenericArguments().Length -eq 1 -and $_.GetParameters().Length -eq 1 -and
            $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
        } | Select-Object -First 1
        function Await-Operation($operation, [Type]$resultType) {
            $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
            if (-not $task.Wait(5000)) { throw 'Windows OCR operation timed out' }
            $task.GetAwaiter().GetResult()
        }
        $languages = @([Windows.Media.Ocr.OcrEngine]::AvailableRecognizerLanguages | Where-Object {
            $_.LanguageTag -match '^(en|ru)(-|$)'
        } | Group-Object { $_.LanguageTag.Split('-')[0] } | ForEach-Object { $_.Group[0] })
        if ($languages.Count -eq 0) { Reply @{ error = 'Install an English or Russian Windows OCR language pack' }; exit }
        $engines = @($languages | ForEach-Object { [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage($_) } | Where-Object { $null -ne $_ })
        $scans = @()
        foreach ($region in $regions) {
            if ($null -eq $region) { continue }
            $rect = $region.rect
            $max = [Windows.Media.Ocr.OcrEngine]::MaxImageDimension
            $scale = [Math]::Min($region.scale, [double]$max / [Math]::Max($rect.Width, $rect.Height))
            $outWidth = [Math]::Max(1, [int][Math]::Floor($rect.Width * $scale))
            $outHeight = [Math]::Max(1, [int][Math]::Floor($rect.Height * $scale))
            $crop = $null; $draw = $null; $attributes = $null; $memory = $null; $randomAccess = $null; $softwareBitmap = $null
            try {
                $crop = New-Object System.Drawing.Bitmap($outWidth, $outHeight, [System.Drawing.Imaging.PixelFormat]::Format32bppRgb)
                $draw = [System.Drawing.Graphics]::FromImage($crop)
                $draw.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
                $draw.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
                $dest = New-Object System.Drawing.Rectangle(0,0,$outWidth,$outHeight)
                $attributes = New-Object System.Drawing.Imaging.ImageAttributes
                if ($region.contrast) {
                    # Raise contrast on tiny light letters without discarding the unmodified pass.
                    $matrix = New-Object System.Drawing.Imaging.ColorMatrix
                    $matrix.Matrix00 = 1.35; $matrix.Matrix11 = 1.35; $matrix.Matrix22 = 1.35
                    $matrix.Matrix40 = -0.16; $matrix.Matrix41 = -0.16; $matrix.Matrix42 = -0.16
                    $attributes.SetColorMatrix($matrix)
                }
                $draw.DrawImage($bitmap, $dest, $rect.X, $rect.Y, $rect.Width, $rect.Height, [System.Drawing.GraphicsUnit]::Pixel, $attributes)
                $memory = New-Object System.IO.MemoryStream
                $crop.Save($memory, [System.Drawing.Imaging.ImageFormat]::Png)
                $memory.Position = 0
                $randomAccess = [System.IO.WindowsRuntimeStreamExtensions]::AsRandomAccessStream($memory)
                $decoder = Await-Operation ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($randomAccess)) ([Windows.Graphics.Imaging.BitmapDecoder])
                $softwareBitmap = Await-Operation ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
                foreach ($engine in $engines) {
                    $result = Await-Operation ($engine.RecognizeAsync($softwareBitmap)) ([Windows.Media.Ocr.OcrResult, Windows.Foundation, ContentType=WindowsRuntime])
                    $scans += @{ kind = $region.kind; lines = @($result.Lines | ForEach-Object { $_.Text }) }
                }
            } finally {
                if ($null -ne $softwareBitmap) { $softwareBitmap.Dispose() }
                if ($null -ne $randomAccess) { $randomAccess.Dispose() }
                if ($null -ne $memory) { $memory.Dispose() }
                if ($null -ne $attributes) { $attributes.Dispose() }
                if ($null -ne $draw) { $draw.Dispose() }
                if ($null -ne $crop) { $crop.Dispose() }
            }
        }
        if ($scans.Count -eq 0) { Reply @{ error = 'Windows OCR engine unavailable' } }
        else { Reply @{ scans = $scans } }
    } finally {
        if ($null -ne $graphics) { $graphics.Dispose() }
        if ($null -ne $bitmap) { $bitmap.Dispose() }
    }
} catch {
    Reply @{ error = $_.Exception.Message }
}
