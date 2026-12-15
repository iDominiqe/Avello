# Compiles the lightweight standalone cloud setup executable (AvelloSetup.exe)
# using Windows' built-in .NET Framework 4.x C# compiler with zero external dependencies.
[CmdletBinding()]
param(
    [string]$OutputPath
)

$ErrorActionPreference = 'Stop'
$installerDir = $PSScriptRoot
$repoRoot = Split-Path -Parent $installerDir
$sourceCs = Join-Path $installerDir 'AvelloSetup.cs'
$iconPath = Join-Path $repoRoot 'ui\src-tauri\icons\icon.ico'

if (-not $OutputPath) {
    $OutputPath = Join-Path $installerDir 'AvelloSetup.exe'
}

$fxDir = 'C:\Windows\Microsoft.NET\Framework64\v4.0.30319'
$csc = Join-Path $fxDir 'csc.exe'
if (-not (Test-Path -LiteralPath $csc)) {
    throw "C# compiler not found at $csc"
}

$wpfDir = Join-Path $fxDir 'WPF'
$refs = @(
    "$fxDir\System.dll",
    "$fxDir\System.Core.dll",
    "$fxDir\System.Management.dll",
    "$fxDir\System.Net.Http.dll",
    "$fxDir\System.Web.Extensions.dll",
    "$fxDir\System.Xaml.dll",
    "$fxDir\System.Xml.dll",
    "$wpfDir\PresentationCore.dll",
    "$wpfDir\PresentationFramework.dll",
    "$wpfDir\WindowsBase.dll"
)

$argsList = @(
    '/nologo',
    '/target:winexe',
    '/platform:x64',
    '/optimize+',
    "/out:$OutputPath"
)
if (Test-Path -LiteralPath $iconPath) {
    $argsList += "/win32icon:$iconPath"
}
foreach ($r in $refs) {
    $argsList += "/reference:$r"
}
$argsList += $sourceCs

& $csc @argsList
if ($LASTEXITCODE -ne 0) {
    throw "csc.exe failed with exit code $LASTEXITCODE"
}

Get-Item -LiteralPath $OutputPath | Select-Object FullName, Length
