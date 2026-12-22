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

$splash = $null
function Show-AvelloSplash([string]$title, [string]$status, [int]$pct) {
    if (!$showSplash) { return }
    try {
        if ($null -eq $script:splash) {
            Add-Type -AssemblyName System.Windows.Forms, System.Drawing
            $bg = [Drawing.Color]::FromArgb(255, (($uiBase -shr 16) -band 0xff), (($uiBase -shr 8) -band 0xff), ($uiBase -band 0xff))
            $ac = [Drawing.Color]::FromArgb(255, (($uiAccent -shr 16) -band 0xff), (($uiAccent -shr 8) -band 0xff), ($uiAccent -band 0xff))
            $fg = [Drawing.Color]::FromArgb(255, (($uiInk -shr 16) -band 0xff), (($uiInk -shr 8) -band 0xff), ($uiInk -band 0xff))
            $dim = [Drawing.Color]::FromArgb(255, [int](($bg.R + $fg.R) / 2), [int](($bg.G + $fg.G) / 2), [int](($bg.B + $fg.B) / 2))
            $trkCol = [Drawing.Color]::FromArgb(255, [int]($bg.R * 0.72 + $ac.R * 0.28), [int]($bg.G * 0.72 + $ac.G * 0.28), [int]($bg.B * 0.72 + $ac.B * 0.28))
            $f = New-Object Windows.Forms.Form
            $f.FormBorderStyle = 'None'
            $f.StartPosition = 'CenterScreen'
            $f.TopMost = $true
            $f.ShowInTaskbar = $true
            $f.Text = 'Avello'
            $f.ClientSize = New-Object Drawing.Size(392, 164)
            $f.BackColor = $bg
            $lblT = New-Object Windows.Forms.Label
            $lblT.SetBounds(24, 24, 344, 28)
            $lblT.Font = New-Object Drawing.Font('Segoe UI', 12, [Drawing.FontStyle]::Bold)
            $lblT.ForeColor = $fg
            $lblS = New-Object Windows.Forms.Label
            $lblS.SetBounds(24, 58, 344, 22)
            $lblS.Font = New-Object Drawing.Font('Segoe UI', 9.5)
            $lblS.ForeColor = $dim
            $trk = New-Object Windows.Forms.Panel
            $trk.SetBounds(24, 100, 344, 10)
            $trk.BackColor = $trkCol
            $bar = New-Object Windows.Forms.Panel
            $bar.SetBounds(0, 0, 12, 10)
            $bar.BackColor = $ac
            $trk.Controls.Add($bar)
            $f.Add_Paint({
                param($s, $e)
                $pen = New-Object Drawing.Pen($ac, 1.5)
                $e.Graphics.DrawRectangle($pen, 1, 1, $s.ClientSize.Width - 2, $s.ClientSize.Height - 2)
                $pen.Dispose()
            })
            $f.Controls.AddRange(@($lblT, $lblS, $trk))
            $f.Show()
            $script:splash = @{ Form = $f; Title = $lblT; Status = $lblS; Bar = $bar }
        }
        $script:splash.Title.Text = $title
        $script:splash.Status.Text = $status
        $script:splash.Bar.Width = [Math]::Max(12, [int](344 * $pct / 100))
        [Windows.Forms.Application]::DoEvents()
    } catch {
        $script:splash = $null
    }
}
function Close-AvelloSplash {
    if ($null -ne $script:splash) {
        try {
            $script:splash.Form.Close()
            $script:splash.Form.Dispose()
        } catch {}
        $script:splash = $null
    }
}

$splashTitle = "Avello v$version"
Show-AvelloSplash $splashTitle 'Завершение работы браузера…' 88
$old = Get-Process -Id $pidToWait -ErrorAction SilentlyContinue
if ($old -and !$old.WaitForExit(30000)) { Close-AvelloSplash; exit 2 }
$changed = @()
$child = $null
try {
    Show-AvelloSplash $splashTitle 'Проверка контрольной суммы…' 91
    Test-AvelloPair $stage $expectedHashes
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo((Join-Path $stage $files[0])).ProductVersion -ne $version) {
        throw 'Unexpected staged version'
    }
    if ([Diagnostics.FileVersionInfo]::GetVersionInfo($exe).ProductVersion -ne $currentVersion) {
        throw 'Installed version changed'
    }
    Show-AvelloSplash $splashTitle 'Сохранение резервной копии…' 93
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
    Show-AvelloSplash $splashTitle 'Установка новой версии Avello…' 96
    foreach ($name in $files) {
        $dst = Join-Path $target $name
        $temp = Join-Path $work ($name + '.new')
        Copy-Item -LiteralPath (Join-Path $stage $name) -Destination $temp -Force
        [IO.File]::Replace($temp, $dst, (Join-Path $work ($name + '.old')))
        $changed += $name
    }
    Test-AvelloPair $target $expectedHashes
    Show-AvelloSplash $splashTitle "Запуск Avello v$version…" 100
    $child = Start-AvelloBrowser
    if ($showSplash -and $null -ne $script:splash) {
        for ($i = 0; $i -lt 15; $i++) {
            $child.Refresh()
            if ($child.HasExited -or $child.MainWindowHandle -ne [IntPtr]::Zero) { break }
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
        }
        Close-AvelloSplash
    }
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
    Close-AvelloSplash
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
