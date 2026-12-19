$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    cargo build --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Build failed' }
    cargo test --release --locked
    if ($LASTEXITCODE -ne 0) { throw 'Tests failed' }
    $loader = Get-ChildItem target/release/build -Filter WebView2Loader.dll -Recurse |
        Where-Object { $_.Directory.Name -eq 'x64' } |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (!$loader) { throw 'Missing x64 loader' }
    Copy-Item -LiteralPath $loader.FullName -Destination . -Force
    Copy-Item -LiteralPath target/release/AvelloNative.exe -Destination . -Force
    Compress-Archive -LiteralPath AvelloNative.exe,WebView2Loader.dll,README.md,README.ru.md,CHANGELOG.md,PERFORMANCE.md,assets/FontAwesome-LICENSE.txt -DestinationPath Avello-Native-x64.zip -Force
} finally { Pop-Location }
