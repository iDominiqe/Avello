# Parameters are supplied by build_apply_script. Work only on the two app
# binaries. Profiles, website storage and user files are never rolled back.
$files = @('AvelloNative.exe', 'WebView2Loader.dll')
$exe = Join-Path $target $files[0]
$previous = Join-Path $target '.avello-previous'
$work = if ($rollback) { Join-Path $target ".avello-rescue-$pidToWait" } else { $previous }

function Get-AvelloHashes([string]$dir) {
    foreach ($file in $files) {
        $hasher = [Security.Cryptography.SHA256]::Create()
        $stream = [IO.File]::OpenRead((Join-Path $dir $file))
        try {
            [BitConverter]::ToString($hasher.ComputeHash($stream)).Replace('-', '')
        } finally {
            $stream.Dispose()
            $hasher.Dispose()
        }
    }
}
function Test-AvelloPair([string]$dir, [string[]]$expected) {
    $actual = @(Get-AvelloHashes $dir)
    if ($actual.Count -ne 2 -or $actual[0] -ne $expected[0] -or $actual[1] -ne $expected[1]) {
        throw 'Avello binary checksum mismatch'
    }
}
function Start-AvelloBrowser {
    $params = @{FilePath=$exe; WorkingDirectory=$target; PassThru=$true}
    if ($launchArgs.Count -gt 0) { $params.ArgumentList = $launchArgs }
    Start-Process @params
}
function Remove-AvelloPair([string]$dir) {
    foreach ($name in ($files + @('manifest.json'))) {
        Remove-Item -LiteralPath (Join-Path $dir $name) -Force -ErrorAction SilentlyContinue
    }
    if ([IO.Directory]::Exists($dir) -and [IO.Directory]::GetFileSystemEntries($dir).Length -eq 0) {
        [IO.Directory]::Delete($dir)
    }
}

$old = Get-Process -Id $pidToWait -ErrorAction SilentlyContinue
if ($old -and !$old.WaitForExit(30000)) { exit 2 }
$changed = @()
$child = $null
try {
    Test-AvelloPair $stage $expectedHashes
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $stage $files[0])).ProductVersion -ne $version) {
        throw 'Unexpected staged version'
    }
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($exe).ProductVersion -ne $currentVersion) {
        throw 'Installed version changed'
    }
    # Make a complete, verified copy before writing either destination.
    $original = @(Get-AvelloHashes $target)
    [void][IO.Directory]::CreateDirectory($work)
    if ((Get-Item -LiteralPath $work -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw 'Invalid backup folder'
    }
    $workReady = $true
    foreach ($name in $files) {
        Copy-Item -LiteralPath (Join-Path $target $name) -Destination (Join-Path $work $name) -Force
    }
    Test-AvelloPair $work $original
    if (!$rollback) {
        $manifest = @{previous=$currentVersion; installed=$version; hashes=$original} | ConvertTo-Json -Compress
        [IO.File]::WriteAllText((Join-Path $work 'manifest.json'), $manifest)
    }
    foreach ($name in $files) {
        $dst = Join-Path $target $name
        $temp = Join-Path $work ($name + '.new')
        Copy-Item -LiteralPath (Join-Path $stage $name) -Destination $temp -Force
        [IO.File]::Replace($temp, $dst, (Join-Path $work ($name + '.old')))
        $changed += $name
    }
    Test-AvelloPair $target $expectedHashes
    $child = Start-AvelloBrowser
    # Never kill a slow browser or treat a normal quit as a crash.
    if ($child.WaitForExit(10000) -and $child.ExitCode -ne 0) {
        throw 'Avello exited during startup'
    }
} catch {
    Write-Warning $_.Exception.Message
    if ($child -and !$child.HasExited) { exit 3 }
    foreach ($name in $changed) {
        $dst = Join-Path $target $name
        Copy-Item -LiteralPath (Join-Path $work $name) -Destination $dst -Force
    }
    if ($changed.Count) { Test-AvelloPair $target $original }
    $launchArgs += '--update-reverted'
    [void](Start-AvelloBrowser)
    if ($rollback -and $workReady) { Remove-AvelloPair $work }
    exit 1
} finally {
    if ($workReady -and (Test-Path -LiteralPath $work)) {
        foreach ($name in $files) {
            foreach ($suffix in @('.new','.old')) {
                Remove-Item -LiteralPath (Join-Path $work ($name + $suffix)) -Force -ErrorAction SilentlyContinue
            }
        }
    }
    Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
}
if ($rollback) {
    Remove-AvelloPair $work
    Remove-AvelloPair $previous
} elseif ((Split-Path $stage -Leaf) -eq $version -and (Split-Path (Split-Path $stage -Parent) -Leaf) -eq 'Updates') {
    foreach ($name in @('README.md','README.ru.md','CHANGELOG.md','PERFORMANCE.md','FontAwesome-LICENSE.txt')) {
        Remove-Item -LiteralPath (Join-Path $stage $name) -Force -ErrorAction SilentlyContinue
    }
    Remove-AvelloPair $stage
}
$progRoot = Join-Path $env:LOCALAPPDATA 'Programs\AvelloNative'
if ($target.TrimEnd('\') -ieq $progRoot.TrimEnd('\')) {
    $reg = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\AvelloNative'
    if (Test-Path $reg) {
        Set-ItemProperty -LiteralPath $reg -Name 'DisplayVersion' -Value $version -ErrorAction SilentlyContinue
    }
}
