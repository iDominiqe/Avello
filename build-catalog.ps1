$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$dir = Join-Path $PSScriptRoot Themes
$items = foreach ($slug in 'cyber-light','cyber-dark','coast','valley','office','gaming') {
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
[IO.File]::WriteAllText("$dir/catalog.json", (ConvertTo-Json -InputObject $items -Depth 5 -Compress))