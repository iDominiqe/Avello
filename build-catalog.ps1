param([switch]$V2, [string]$Directory = (Join-Path $PSScriptRoot Themes))
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dir = (Resolve-Path -LiteralPath $Directory).Path
$names = if ($V2) { 'pink-moon-v2','sakura-night-v2','gaming-v2','vision','room-v2','cyber-dark-v2','cyber-light-v2','coast-v2','office-v2' } else { 'cyber-light','cyber-dark','coast','room','office','gaming' }
$output = if ($V2) { 'catalog-v2.json' } else { 'catalog.json' }
$items = foreach ($slug in $names) {
    $theme = Get-Content -LiteralPath "$dir/$slug.json" -Raw -Encoding UTF8 | ConvertFrom-Json
    $hash = ''
    $size = 0
    $preview = ''
    if ($theme.image) {
        $file = Join-Path $dir $theme.image
        $hash = (Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash.ToLowerInvariant()
        $size = (Get-Item -LiteralPath $file).Length
        $image = [Drawing.Image]::FromFile($file)
        $thumb = [Drawing.Bitmap]::new(384,216)
        $g = [Drawing.Graphics]::FromImage($thumb)
        $stream = [IO.MemoryStream]::new()
        try {
            $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $scale = [Math]::Max(384/$image.Width,216/$image.Height)
            $w = [int]($scale*$image.Width)
            $h = [int]($scale*$image.Height)
            $g.DrawImage($image,[int]((384-$w)/2),[int]((216-$h)/2),$w,$h)
            $thumb.Save($stream,[Drawing.Imaging.ImageFormat]::Jpeg)
            $preview = [Convert]::ToBase64String($stream.ToArray())
        } finally {
            $stream.Dispose()
            $g.Dispose()
            $thumb.Dispose()
            $image.Dispose()
        }
    }
    [ordered]@{theme=$theme;sha256=$hash;size=$size;preview=$preview}
}
[IO.File]::WriteAllText("$dir/$output", (ConvertTo-Json -InputObject $items -Depth 8 -Compress))
