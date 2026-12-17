$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot\.."
try {
    $fx = "$env:windir\Microsoft.NET\Framework64\v4.0.30319"
    & "$fx\csc.exe" /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 /out:AvelloSetup.exe /win32icon:icon.ico /win32manifest:installer\app.manifest /resource:installer\Setup.xaml,Setup.xaml "/lib:$fx\WPF" /r:WindowsBase.dll,PresentationCore.dll,PresentationFramework.dll,System.Xaml.dll,System.Web.Extensions.dll,System.IO.Compression.dll,System.IO.Compression.FileSystem.dll installer\*.cs
    if ($LASTEXITCODE -ne 0) { throw 'Setup build failed' }
} finally { Pop-Location }
