# Package a completed x64 Tauri build. Never runs the installer or publishes files.
[CmdletBinding()]
param([string]$OutputDirectory)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$config = Get-Content -LiteralPath (Join-Path $root 'ui\src-tauri\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $config.version
if ($version -notmatch '^\d+\.\d+\.\d+([-.][a-z0-9.-]+)?$') { throw 'Unexpected version format' }
$release = Join-Path $root 'target\release'
$binary = Get-Item -LiteralPath (Join-Path $release 'browser-app.exe')
$setup = Get-Item -LiteralPath (Join-Path $release "bundle\nsis\Avello_${version}_x64-setup.exe")
# Tauri restores the original executable after NSIS exits, changing its timestamp.
if ($binary.VersionInfo.ProductVersion -ne $version -or $setup.VersionInfo.ProductVersion -ne $version) {
    throw 'Rebuild the application and installer together before packaging.'
}
if (-not $OutputDirectory) { $OutputDirectory = Join-Path $root "dist\Avello-$version" }
if (-not (Test-Path -LiteralPath $OutputDirectory)) {
    New-Item -Path $OutputDirectory -ItemType Directory -Force | Out-Null
}
$dest = (Resolve-Path -LiteralPath $OutputDirectory).Path
$archive = Join-Path $dest "Avello_${version}_x64.zip"
$installer = Join-Path $dest $setup.Name
$manifest = Join-Path $dest 'SHA256SUMS.txt'
foreach ($output in $archive,$installer,$manifest) {
    if (Test-Path -LiteralPath $output) { throw "File exists. Choose another output directory: $output" }
}
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$bundle = [IO.Compression.ZipFile]::Open($archive, [IO.Compression.ZipArchiveMode]::Create)
try {
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($bundle, $binary.FullName, 'Avello.exe') | Out-Null
    [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($bundle, (Join-Path $PSScriptRoot 'Avello.ru.txt'), 'Avello.ru.txt') | Out-Null
    # GNU uses the dynamic loader. MSVC can link it statically.
    $loader = Join-Path $release 'WebView2Loader.dll'
    if (Test-Path -LiteralPath $loader) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($bundle, $loader, 'WebView2Loader.dll') | Out-Null
    }
} finally {
    $bundle.Dispose()
}
Copy-Item -LiteralPath $setup.FullName -Destination $installer
$lines = foreach ($path in $installer,$archive) {
    $hash = (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $(Split-Path -Leaf $path)"
}
$lines | Set-Content -LiteralPath $manifest -Encoding ASCII
Get-Item -LiteralPath $installer,$archive,$manifest | Select-Object FullName,Length
