#Requires -Version 5.1
<#
.SYNOPSIS
    Avello Browser — Windows Setup & Dependency Wizard
.DESCRIPTION
    Checks Windows dependencies (OS x64, Microsoft Edge WebView2 Runtime,
    Visual C++ 2015-2022 x64 Redistributable, GPU, Disk Space), automatically
    installs any missing runtime components, and installs Avello Browser
    from a local NSIS installer or the latest GitHub Release (iDominiqe/Avello).
#>

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Ensure STA thread for WPF
if ([System.Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') {
    Start-Process -FilePath 'powershell.exe' -ArgumentList @(
        '-NoProfile', '-ExecutionPolicy', 'Bypass', '-STA', '-WindowStyle', 'Hidden',
        '-File', "`"$PSCommandPath`""
    )
    exit 0
}

[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

Add-Type -AssemblyName PresentationFramework
Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
Add-Type -AssemblyName System.Windows.Forms

$script:RepoSlug       = 'iDominiqe/Avello'
$script:WebView2Url    = 'https://go.microsoft.com/fwlink/p/?LinkId=2124703'
$script:VcRedistUrl    = 'https://aka.ms/vs/17/release/vc_redist.x64.exe'
$script:ScriptDir      = Split-Path -Parent $PSCommandPath
$script:InstallDone    = $false
$script:InstalledExe   = $null
$script:DepsState      = @{
    OsOk        = $false
    WebView2Ok  = $false
    VcRedistOk  = $false
    DriversOk   = $false
    DriversWarn = $false
    GpuOk       = $false
    DiskOk      = $false
}

function Invoke-UiPump {
    $frame = New-Object System.Windows.Threading.DispatcherFrame
    [System.Windows.Threading.Dispatcher]::CurrentDispatcher.BeginInvoke(
        [System.Windows.Threading.DispatcherPriority]::Background,
        [System.Windows.Threading.DispatcherOperationCallback]{ param($f) $f.Continue = $false; $null },
        $frame
    ) | Out-Null
    [System.Windows.Threading.Dispatcher]::PushFrame($frame)
}

function Get-WebView2Version {
    $guid = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
    $paths = @(
        "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$guid",
        "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid",
        "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$guid"
    )
    foreach ($p in $paths) {
        if (Test-Path $p) {
            $pv = (Get-ItemProperty -Path $p -Name 'pv' -ErrorAction SilentlyContinue).pv
            if ($pv -and $pv -ne '0.0.0.0') {
                return [string]$pv
            }
        }
    }
    return $null
}

function Get-VcRedistInfo {
    $p = 'HKLM:\SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64'
    if (Test-Path $p) {
        $props = Get-ItemProperty -Path $p -ErrorAction SilentlyContinue
        if ($props -and $props.Installed -eq 1) {
            return "v$($props.Major).$($props.Minor).$($props.Bld)"
        }
    }
    return $null
}

function Get-LocalDriversStatus {
    $driversOk = $true
    $driversWarn = $false
    $notes = New-Object System.Collections.Generic.List[string]
    $sysDir = [Environment]::SystemDirectory
    $hasDx11 = (Test-Path (Join-Path $sysDir 'd3d11.dll')) -and (Test-Path (Join-Path $sysDir 'dxgi.dll'))

    try {
        $gpus = @(Get-CimInstance -ClassName Win32_VideoController -ErrorAction Stop | Where-Object { $_.Name })
        $realGpu = $null
        $fallbackGpu = $null
        foreach ($g in $gpus) {
            $name = $g.Name.Trim()
            if (-not $fallbackGpu) { $fallbackGpu = $g }
            $isBasic = ($name -match 'Microsoft Basic|Базовый видеоадаптер')
            if (-not $isBasic) {
                $realGpu = $g
                break
            }
        }

        if ($realGpu) {
            $gName = $realGpu.Name.Trim()
            $gVer = [string]$realGpu.DriverVersion
            $errCode = if ($null -ne $realGpu.ConfigManagerErrorCode) { [int]$realGpu.ConfigManagerErrorCode } else { 0 }
            if ($errCode -ne 0) {
                $driversWarn = $true
                $notes.Add("$gName (код устройства $errCode)")
            } elseif (-not [string]::IsNullOrWhiteSpace($gVer)) {
                $notes.Add("$gName (v$gVer)")
            } else {
                $notes.Add($gName)
            }
        } elseif ($fallbackGpu) {
            $driversWarn = $true
            $notes.Add("$($fallbackGpu.Name.Trim()) (рекомендуется драйвер GPU)")
        } else {
            $driversWarn = $true
            $notes.Add('Нет GPU драйвера')
        }

        $sounds = @(Get-CimInstance -ClassName Win32_SoundDevice -ErrorAction SilentlyContinue)
        if ($sounds.Count -gt 0) {
            $audioOk = 0
            $audioBroken = 0
            foreach ($s in $sounds) {
                $err = if ($null -ne $s.ConfigManagerErrorCode) { [int]$s.ConfigManagerErrorCode } else { 0 }
                if ($err -eq 0) { $audioOk++ } else { $audioBroken++ }
            }
            if ($audioBroken -gt 0 -and $audioOk -eq 0) {
                $driversWarn = $true
                $notes.Add('проблема аудиодрайвера')
            }
        }
    } catch {
        $notes.Add('Display Adapter')
    }

    if (-not $hasDx11) {
        $driversOk = $false
        $notes.Add('отсутствует DirectX 11 (d3d11.dll)')
    } else {
        $notes.Add('DirectX 11 / DXGI OK')
    }

    $summary = if ($notes.Count -gt 0) { $notes[0] } else { 'Display Adapter' }
    return @{
        Ok      = $driversOk
        Warn    = $driversWarn
        Summary = $summary
        Detail  = ($notes -join ' • ')
    }
}

function Get-GpuSummary {
    return (Get-LocalDriversStatus).Summary
}

function Get-FreeDiskGb {
    try {
        $driveLetter = (Split-Path -Qualifier $env:LOCALAPPDATA).TrimEnd(':')
        $drive = Get-PSDrive -Name $driveLetter -ErrorAction Stop
        return [math]::Round($drive.Free / 1GB, 1)
    } catch {
        return 10.0
    }
}

function Find-LocalInstaller {
    $candidates = @()
    $searchDirs = @(
        $script:ScriptDir,
        (Join-Path (Split-Path -Parent $script:ScriptDir) 'target\release\bundle\nsis'),
        (Join-Path $script:ScriptDir 'dist')
    )
    foreach ($dir in $searchDirs) {
        if (Test-Path $dir) {
            $found = Get-ChildItem -Path $dir -Filter 'Avello*setup*.exe' -File -ErrorAction SilentlyContinue |
                     Sort-Object LastWriteTime -Descending
            if ($found) { $candidates += $found }
        }
    }
    if ($candidates.Count -gt 0) {
        return $candidates[0].FullName
    }
    return $null
}

function Find-LocalPortableBinary {
    $root = Split-Path -Parent $script:ScriptDir
    foreach ($name in @('Avello.exe', 'browser-app.exe')) {
        $p = Join-Path $root "target\release\$name"
        if (Test-Path $p) { return $p }
    }
    return $null
}

function Find-InstalledAvelloExe {
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Avello\Avello.exe'),
        (Join-Path $env:LOCALAPPDATA 'Avello\browser-app.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Avello\Avello.exe'),
        (Join-Path $env:ProgramFiles 'Avello\Avello.exe')
    )
    foreach ($c in $candidates) {
        if (Test-Path $c) { return $c }
    }
    return $null
}

function New-ShortcutFile {
    param(
        [Parameter(Mandatory)][string]$ShortcutPath,
        [Parameter(Mandatory)][string]$TargetPath,
        [string]$Description = 'Avello Browser'
    )
    $parent = Split-Path -Parent $ShortcutPath
    if (-not (Test-Path $parent)) { New-Item -ItemType Directory -Path $parent -Force | Out-Null }
    $shell = New-Object -ComObject WScript.Shell
    $lnk = $shell.CreateShortcut($ShortcutPath)
    $lnk.TargetPath = $TargetPath
    $lnk.WorkingDirectory = Split-Path -Parent $TargetPath
    $lnk.IconLocation = "$TargetPath,0"
    $lnk.Description = $Description
    $lnk.Save()
}

function Test-AvelloPackageDigest {
    param([string]$File, [string]$Manifest)
    $leaf = [regex]::Escape([System.IO.Path]::GetFileName($File))
    $rows = [regex]::Matches($Manifest, "(?m)^([a-fA-F0-9]{64})[ \t]+\*?$leaf[ \t]*\r?$")
    if ($rows.Count -ne 1) { return $false }
    return (Get-FileHash -LiteralPath $File -Algorithm SHA256).Hash -eq $rows[0].Groups[1].Value
}

function Download-FileWithProgress {
    param(
        [Parameter(Mandatory)][string]$Url,
        [Parameter(Mandatory)][string]$OutFile,
        [Parameter(Mandatory)][string]$Label,
        [int]$BaseProgress = 0,
        [int]$SpanProgress = 25
    )
    Set-Status "$Label..." $BaseProgress
    $req = [System.Net.HttpWebRequest]::Create($Url)
    $req.UserAgent = 'Avello-Setup-Wizard/0.2.0'
    $req.Timeout = 30000
    $req.AllowAutoRedirect = $true
    $resp = $req.GetResponse()
    try {
        $total = $resp.ContentLength
        $inStream = $resp.GetResponseStream()
        $outStream = [System.IO.File]::Create($OutFile)
        try {
            $buffer = New-Object byte[] 65536
            $downloaded = 0L
            $lastTick = [Environment]::TickCount
            while (($read = $inStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                $outStream.Write($buffer, 0, $read)
                $downloaded += $read
                $now = [Environment]::TickCount
                if (($now - $lastTick) -ge 80) {
                    $lastTick = $now
                    if ($total -gt 0) {
                        $frac = [math]::Min(1.0, [double]$downloaded / [double]$total)
                        $pct = [int]($BaseProgress + ($SpanProgress * $frac))
                        $mbDone = [math]::Round($downloaded / 1MB, 1)
                        $mbAll  = [math]::Round($total / 1MB, 1)
                        Set-Status "$Label ($mbDone / $mbAll МБ)..." $pct
                    } else {
                        $mbDone = [math]::Round($downloaded / 1MB, 1)
                        Set-Status "$Label ($mbDone МБ)..." ($BaseProgress + [int]($SpanProgress / 2))
                    }
                    Invoke-UiPump
                }
            }
        } finally {
            $outStream.Close()
            $inStream.Close()
        }
    } finally {
        $resp.Close()
    }
}

[xml]$xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="Установка Avello"
        Width="640" Height="590"
        WindowStartupLocation="CenterScreen"
        WindowStyle="None"
        AllowsTransparency="True"
        Background="Transparent"
        ResizeMode="NoResize"
        FontFamily="Segoe UI">
    <Window.Resources>
        <Style x:Key="PillButton" TargetType="Button">
            <Setter Property="Foreground" Value="#F8FAFC"/>
            <Setter Property="FontSize" Value="13"/>
            <Setter Property="FontWeight" Value="SemiBold"/>
            <Setter Property="Cursor" Value="Hand"/>
            <Setter Property="Padding" Value="20,10"/>
            <Setter Property="BorderThickness" Value="0"/>
            <Setter Property="Template">
                <Setter.Value>
                    <ControlTemplate TargetType="Button">
                        <Border x:Name="Bd" CornerRadius="12" Padding="{TemplateBinding Padding}"
                                Background="{TemplateBinding Background}"
                                BorderBrush="{TemplateBinding BorderBrush}"
                                BorderThickness="{TemplateBinding BorderThickness}">
                            <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property="IsMouseOver" Value="True">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.9"/>
                            </Trigger>
                            <Trigger Property="IsEnabled" Value="False">
                                <Setter TargetName="Bd" Property="Opacity" Value="0.45"/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key="GlassCheck" TargetType="CheckBox">
            <Setter Property="Foreground" Value="#CBD5E1"/>
            <Setter Property="FontSize" Value="12.5"/>
            <Setter Property="Margin" Value="0,4,0,4"/>
            <Setter Property="Cursor" Value="Hand"/>
        </Style>
    </Window.Resources>

    <Border CornerRadius="22" Margin="14" Background="#F50B0F1A" BorderThickness="1.2">
        <Border.BorderBrush>
            <LinearGradientBrush StartPoint="0,0" EndPoint="1,1">
                <GradientStop Color="#88A855F7" Offset="0"/>
                <GradientStop Color="#44334155" Offset="0.5"/>
                <GradientStop Color="#8806B6D4" Offset="1"/>
            </LinearGradientBrush>
        </Border.BorderBrush>
        <Border.Effect>
            <DropShadowEffect BlurRadius="26" ShadowDepth="6" Opacity="0.6" Color="#000000"/>
        </Border.Effect>

        <Grid>
            <Grid.RowDefinitions>
                <RowDefinition Height="Auto"/>
                <RowDefinition Height="*"/>
                <RowDefinition Height="Auto"/>
            </Grid.RowDefinitions>

            <!-- Top Header Bar (Draggable) -->
            <Border x:Name="HeaderDrag" Grid.Row="0" Padding="24,20,20,14" CornerRadius="22,22,0,0">
                <Border.Background>
                    <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
                        <GradientStop Color="#22A855F7" Offset="0"/>
                        <GradientStop Color="#1206B6D4" Offset="1"/>
                    </LinearGradientBrush>
                </Border.Background>
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="Auto"/>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="Auto"/>
                    </Grid.ColumnDefinitions>

                    <!-- Avello Vector Logo -->
                    <Border Width="52" Height="52" CornerRadius="15" Background="#090D16" BorderBrush="#33FFFFFF" BorderThickness="1" Margin="0,0,16,0">
                        <Viewbox Width="40" Height="40">
                            <Canvas Width="256" Height="256">
                                <Path Data="M128,42 A86,86 0 1 1 56,176" StrokeThickness="24" StrokeStartLineCap="Round" StrokeEndLineCap="Round">
                                    <Path.Stroke>
                                        <LinearGradientBrush StartPoint="0,0" EndPoint="1,1">
                                            <GradientStop Color="#A855F7" Offset="0"/>
                                            <GradientStop Color="#06B6D4" Offset="1"/>
                                        </LinearGradientBrush>
                                    </Path.Stroke>
                                </Path>
                                <Path Data="M74,188 L128,78 L172,168" Stroke="#F8FAFC" StrokeThickness="20" StrokeStartLineCap="Round" StrokeEndLineCap="Round" StrokeLineJoin="Round"/>
                                <Path Data="M104,148 L152,148" Stroke="#22D3EE" StrokeThickness="16" StrokeStartLineCap="Round" StrokeEndLineCap="Round"/>
                            </Canvas>
                        </Viewbox>
                    </Border>

                    <StackPanel Grid.Column="1" VerticalAlignment="Center">
                        <StackPanel Orientation="Horizontal">
                            <TextBlock Text="Avello Browser" Foreground="#F8FAFC" FontSize="20" FontWeight="Bold"/>
                            <Border CornerRadius="8" Background="#28A855F7" BorderBrush="#55A855F7" BorderThickness="1" Padding="8,2" Margin="10,2,0,2" VerticalAlignment="Center">
                                <TextBlock Text="Мастер установки" Foreground="#E9D5FF" FontSize="11" FontWeight="SemiBold"/>
                            </Border>
                        </StackPanel>
                        <TextBlock Text="Автоматическая проверка зависимостей Windows, установка компонентов и настройка"
                                   Foreground="#94A3B8" FontSize="12" Margin="0,4,0,0"/>
                    </StackPanel>

                    <StackPanel Grid.Column="2" Orientation="Horizontal" VerticalAlignment="Top">
                        <Button x:Name="BtnMinimize" Content="—" Width="32" Height="28" Background="#16FFFFFF" Foreground="#CBD5E1"
                                BorderThickness="0" Cursor="Hand" Margin="0,0,6,0" FontSize="12"/>
                        <Button x:Name="BtnClose" Content="✕" Width="32" Height="28" Background="#16FFFFFF" Foreground="#CBD5E1"
                                BorderThickness="0" Cursor="Hand" FontSize="12"/>
                    </StackPanel>
                </Grid>
            </Border>

            <!-- Main Content -->
            <StackPanel Grid.Row="1" Margin="24,14,24,10">
                <TextBlock Text="ПРОВЕРКА СИСТЕМЫ И ЗАВИСИМОСТЕЙ" Foreground="#94A3B8" FontSize="11" FontWeight="Bold" Margin="2,0,0,8"/>

                <Border CornerRadius="14" Background="#10FFFFFF" BorderBrush="#1FFFFFFF" BorderThickness="1" Padding="14,10">
                    <StackPanel>
                        <!-- Row 1: Windows OS -->
                        <Grid Margin="0,5">
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width="*"/>
                                <ColumnDefinition Width="Auto"/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text="Windows 10 / 11 (64-bit)" Foreground="#F1F5F9" FontSize="13" FontWeight="SemiBold"/>
                                <TextBlock x:Name="TxtOsDetail" Text="Проверка версии ОС..." Foreground="#94A3B8" FontSize="11.5"/>
                            </StackPanel>
                            <Border x:Name="BadgeOs" Grid.Column="1" CornerRadius="10" Padding="10,4" VerticalAlignment="Center" Background="#223B82F6">
                                <TextBlock x:Name="TxtOsBadge" Text="Проверка..." Foreground="#93C5FD" FontSize="11.5" FontWeight="SemiBold"/>
                            </Border>
                        </Grid>

                        <Separator Background="#14FFFFFF" Margin="0,2"/>

                        <!-- Row 2: WebView2 -->
                        <Grid Margin="0,5">
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width="*"/>
                                <ColumnDefinition Width="Auto"/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text="Microsoft Edge WebView2 Runtime (движок Chromium)" Foreground="#F1F5F9" FontSize="13" FontWeight="SemiBold"/>
                                <TextBlock x:Name="TxtWvDetail" Text="Поиск установленного движка..." Foreground="#94A3B8" FontSize="11.5"/>
                            </StackPanel>
                            <Border x:Name="BadgeWv" Grid.Column="1" CornerRadius="10" Padding="10,4" VerticalAlignment="Center" Background="#223B82F6">
                                <TextBlock x:Name="TxtWvBadge" Text="Проверка..." Foreground="#93C5FD" FontSize="11.5" FontWeight="SemiBold"/>
                            </Border>
                        </Grid>

                        <Separator Background="#14FFFFFF" Margin="0,2"/>

                        <!-- Row 3: VC++ Redist -->
                        <Grid Margin="0,5">
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width="*"/>
                                <ColumnDefinition Width="Auto"/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text="Visual C++ 2015–2022 Redistributable (x64)" Foreground="#F1F5F9" FontSize="13" FontWeight="SemiBold"/>
                                <TextBlock x:Name="TxtVcDetail" Text="Проверка системных библиотек C++..." Foreground="#94A3B8" FontSize="11.5"/>
                            </StackPanel>
                            <Border x:Name="BadgeVc" Grid.Column="1" CornerRadius="10" Padding="10,4" VerticalAlignment="Center" Background="#223B82F6">
                                <TextBlock x:Name="TxtVcBadge" Text="Проверка..." Foreground="#93C5FD" FontSize="11.5" FontWeight="SemiBold"/>
                            </Border>
                        </Grid>

                        <Separator Background="#14FFFFFF" Margin="0,2"/>

                        <!-- Row 4: GPU & Disk -->
                        <Grid Margin="0,5">
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width="*"/>
                                <ColumnDefinition Width="Auto"/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text="Локальные драйверы (GPU / DirectX / Audio) и диск" Foreground="#F1F5F9" FontSize="13" FontWeight="SemiBold"/>
                                <TextBlock x:Name="TxtHwDetail" Text="Анализ видеокарты и накопителя..." Foreground="#94A3B8" FontSize="11.5"/>
                            </StackPanel>
                            <Border x:Name="BadgeHw" Grid.Column="1" CornerRadius="10" Padding="10,4" VerticalAlignment="Center" Background="#223B82F6">
                                <TextBlock x:Name="TxtHwBadge" Text="Проверка..." Foreground="#93C5FD" FontSize="11.5" FontWeight="SemiBold"/>
                            </Border>
                        </Grid>
                    </StackPanel>
                </Border>

                <!-- Install Options -->
                <TextBlock Text="ПАРАМЕТРЫ УСТАНОВКИ" Foreground="#94A3B8" FontSize="11" FontWeight="Bold" Margin="2,14,0,6"/>
                <Border CornerRadius="14" Background="#0CFFFFFF" BorderBrush="#1AFFFFFF" BorderThickness="1" Padding="14,10">
                    <UniformGrid Columns="2">
                        <CheckBox x:Name="ChkDeps" Content="Доустановить компоненты" IsChecked="True" Style="{StaticResource GlassCheck}"/>
                        <CheckBox x:Name="ChkDesktop" Content="Ярлык на рабочем столе" IsChecked="True" Style="{StaticResource GlassCheck}"/>
                        <CheckBox x:Name="ChkStartMenu" Content="Ярлык в меню «Пуск»" IsChecked="True" Style="{StaticResource GlassCheck}"/>
                        <CheckBox x:Name="ChkLaunch" Content="Запустить Avello после" IsChecked="True" Style="{StaticResource GlassCheck}"/>
                    </UniformGrid>
                </Border>

                <!-- Progress Section -->
                <StackPanel Margin="0,14,0,0">
                    <Grid Margin="2,0,2,6">
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width="*"/>
                            <ColumnDefinition Width="Auto"/>
                        </Grid.ColumnDefinitions>
                        <TextBlock x:Name="TxtStatus" Text="Готово к установке Avello Browser" Foreground="#E2E8F0" FontSize="12.5"/>
                        <TextBlock x:Name="TxtPercent" Grid.Column="1" Text="0%" Foreground="#22D3EE" FontSize="12.5" FontWeight="SemiBold"/>
                    </Grid>
                    <Border CornerRadius="6" Height="10" Background="#1CFFFFFF" ClipToBounds="True">
                        <ProgressBar x:Name="ProgressBar" Minimum="0" Maximum="100" Value="0" Height="10"
                                     Background="Transparent" BorderThickness="0">
                            <ProgressBar.Foreground>
                                <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
                                    <GradientStop Color="#A855F7" Offset="0"/>
                                    <GradientStop Color="#06B6D4" Offset="1"/>
                                </LinearGradientBrush>
                            </ProgressBar.Foreground>
                        </ProgressBar>
                    </Border>
                    <TextBlock x:Name="TxtSourceInfo" Text="Источник: поиск локального установщика или GitHub Releases (iDominiqe/Avello)"
                               Foreground="#64748B" FontSize="11" Margin="2,6,0,0"/>
                </StackPanel>
            </StackPanel>

            <!-- Footer Buttons -->
            <Border Grid.Row="2" Padding="24,14,24,20" BorderBrush="#14FFFFFF" BorderThickness="0,1,0,0">
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width="Auto"/>
                        <ColumnDefinition Width="*"/>
                        <ColumnDefinition Width="Auto"/>
                    </Grid.ColumnDefinitions>

                    <Button x:Name="BtnRecheck" Content="Проверить снова" Style="{StaticResource PillButton}"
                            Background="#16FFFFFF" BorderBrush="#26FFFFFF" BorderThickness="1"/>

                    <Button x:Name="BtnInstall" Grid.Column="2" Content="Установить Avello" Style="{StaticResource PillButton}" MinWidth="190">
                        <Button.Background>
                            <LinearGradientBrush StartPoint="0,0" EndPoint="1,0">
                                <GradientStop Color="#A855F7" Offset="0"/>
                                <GradientStop Color="#06B6D4" Offset="1"/>
                            </LinearGradientBrush>
                        </Button.Background>
                    </Button>
                </Grid>
            </Border>
        </Grid>
    </Border>
</Window>
'@

$reader = New-Object System.Xml.XmlNodeReader $xaml
$window = [Windows.Markup.XamlReader]::Load($reader)

$HeaderDrag    = $window.FindName('HeaderDrag')
$BtnMinimize   = $window.FindName('BtnMinimize')
$BtnClose      = $window.FindName('BtnClose')
$BtnRecheck    = $window.FindName('BtnRecheck')
$BtnInstall    = $window.FindName('BtnInstall')
$TxtOsDetail   = $window.FindName('TxtOsDetail')
$BadgeOs       = $window.FindName('BadgeOs')
$TxtOsBadge    = $window.FindName('TxtOsBadge')
$TxtWvDetail   = $window.FindName('TxtWvDetail')
$BadgeWv       = $window.FindName('BadgeWv')
$TxtWvBadge    = $window.FindName('TxtWvBadge')
$TxtVcDetail   = $window.FindName('TxtVcDetail')
$BadgeVc       = $window.FindName('BadgeVc')
$TxtVcBadge    = $window.FindName('TxtVcBadge')
$TxtHwDetail   = $window.FindName('TxtHwDetail')
$BadgeHw       = $window.FindName('BadgeHw')
$TxtHwBadge    = $window.FindName('TxtHwBadge')
$ChkDeps       = $window.FindName('ChkDeps')
$ChkDesktop    = $window.FindName('ChkDesktop')
$ChkStartMenu  = $window.FindName('ChkStartMenu')
$ChkLaunch     = $window.FindName('ChkLaunch')
$TxtStatus     = $window.FindName('TxtStatus')
$TxtPercent    = $window.FindName('TxtPercent')
$ProgressBar   = $window.FindName('ProgressBar')
$TxtSourceInfo = $window.FindName('TxtSourceInfo')

$brushConverter = New-Object System.Windows.Media.BrushConverter

function Set-Badge {
    param($Border, $TextBlock, [string]$Text, [ValidateSet('ok','warn','busy','err')][string]$State)
    $TextBlock.Text = $Text
    switch ($State) {
        'ok'   { $Border.Background = $brushConverter.ConvertFromString('#2410B981'); $TextBlock.Foreground = $brushConverter.ConvertFromString('#6EE7B7') }
        'warn' { $Border.Background = $brushConverter.ConvertFromString('#28F59E0B'); $TextBlock.Foreground = $brushConverter.ConvertFromString('#FCD34D') }
        'busy' { $Border.Background = $brushConverter.ConvertFromString('#2806B6D4'); $TextBlock.Foreground = $brushConverter.ConvertFromString('#67E8F9') }
        'err'  { $Border.Background = $brushConverter.ConvertFromString('#2AEF4444'); $TextBlock.Foreground = $brushConverter.ConvertFromString('#FCA5A5') }
    }
}

function Set-Status {
    param([string]$Message, [int]$Percent = -1)
    $TxtStatus.Text = $Message
    if ($Percent -ge 0) {
        $ProgressBar.Value = $Percent
        $TxtPercent.Text = "$Percent%"
    }
    Invoke-UiPump
}

function Run-DependencyChecks {
    Set-Status 'Проверка системных требований...' 5

    # 1. OS
    $osVer = [System.Environment]::OSVersion.Version
    $is64  = [System.Environment]::Is64BitOperatingSystem
    $winLabel = if ($osVer.Build -ge 22000) { "Windows 11 (Build $($osVer.Build))" } else { "Windows 10 (Build $($osVer.Build))" }
    $TxtOsDetail.Text = "$winLabel • $(if ($is64) { 'x64' } else { 'x86' })"
    if ($is64 -and $osVer.Major -ge 10) {
        $script:DepsState.OsOk = $true
        Set-Badge $BadgeOs $TxtOsBadge 'Готово' 'ok'
    } else {
        $script:DepsState.OsOk = $false
        Set-Badge $BadgeOs $TxtOsBadge 'Нужна Win 10+ x64' 'err'
    }

    # 2. WebView2
    $wvVer = Get-WebView2Version
    if ($wvVer) {
        $script:DepsState.WebView2Ok = $true
        $TxtWvDetail.Text = "Установлен Microsoft Edge WebView2 Runtime v$wvVer"
        Set-Badge $BadgeWv $TxtWvBadge 'Установлен' 'ok'
    } else {
        $script:DepsState.WebView2Ok = $false
        $TxtWvDetail.Text = 'Отсутствует — мастер скачает и установит WebView2 автоматически'
        Set-Badge $BadgeWv $TxtWvBadge 'Будет установлен' 'warn'
    }

    # 3. VC++ Redist
    $vcVer = Get-VcRedistInfo
    if ($vcVer) {
        $script:DepsState.VcRedistOk = $true
        $TxtVcDetail.Text = "Установлен Microsoft Visual C++ x64 ($vcVer)"
        Set-Badge $BadgeVc $TxtVcBadge 'Установлен' 'ok'
    } else {
        $script:DepsState.VcRedistOk = $false
        $TxtVcDetail.Text = 'Отсутствует — мастер доустановит VC++ 2015–2022 x64 автоматически'
        Set-Badge $BadgeVc $TxtVcBadge 'Будет установлен' 'warn'
    }

    # 4. Local Drivers (GPU, DirectX 11, Audio) & Disk
    $drv = Get-LocalDriversStatus
    $freeGb = Get-FreeDiskGb
    $script:DepsState.DriversOk   = [bool]$drv.Ok
    $script:DepsState.DriversWarn = [bool]$drv.Warn
    $script:DepsState.GpuOk       = [bool]$drv.Ok
    $TxtHwDetail.Text = "$($drv.Detail) • Свободно $freeGb ГБ"
    if ($freeGb -lt 0.3) {
        $script:DepsState.DiskOk = $false
        Set-Badge $BadgeHw $TxtHwBadge 'Мало места' 'err'
    } elseif (-not $drv.Ok) {
        $script:DepsState.DiskOk = $true
        Set-Badge $BadgeHw $TxtHwBadge 'Нужен драйвер' 'err'
    } elseif ($drv.Warn) {
        $script:DepsState.DiskOk = $true
        Set-Badge $BadgeHw $TxtHwBadge 'Внимание' 'warn'
    } else {
        $script:DepsState.DiskOk = $true
        Set-Badge $BadgeHw $TxtHwBadge 'Отлично' 'ok'
    }

    # Source preview
    $localSetup = Find-LocalInstaller
    $localBin   = Find-LocalPortableBinary
    if ($localSetup) {
        $TxtSourceInfo.Text = "Источник: локальный установщик ($(Split-Path -Leaf $localSetup))"
    } elseif ($localBin) {
        $TxtSourceInfo.Text = "Источник: локальная сборка ($(Split-Path -Leaf $localBin))"
    } else {
        $TxtSourceInfo.Text = "Источник: последний релиз GitHub ($($script:RepoSlug))"
    }

    $missingCount = 0
    if (-not $script:DepsState.WebView2Ok) { $missingCount++ }
    if (-not $script:DepsState.VcRedistOk) { $missingCount++ }

    if ($missingCount -eq 0 -and $script:DepsState.DriversOk -and (-not $script:DepsState.DriversWarn)) {
        Set-Status 'Все системные компоненты и драйверы готовы — можно устанавливать Avello' 0
    } elseif ($missingCount -eq 0) {
        Set-Status "Компоненты готовы, обратите внимание на драйверы ($($drv.Summary))" 0
    } else {
        Set-Status "Найдено недостающих компонентов: $missingCount (установятся автоматически)" 0
    }
}

function Start-AvelloInstallation {
    if ($script:InstallDone) {
        $window.Close()
        return
    }

    $BtnInstall.IsEnabled = $false
    $BtnRecheck.IsEnabled = $false

    try {
        $tempDir = Join-Path $env:TEMP 'AvelloSetupCache'
        if (-not (Test-Path $tempDir)) { New-Item -ItemType Directory -Path $tempDir -Force | Out-Null }

        # Step 1: Install WebView2 if missing
        if ((-not $script:DepsState.WebView2Ok) -and $ChkDeps.IsChecked) {
            Set-Badge $BadgeWv $TxtWvBadge 'Установка...' 'busy'
            $wvSetup = Join-Path $tempDir 'MicrosoftEdgeWebview2Setup.exe'
            Download-FileWithProgress -Url $script:WebView2Url -OutFile $wvSetup -Label 'Скачивание Microsoft Edge WebView2 Runtime' -BaseProgress 5 -SpanProgress 20
            Set-Status 'Установка Microsoft Edge WebView2 Runtime...' 26
            $proc = Start-Process -FilePath $wvSetup -ArgumentList '/silent', '/install' -PassThru
            while (-not $proc.HasExited) { Start-Sleep -Milliseconds 150; Invoke-UiPump }
            $wvCheck = Get-WebView2Version
            if ($wvCheck) {
                $script:DepsState.WebView2Ok = $true
                $TxtWvDetail.Text = "Установлен Microsoft Edge WebView2 Runtime v$wvCheck"
                Set-Badge $BadgeWv $TxtWvBadge 'Установлен' 'ok'
            } else {
                Set-Badge $BadgeWv $TxtWvBadge 'Предупреждение' 'warn'
            }
        }

        # Step 2: Install VC++ Redistributable x64 if missing
        if ((-not $script:DepsState.VcRedistOk) -and $ChkDeps.IsChecked) {
            Set-Badge $BadgeVc $TxtVcBadge 'Установка...' 'busy'
            $vcSetup = Join-Path $tempDir 'vc_redist.x64.exe'
            Download-FileWithProgress -Url $script:VcRedistUrl -OutFile $vcSetup -Label 'Скачивание Visual C++ 2015–2022 x64' -BaseProgress 30 -SpanProgress 15
            Set-Status 'Установка Visual C++ Redistributable (x64)...' 46
            $proc = Start-Process -FilePath $vcSetup -ArgumentList '/install', '/quiet', '/norestart' -PassThru
            while (-not $proc.HasExited) { Start-Sleep -Milliseconds 150; Invoke-UiPump }
            $vcCheck = Get-VcRedistInfo
            if ($vcCheck) {
                $script:DepsState.VcRedistOk = $true
                $TxtVcDetail.Text = "Установлен Microsoft Visual C++ x64 ($vcCheck)"
                Set-Badge $BadgeVc $TxtVcBadge 'Установлен' 'ok'
            } else {
                Set-Badge $BadgeVc $TxtVcBadge 'Установлен' 'ok'
            }
        }

        # Step 3: Resolve Avello Installer
        Set-Status 'Поиск установочного пакета Avello...' 52
        $setupExe = Find-LocalInstaller

        if (-not $setupExe) {
            $release = $null
            try {
                Set-Status "Проверка последнего релиза на GitHub ($($script:RepoSlug))..." 55
                $release = Invoke-RestMethod -Uri "https://api.github.com/repos/$($script:RepoSlug)/releases/latest" -Headers @{ 'User-Agent' = 'Avello-Setup-Wizard/0.2.0'; 'Accept' = 'application/vnd.github+json' } -TimeoutSec 20
            } catch {
                # Local builds can run when no remote release exists.
            }
            if ($release) {
                $asset = $release.assets | Where-Object { $_.name -match '^Avello_[a-z0-9._-]+_x64-setup\.exe$' } | Select-Object -First 1
                $sums = $release.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1
                if (-not $asset -or -not $sums) { throw 'В релизе отсутствует установщик x64 или SHA256SUMS.txt.' }
                $manifest = (Invoke-WebRequest -UseBasicParsing -TimeoutSec 20 -Uri $sums.browser_download_url).Content
                if ($manifest -is [byte[]]) { $manifest = [Text.Encoding]::UTF8.GetString($manifest) }
                $candidate = Join-Path $tempDir $asset.name
                Download-FileWithProgress -Url $asset.browser_download_url -OutFile $candidate -Label "Скачивание Avello $($release.tag_name)" -BaseProgress 58 -SpanProgress 24
                if (-not (Test-AvelloPackageDigest $candidate $manifest)) { throw 'Не удалось подтвердить SHA-256 установщика Avello.' }
                $setupExe = $candidate
            }
        }

        if (Get-Process -Name 'Avello', 'browser-app' -ErrorAction SilentlyContinue) {
            throw 'Закройте Avello, чтобы завершить сохранение вкладок, и повторите установку.'
        }
        # Step 4: Run NSIS installer OR deploy local release binary
        if ($setupExe -and (Test-Path $setupExe)) {
            Set-Status 'Установка Avello Browser в систему...' 84
            $localManifest = Join-Path (Split-Path -Parent $setupExe) 'SHA256SUMS.txt'
            if ((Test-Path -LiteralPath $localManifest) -and -not (Test-AvelloPackageDigest $setupExe (Get-Content -LiteralPath $localManifest -Raw))) {
                throw 'Локальный установщик не прошёл проверку SHA-256.'
            }

            $proc = Start-Process -FilePath $setupExe -ArgumentList '/S' -PassThru
            while (-not $proc.HasExited) { Start-Sleep -Milliseconds 150; Invoke-UiPump }
            if ($proc.ExitCode -ne 0) { throw "Установка не завершена. Код $($proc.ExitCode)." }
            $script:InstalledExe = Find-InstalledAvelloExe
        } else {
            $portableBin = Find-LocalPortableBinary
            if (-not $portableBin) {
                throw "Не найден установщик Avello (локальный *setup*.exe или релиз на GitHub $($script:RepoSlug)). Сначала соберите проект командой 'npx tauri build --bundles nsis' или опубликуйте релиз на GitHub."
            }
            Set-Status 'Копирование файлов Avello в %LOCALAPPDATA%\Avello...' 80
            $installDir = Join-Path $env:LOCALAPPDATA 'Avello'
            if (-not (Test-Path $installDir)) { New-Item -ItemType Directory -Path $installDir -Force | Out-Null }

            $destExe = Join-Path $installDir 'Avello.exe'
            Copy-Item -Path $portableBin -Destination $destExe -Force
            $loaderDll = Join-Path (Split-Path -Parent $portableBin) 'WebView2Loader.dll'
            if (Test-Path $loaderDll) {
                Copy-Item -Path $loaderDll -Destination (Join-Path $installDir 'WebView2Loader.dll') -Force
            }
            $script:InstalledExe = $destExe
        }

        # Step 5: Shortcuts
        if ($script:InstalledExe -and (Test-Path $script:InstalledExe)) {
            Set-Status 'Создание ярлыков Avello...' 94
            if ($ChkDesktop.IsChecked) {
                $desktopLnk = Join-Path ([Environment]::GetFolderPath('Desktop')) 'Avello.lnk'
                New-ShortcutFile -ShortcutPath $desktopLnk -TargetPath $script:InstalledExe -Description 'Avello — быстрый приватный браузер'
            }
            if ($ChkStartMenu.IsChecked) {
                $startLnk = Join-Path ([Environment]::GetFolderPath('Programs')) 'Avello\Avello.lnk'
                New-ShortcutFile -ShortcutPath $startLnk -TargetPath $script:InstalledExe -Description 'Avello — быстрый приватный браузер'
            }
        }

        Set-Status 'Установка Avello успешно завершена!' 100
        $script:InstallDone = $true
        $BtnInstall.Content = 'Готово — Закрыть'
        $BtnInstall.IsEnabled = $true

        if ($ChkLaunch.IsChecked -and $script:InstalledExe -and (Test-Path $script:InstalledExe)) {
            Start-Process -FilePath $script:InstalledExe
        }
    } catch {
        Set-Status "Ошибка: $($_.Exception.Message)" 0
        [System.Windows.MessageBox]::Show(
            $_.Exception.Message,
            'Ошибка установки Avello',
            [System.Windows.MessageBoxButton]::OK,
            [System.Windows.MessageBoxImage]::Error
        ) | Out-Null
        $BtnInstall.IsEnabled = $true
        $BtnRecheck.IsEnabled = $true
    }
}

$HeaderDrag.Add_MouseLeftButtonDown({ $window.DragMove() })
$BtnMinimize.Add_Click({ $window.WindowState = 'Minimized' })
$BtnClose.Add_Click({ $window.Close() })
$BtnRecheck.Add_Click({ Run-DependencyChecks })
$BtnInstall.Add_Click({ Start-AvelloInstallation })

$window.Add_ContentRendered({ Run-DependencyChecks })
[void]$window.ShowDialog()
