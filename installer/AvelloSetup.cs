// Avello Browser — Single VisionOS Cloud Installer, Driver Checker & Updater
// Compiled to standalone Windows x64 executable (AvelloSetup.exe) with .NET Framework 4.x (C# 5).
// Fixes OS detection (via embedded Win10/11 manifest + RtlGetVersion + Registry), prevents self-relaunch,
// checks GPU/DXGI/Audio drivers + WebView2 + VC++ x64, cloud-downloads verified release archive from GitHub,
// supports GUI install, silent update (/S), headless self-check (--check), local package (--package), and uninstall (--uninstall).

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Management;
using System.Net;
using System.Net.NetworkInformation;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Interop;
using System.Windows.Markup;
using System.Windows.Media;
using Microsoft.Win32;

[assembly: AssemblyTitle("Avello Browser Setup")]
[assembly: AssemblyDescription("Single VisionOS Cloud Installer & System Checker for Avello Browser")]
[assembly: AssemblyProduct("Avello Browser")]
[assembly: AssemblyCompany("Avello")]
[assembly: AssemblyCopyright("Copyright (c) 2026 Avello")]
[assembly: AssemblyVersion("0.3.0.0")]
[assembly: AssemblyFileVersion("0.3.0.0")]

namespace AvelloSetup
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    internal struct OsVersionInfoExW
    {
        public int dwOSVersionInfoSize;
        public int dwMajorVersion;
        public int dwMinorVersion;
        public int dwBuildNumber;
        public int dwPlatformId;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)]
        public string szCSDVersion;
        public ushort wServicePackMajor;
        public ushort wServicePackMinor;
        public ushort wSuiteMask;
        public byte wProductType;
        public byte wReserved;
    }

    internal class CheckState
    {
        public bool OsOk;
        public int OsMajor;
        public int OsBuild;
        public string OsDisplayName = "";
        public bool DriversOk;
        public bool DriversWarn;
        public string GpuSummary = "";
        public string DriverDetail = "";
        public bool WebView2Ok;
        public string WebView2Version = "";
        public bool VcRedistOk;
        public string VcRedistVersion = "";
        public bool NetOk;
        public bool DiskOk;
        public double FreeDiskGb;
        public string LocalPackageZip = "";
        public ReleaseAssetInfo CloudRelease = null;
    }

    internal class ReleaseAssetInfo
    {
        public string TagName = "";
        public string Version = "";
        public string ZipUrl = "";
        public string ZipName = "";
        public long ZipSize = 0;
        public string LegacySetupUrl = "";
        public string LegacySetupName = "";
        public long LegacySetupSize = 0;
        public string SumsUrl = "";
    }

    public static class Program
    {
        private const string RepoSlug = "iDominiqe/Avello";
        private const string WebView2BootstrapperUrl = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
        private const string VcRedistX64Url = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
        private const string UserAgentHeader = "Avello-Setup/0.3.0";
        private const string UninstallRegPath = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Avello";
        private const string RunRegPath = @"Software\Microsoft\Windows\CurrentVersion\Run";

        [DllImport("ntdll.dll", SetLastError = false)]
        private static extern int RtlGetVersion(ref OsVersionInfoExW versionInfo);

        [DllImport("kernel32.dll", SetLastError = true)]
        private static extern bool AttachConsole(int dwProcessId);

        private static Window _window;
        private static Button _btnRecheck;
        private static Button _btnDrivers;
        private static Button _btnBrowse;
        private static Button _btnInstall;
        private static TextBlock _txtVersionPill;
        private static TextBlock _txtOsDetail;
        private static Border _badgeOs;
        private static TextBlock _txtOsBadge;
        private static TextBlock _txtDrvDetail;
        private static Border _badgeDrv;
        private static TextBlock _txtDrvBadge;
        private static TextBlock _txtWvDetail;
        private static Border _badgeWv;
        private static TextBlock _txtWvBadge;
        private static TextBlock _txtVcDetail;
        private static Border _badgeVc;
        private static TextBlock _txtVcBadge;
        private static TextBlock _txtNetDetail;
        private static Border _badgeNet;
        private static TextBlock _txtNetBadge;
        private static TextBlock _txtInstallPath;
        private static CheckBox _chkDeps;
        private static CheckBox _chkDesktop;
        private static CheckBox _chkStartMenu;
        private static CheckBox _chkLaunch;
        private static TextBlock _txtStatus;
        private static TextBlock _txtPercent;
        private static ProgressBar _progressBar;
        private static TextBlock _txtSourceInfo;

        private static readonly CheckState _state = new CheckState();
        private static readonly BrushConverter _brushConv = new BrushConverter();
        private static string _installDir = GetDefaultInstallDir();
        private static string _cliPackagePath = null;
        private static bool _cliNoLaunch = false;
        private static bool _cliKeepData = false;
        private static bool _installDone = false;
        private static bool _isBusy = false;

        [STAThread]
        public static int Main(string[] args)
        {
            try
            {
                AppContext.SetSwitch("Switch.System.IO.UseLegacyPathHandling", false);
                AppContext.SetSwitch("Switch.System.IO.BlockLongPaths", false);
            }
            catch { }
            ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12 | (SecurityProtocolType)3072;

            bool isSilent = false;
            bool isUninstall = false;
            bool isCheckOnly = false;

            if (args != null)
            {
                for (int i = 0; i < args.Length; i++)
                {
                    string a = (args[i] ?? "").Trim();
                    string low = a.ToLowerInvariant();
                    if (low == "/s" || low == "-s" || low == "--silent" || low == "/silent")
                        isSilent = true;
                    else if (low == "--uninstall" || low == "/uninstall")
                        isUninstall = true;
                    else if (low == "--check" || low == "/check")
                        isCheckOnly = true;
                    else if (low == "--no-launch")
                        _cliNoLaunch = true;
                    else if (low == "--keep-data")
                        _cliKeepData = true;
                    else if (low == "--package" && i + 1 < args.Length)
                        _cliPackagePath = args[++i];
                    else if (low == "--dir" && i + 1 < args.Length)
                        _installDir = args[++i];
                }
            }

            if (isCheckOnly)
            {
                AttachConsole(-1);
                RunDiagnosticChecks(true);
                string report = BuildCheckReport();
                Console.WriteLine(report);
                try
                {
                    File.WriteAllText(Path.Combine(Path.GetTempPath(), "AvelloSetup-check.txt"), report, Encoding.UTF8);
                }
                catch { }
                return _state.OsOk ? 0 : 2;
            }

            if (isUninstall)
            {
                return RunUninstallFlow(isSilent);
            }

            if (isSilent)
            {
                return RunSilentInstallFlow();
            }

            // Use software rendering for the wizard if display driver is missing or basic
            if (IsBasicDisplayDriverPresent())
            {
                RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly;
            }

            Application app = new Application();
            _window = BuildWindow();
            _window.ContentRendered += delegate { RunChecksAsync(); };
            app.Run(_window);
            return 0;
        }

        private static string GetDefaultInstallDir()
        {
            try
            {
                using (RegistryKey k = Registry.CurrentUser.OpenSubKey(UninstallRegPath))
                {
                    if (k != null)
                    {
                        string existing = Convert.ToString(k.GetValue("InstallLocation") ?? "").Trim().Trim('"');
                        if (!string.IsNullOrEmpty(existing) && Directory.Exists(existing))
                            return existing;
                    }
                }
            }
            catch { }
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Avello");
        }

        private static Window BuildWindow()
        {
            string xaml =
@"<Window xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
        xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'
        Title='Установка Avello Browser'
        Width='700' Height='735'
        WindowStartupLocation='CenterScreen'
        WindowStyle='None'
        AllowsTransparency='True'
        Background='Transparent'
        ResizeMode='NoResize'
        FontFamily='Segoe UI'>
    <Window.Resources>
        <Style x:Key='GlassPrimaryButton' TargetType='Button'>
            <Setter Property='Foreground' Value='#FFFFFF'/>
            <Setter Property='FontSize' Value='13.5'/>
            <Setter Property='FontWeight' Value='SemiBold'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Padding' Value='22,11'/>
            <Setter Property='BorderThickness' Value='1'/>
            <Setter Property='BorderBrush' Value='#55FFFFFF'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='14' Padding='{TemplateBinding Padding}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
                            <Border.Background>
                                <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                    <GradientStop Color='#FFFB7185' Offset='0'/>
                                    <GradientStop Color='#FFA855F7' Offset='0.52'/>
                                    <GradientStop Color='#FF06B6D4' Offset='1'/>
                                </LinearGradientBrush>
                            </Border.Background>
                            <Border.Effect>
                                <DropShadowEffect BlurRadius='18' ShadowDepth='2' Opacity='0.45' Color='#A855F7'/>
                            </Border.Effect>
                            <ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.92'/>
                            </Trigger>
                            <Trigger Property='IsPressed' Value='True'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.82'/>
                            </Trigger>
                            <Trigger Property='IsEnabled' Value='False'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.42'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key='GlassGhostButton' TargetType='Button'>
            <Setter Property='Foreground' Value='#E2E8F0'/>
            <Setter Property='FontSize' Value='12.5'/>
            <Setter Property='FontWeight' Value='SemiBold'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Padding' Value='15,10'/>
            <Setter Property='Background' Value='#18FFFFFF'/>
            <Setter Property='BorderBrush' Value='#2EFFFFFF'/>
            <Setter Property='BorderThickness' Value='1'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='13' Padding='{TemplateBinding Padding}'
                                Background='{TemplateBinding Background}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
                            <ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter TargetName='Bd' Property='Background' Value='#28FFFFFF'/>
                                <Setter TargetName='Bd' Property='BorderBrush' Value='#4CFFFFFF'/>
                            </Trigger>
                            <Trigger Property='IsPressed' Value='True'>
                                <Setter TargetName='Bd' Property='Background' Value='#36FFFFFF'/>
                            </Trigger>
                            <Trigger Property='IsEnabled' Value='False'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.45'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key='WindowChromeButton' TargetType='Button'>
            <Setter Property='Width' Value='32'/>
            <Setter Property='Height' Value='32'/>
            <Setter Property='Foreground' Value='#CBD5E1'/>
            <Setter Property='FontSize' Value='12'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Background' Value='#14FFFFFF'/>
            <Setter Property='BorderBrush' Value='#22FFFFFF'/>
            <Setter Property='BorderThickness' Value='1'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='16'
                                Background='{TemplateBinding Background}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
                            <ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter TargetName='Bd' Property='Background' Value='#2EFFFFFF'/>
                                <Setter Property='Foreground' Value='#FFFFFF'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>

        <Style x:Key='VisionSwitch' TargetType='CheckBox'>
            <Setter Property='Foreground' Value='#E2E8F0'/>
            <Setter Property='FontSize' Value='12.5'/>
            <Setter Property='Margin' Value='0,5,8,5'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='CheckBox'>
                        <StackPanel Orientation='Horizontal' Background='Transparent'>
                            <Border x:Name='Track' Width='36' Height='20' CornerRadius='10'
                                    Background='#26FFFFFF' BorderBrush='#34FFFFFF' BorderThickness='1'
                                    VerticalAlignment='Center' Margin='0,0,10,0'>
                                <Border x:Name='Thumb' Width='14' Height='14' CornerRadius='7'
                                        Background='#E2E8F0' HorizontalAlignment='Left' Margin='2,0,2,0'/>
                            </Border>
                            <ContentPresenter VerticalAlignment='Center'/>
                        </StackPanel>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsChecked' Value='True'>
                                <Setter TargetName='Track' Property='BorderBrush' Value='#88FB7185'/>
                                <Setter TargetName='Track' Property='Background'>
                                    <Setter.Value>
                                        <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                            <GradientStop Color='#FFFB7185' Offset='0'/>
                                            <GradientStop Color='#FFA855F7' Offset='1'/>
                                        </LinearGradientBrush>
                                    </Setter.Value>
                                </Setter>
                                <Setter TargetName='Thumb' Property='HorizontalAlignment' Value='Right'/>
                                <Setter TargetName='Thumb' Property='Background' Value='#FFFFFF'/>
                            </Trigger>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter Property='Foreground' Value='#FFFFFF'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
    </Window.Resources>

    <!-- Spatial Glass Frame -->
    <Border CornerRadius='26' Margin='16' BorderThickness='1.3'>
        <Border.Background>
            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                <GradientStop Color='#F5090D19' Offset='0'/>
                <GradientStop Color='#F511172A' Offset='0.55'/>
                <GradientStop Color='#F50A1220' Offset='1'/>
            </LinearGradientBrush>
        </Border.Background>
        <Border.BorderBrush>
            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                <GradientStop Color='#72FFFFFF' Offset='0'/>
                <GradientStop Color='#44A855F7' Offset='0.35'/>
                <GradientStop Color='#26FFFFFF' Offset='0.65'/>
                <GradientStop Color='#7022D3EE' Offset='1'/>
            </LinearGradientBrush>
        </Border.BorderBrush>
        <Border.Effect>
            <DropShadowEffect BlurRadius='32' ShadowDepth='8' Opacity='0.72' Color='#000000'/>
        </Border.Effect>

        <Grid ClipToBounds='True'>
            <!-- Ambient Spatial Orbs inside the frosted card -->
            <Canvas IsHitTestVisible='False'>
                <Ellipse Width='380' Height='380' Canvas.Left='-110' Canvas.Top='-140' Opacity='0.35'>
                    <Ellipse.Fill>
                        <RadialGradientBrush>
                            <GradientStop Color='#AAFB7185' Offset='0'/>
                            <GradientStop Color='#55A855F7' Offset='0.45'/>
                            <GradientStop Color='#00000000' Offset='1'/>
                        </RadialGradientBrush>
                    </Ellipse.Fill>
                </Ellipse>
                <Ellipse Width='420' Height='420' Canvas.Left='340' Canvas.Top='380' Opacity='0.32'>
                    <Ellipse.Fill>
                        <RadialGradientBrush>
                            <GradientStop Color='#AA06B6D4' Offset='0'/>
                            <GradientStop Color='#443B82F6' Offset='0.5'/>
                            <GradientStop Color='#00000000' Offset='1'/>
                        </RadialGradientBrush>
                    </Ellipse.Fill>
                </Ellipse>
            </Canvas>

            <Grid>
                <Grid.RowDefinitions>
                    <RowDefinition Height='Auto'/>
                    <RowDefinition Height='*'/>
                    <RowDefinition Height='Auto'/>
                </Grid.RowDefinitions>

                <!-- Header -->
                <Border x:Name='HeaderDrag' Grid.Row='0' Padding='26,22,22,16' CornerRadius='26,26,0,0'
                        BorderBrush='#18FFFFFF' BorderThickness='0,0,0,1' Background='#0AFFFFFF'>
                    <Grid>
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width='Auto'/>
                            <ColumnDefinition Width='*'/>
                            <ColumnDefinition Width='Auto'/>
                        </Grid.ColumnDefinitions>

                        <Border Width='56' Height='56' CornerRadius='17' BorderBrush='#42FFFFFF' BorderThickness='1' Margin='0,0,16,0'>
                            <Border.Background>
                                <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                    <GradientStop Color='#FF151C32' Offset='0'/>
                                    <GradientStop Color='#FF090E1C' Offset='1'/>
                                </LinearGradientBrush>
                            </Border.Background>
                            <Border.Effect>
                                <DropShadowEffect BlurRadius='14' ShadowDepth='2' Opacity='0.5' Color='#A855F7'/>
                            </Border.Effect>
                            <Viewbox Width='38' Height='38'>
                                <Canvas Width='256' Height='256'>
                                    <Path Data='M128,42 A86,86 0 1 1 56,176' StrokeThickness='24' StrokeStartLineCap='Round' StrokeEndLineCap='Round'>
                                        <Path.Stroke>
                                            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                                <GradientStop Color='#FB7185' Offset='0'/>
                                                <GradientStop Color='#A855F7' Offset='0.5'/>
                                                <GradientStop Color='#22D3EE' Offset='1'/>
                                            </LinearGradientBrush>
                                        </Path.Stroke>
                                    </Path>
                                    <Path Data='M74,188 L128,78 L172,168' Stroke='#F8FAFC' StrokeThickness='20' StrokeStartLineCap='Round' StrokeEndLineCap='Round' StrokeLineJoin='Round'/>
                                    <Path Data='M104,148 L152,148' Stroke='#22D3EE' StrokeThickness='16' StrokeStartLineCap='Round' StrokeEndLineCap='Round'/>
                                </Canvas>
                            </Viewbox>
                        </Border>

                        <StackPanel Grid.Column='1' VerticalAlignment='Center'>
                            <StackPanel Orientation='Horizontal'>
                                <TextBlock Text='Avello Browser' Foreground='#FFFFFF' FontSize='21' FontWeight='Bold'/>
                                <Border CornerRadius='9' Background='#28FB7185' BorderBrush='#66FB7185' BorderThickness='1' Padding='9,2' Margin='10,3,0,2' VerticalAlignment='Center'>
                                    <TextBlock x:Name='TxtVersionPill' Text='VisionOS Setup' Foreground='#FECDD3' FontSize='11' FontWeight='SemiBold'/>
                                </Border>
                            </StackPanel>
                            <TextBlock Text='Единый облачный установщик • Диагностика ОС, драйверов и зависимостей'
                                       Foreground='#94A3B8' FontSize='12' Margin='0,4,0,0'/>
                        </StackPanel>

                        <StackPanel Grid.Column='2' Orientation='Horizontal' VerticalAlignment='Top'>
                            <Button x:Name='BtnMinimize' Content='—' Style='{StaticResource WindowChromeButton}' Margin='0,0,8,0'/>
                            <Button x:Name='BtnClose' Content='✕' Style='{StaticResource WindowChromeButton}'/>
                        </StackPanel>
                    </Grid>
                </Border>

                <!-- Body -->
                <StackPanel Grid.Row='1' Margin='26,14,26,10'>
                    <TextBlock Text='ДИАГНОСТИКА СИСТЕМЫ И ЛОКАЛЬНЫХ ДРАЙВЕРОВ' Foreground='#94A3B8' FontSize='10.5' FontWeight='Bold' Margin='2,0,0,8'/>

                    <Border CornerRadius='18' Background='#12FFFFFF' BorderBrush='#28FFFFFF' BorderThickness='1' Padding='16,10'>
                        <StackPanel>
                            <!-- OS Row -->
                            <Grid Margin='0,5'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Margin='0,0,10,0'>
                                    <TextBlock Text='Операционная система (64-bit)' Foreground='#F8FAFC' FontSize='13' FontWeight='SemiBold'/>
                                    <TextBlock x:Name='TxtOsDetail' Text='Определение сборки Windows...' Foreground='#94A3B8' FontSize='11.5'/>
                                </StackPanel>
                                <Border x:Name='BadgeOs' Grid.Column='1' CornerRadius='11' Padding='11,4' VerticalAlignment='Center' Background='#223B82F6' BorderBrush='#333B82F6' BorderThickness='1'>
                                    <TextBlock x:Name='TxtOsBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                                </Border>
                            </Grid>

                            <Separator Background='#18FFFFFF' Margin='0,3'/>

                            <!-- Drivers Row -->
                            <Grid Margin='0,5'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Margin='0,0,10,0'>
                                    <TextBlock Text='Драйверы GPU, DirectX 11 (DXGI) и аудио' Foreground='#F8FAFC' FontSize='13' FontWeight='SemiBold'/>
                                    <TextBlock x:Name='TxtDrvDetail' Text='Сканирование локальных устройств...' Foreground='#94A3B8' FontSize='11.5' TextTrimming='CharacterEllipsis'/>
                                </StackPanel>
                                <Border x:Name='BadgeDrv' Grid.Column='1' CornerRadius='11' Padding='11,4' VerticalAlignment='Center' Background='#223B82F6' BorderBrush='#333B82F6' BorderThickness='1'>
                                    <TextBlock x:Name='TxtDrvBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                                </Border>
                            </Grid>

                            <Separator Background='#18FFFFFF' Margin='0,3'/>

                            <!-- WebView2 Row -->
                            <Grid Margin='0,5'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Margin='0,0,10,0'>
                                    <TextBlock Text='Microsoft Edge WebView2 Runtime' Foreground='#F8FAFC' FontSize='13' FontWeight='SemiBold'/>
                                    <TextBlock x:Name='TxtWvDetail' Text='Поиск движка Chromium...' Foreground='#94A3B8' FontSize='11.5'/>
                                </StackPanel>
                                <Border x:Name='BadgeWv' Grid.Column='1' CornerRadius='11' Padding='11,4' VerticalAlignment='Center' Background='#223B82F6' BorderBrush='#333B82F6' BorderThickness='1'>
                                    <TextBlock x:Name='TxtWvBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                                </Border>
                            </Grid>

                            <Separator Background='#18FFFFFF' Margin='0,3'/>

                            <!-- VC++ Row -->
                            <Grid Margin='0,5'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Margin='0,0,10,0'>
                                    <TextBlock Text='Visual C++ 2015–2022 Redistributable (x64)' Foreground='#F8FAFC' FontSize='13' FontWeight='SemiBold'/>
                                    <TextBlock x:Name='TxtVcDetail' Text='Проверка системных библиотек...' Foreground='#94A3B8' FontSize='11.5'/>
                                </StackPanel>
                                <Border x:Name='BadgeVc' Grid.Column='1' CornerRadius='11' Padding='11,4' VerticalAlignment='Center' Background='#223B82F6' BorderBrush='#333B82F6' BorderThickness='1'>
                                    <TextBlock x:Name='TxtVcBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                                </Border>
                            </Grid>

                            <Separator Background='#18FFFFFF' Margin='0,3'/>

                            <!-- Cloud & Disk Row -->
                            <Grid Margin='0,5'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel Margin='0,0,10,0'>
                                    <TextBlock Text='Облачный пакет GitHub и диск' Foreground='#F8FAFC' FontSize='13' FontWeight='SemiBold'/>
                                    <TextBlock x:Name='TxtNetDetail' Text='Подключение к GitHub Releases...' Foreground='#94A3B8' FontSize='11.5' TextTrimming='CharacterEllipsis'/>
                                </StackPanel>
                                <Border x:Name='BadgeNet' Grid.Column='1' CornerRadius='11' Padding='11,4' VerticalAlignment='Center' Background='#223B82F6' BorderBrush='#333B82F6' BorderThickness='1'>
                                    <TextBlock x:Name='TxtNetBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                                </Border>
                            </Grid>
                        </StackPanel>
                    </Border>

                    <!-- Install Path + Options -->
                    <TextBlock Text='ПАПКА И ПАРАМЕТРЫ УСТАНОВКИ' Foreground='#94A3B8' FontSize='10.5' FontWeight='Bold' Margin='2,14,0,8'/>
                    <Border CornerRadius='18' Background='#0EFFFFFF' BorderBrush='#22FFFFFF' BorderThickness='1' Padding='16,10'>
                        <StackPanel>
                            <Grid Margin='0,0,0,6'>
                                <Grid.ColumnDefinitions>
                                    <ColumnDefinition Width='*'/>
                                    <ColumnDefinition Width='Auto'/>
                                </Grid.ColumnDefinitions>
                                <StackPanel VerticalAlignment='Center' Margin='0,0,12,0'>
                                    <TextBlock Text='Папка установки Avello' Foreground='#94A3B8' FontSize='11'/>
                                    <TextBlock x:Name='TxtInstallPath' Text='C:\Users\...\AppData\Local\Avello' Foreground='#F1F5F9' FontSize='12.5' FontWeight='SemiBold' TextTrimming='CharacterEllipsis'/>
                                </StackPanel>
                                <Button x:Name='BtnBrowse' Grid.Column='1' Content='Изменить...' Style='{StaticResource GlassGhostButton}' Padding='12,6' FontSize='11.5'/>
                            </Grid>
                            <Separator Background='#16FFFFFF' Margin='0,2,0,4'/>
                            <UniformGrid Columns='2'>
                                <CheckBox x:Name='ChkDeps' Content='Доустановить WebView2 и VC++' IsChecked='True' Style='{StaticResource VisionSwitch}'/>
                                <CheckBox x:Name='ChkDesktop' Content='Ярлык на рабочем столе' IsChecked='True' Style='{StaticResource VisionSwitch}'/>
                                <CheckBox x:Name='ChkStartMenu' Content='Ярлык в меню «Пуск»' IsChecked='True' Style='{StaticResource VisionSwitch}'/>
                                <CheckBox x:Name='ChkLaunch' Content='Запустить Avello после установки' IsChecked='True' Style='{StaticResource VisionSwitch}'/>
                            </UniformGrid>
                        </StackPanel>
                    </Border>

                    <!-- Progress -->
                    <StackPanel Margin='0,14,0,0'>
                        <Grid Margin='2,0,2,6'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <TextBlock x:Name='TxtStatus' Text='Инициализация диагностики...' Foreground='#F1F5F9' FontSize='12.5' FontWeight='Medium'/>
                            <TextBlock x:Name='TxtPercent' Grid.Column='1' Text='0%' Foreground='#22D3EE' FontSize='12.5' FontWeight='Bold'/>
                        </Grid>
                        <Border CornerRadius='6' Height='10' Background='#1EFFFFFF' ClipToBounds='True'>
                            <ProgressBar x:Name='ProgressBar' Minimum='0' Maximum='100' Value='0' Height='10'
                                         Background='Transparent' BorderThickness='0'>
                                <ProgressBar.Foreground>
                                    <LinearGradientBrush StartPoint='0,0' EndPoint='1,0'>
                                        <GradientStop Color='#FFFB7185' Offset='0'/>
                                        <GradientStop Color='#FFA855F7' Offset='0.5'/>
                                        <GradientStop Color='#FF22D3EE' Offset='1'/>
                                    </LinearGradientBrush>
                                </ProgressBar.Foreground>
                            </ProgressBar>
                        </Border>
                        <TextBlock x:Name='TxtSourceInfo' Text='Источник: облачная загрузка с GitHub Releases (iDominiqe/Avello)'
                                   Foreground='#94A3B8' FontSize='11' Margin='2,6,0,0'/>
                    </StackPanel>
                </StackPanel>

                <!-- Footer -->
                <Border Grid.Row='2' Padding='26,14,26,20' BorderBrush='#18FFFFFF' BorderThickness='0,1,0,0' Background='#08FFFFFF'>
                    <Grid>
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width='Auto'/>
                            <ColumnDefinition Width='Auto'/>
                            <ColumnDefinition Width='*'/>
                            <ColumnDefinition Width='Auto'/>
                        </Grid.ColumnDefinitions>

                        <Button x:Name='BtnRecheck' Content='Повторить проверку' Style='{StaticResource GlassGhostButton}' Margin='0,0,8,0'/>
                        <Button x:Name='BtnDrivers' Grid.Column='1' Content='Драйверы Windows' Style='{StaticResource GlassGhostButton}'/>
                        <Button x:Name='BtnInstall' Grid.Column='3' Content='Установить Avello' Style='{StaticResource GlassPrimaryButton}' MinWidth='195'/>
                    </Grid>
                </Border>
            </Grid>
        </Grid>
    </Border>
</Window>";

            Window win = (Window)XamlReader.Parse(xaml);
            Border header = (Border)win.FindName("HeaderDrag");
            Button btnMin = (Button)win.FindName("BtnMinimize");
            Button btnClose = (Button)win.FindName("BtnClose");
            _btnRecheck = (Button)win.FindName("BtnRecheck");
            _btnDrivers = (Button)win.FindName("BtnDrivers");
            _btnBrowse = (Button)win.FindName("BtnBrowse");
            _btnInstall = (Button)win.FindName("BtnInstall");
            _txtVersionPill = (TextBlock)win.FindName("TxtVersionPill");
            _txtOsDetail = (TextBlock)win.FindName("TxtOsDetail");
            _badgeOs = (Border)win.FindName("BadgeOs");
            _txtOsBadge = (TextBlock)win.FindName("TxtOsBadge");
            _txtDrvDetail = (TextBlock)win.FindName("TxtDrvDetail");
            _badgeDrv = (Border)win.FindName("BadgeDrv");
            _txtDrvBadge = (TextBlock)win.FindName("TxtDrvBadge");
            _txtWvDetail = (TextBlock)win.FindName("TxtWvDetail");
            _badgeWv = (Border)win.FindName("BadgeWv");
            _txtWvBadge = (TextBlock)win.FindName("TxtWvBadge");
            _txtVcDetail = (TextBlock)win.FindName("TxtVcDetail");
            _badgeVc = (Border)win.FindName("BadgeVc");
            _txtVcBadge = (TextBlock)win.FindName("TxtVcBadge");
            _txtNetDetail = (TextBlock)win.FindName("TxtNetDetail");
            _badgeNet = (Border)win.FindName("BadgeNet");
            _txtNetBadge = (TextBlock)win.FindName("TxtNetBadge");
            _txtInstallPath = (TextBlock)win.FindName("TxtInstallPath");
            _chkDeps = (CheckBox)win.FindName("ChkDeps");
            _chkDesktop = (CheckBox)win.FindName("ChkDesktop");
            _chkStartMenu = (CheckBox)win.FindName("ChkStartMenu");
            _chkLaunch = (CheckBox)win.FindName("ChkLaunch");
            _txtStatus = (TextBlock)win.FindName("TxtStatus");
            _txtPercent = (TextBlock)win.FindName("TxtPercent");
            _progressBar = (ProgressBar)win.FindName("ProgressBar");
            _txtSourceInfo = (TextBlock)win.FindName("TxtSourceInfo");

            _txtInstallPath.Text = _installDir;

            header.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs e)
            {
                if (e.LeftButton == MouseButtonState.Pressed) win.DragMove();
            };
            btnMin.Click += delegate { win.WindowState = WindowState.Minimized; };
            btnClose.Click += delegate { win.Close(); };
            _btnRecheck.Click += delegate { if (!_isBusy) RunChecksAsync(); };
            _btnDrivers.Click += delegate { OpenDriverUpdateTools(); };
            _btnBrowse.Click += delegate { ChooseInstallFolder(); };
            _btnInstall.Click += delegate { StartInstallAsync(); };

            return win;
        }

        private static void ChooseInstallFolder()
        {
            if (_isBusy || _installDone) return;
            using (System.Windows.Forms.FolderBrowserDialog dlg = new System.Windows.Forms.FolderBrowserDialog())
            {
                dlg.Description = "Выберите папку для установки Avello Browser";
                dlg.SelectedPath = _installDir;
                if (dlg.ShowDialog() == System.Windows.Forms.DialogResult.OK && !string.IsNullOrWhiteSpace(dlg.SelectedPath))
                {
                    string picked = dlg.SelectedPath.TrimEnd('\\');
                    string leaf = Path.GetFileName(picked);
                    if (!string.Equals(leaf, "Avello", StringComparison.OrdinalIgnoreCase))
                    {
                        picked = Path.Combine(picked, "Avello");
                    }
                    _installDir = picked;
                    _txtInstallPath.Text = _installDir;
                }
            }
        }

        private static void OnUi(Action action)
        {
            if (_window == null) return;
            if (_window.Dispatcher.CheckAccess()) action();
            else _window.Dispatcher.Invoke(action);
        }

        private static void SetBadge(Border border, TextBlock txt, string text, string state)
        {
            OnUi(delegate
            {
                txt.Text = text;
                if (state == "ok")
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#2410B981");
                    border.BorderBrush = (Brush)_brushConv.ConvertFromString("#4410B981");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#6EE7B7");
                }
                else if (state == "warn")
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#28F59E0B");
                    border.BorderBrush = (Brush)_brushConv.ConvertFromString("#4CF59E0B");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#FCD34D");
                }
                else if (state == "busy")
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#2806B6D4");
                    border.BorderBrush = (Brush)_brushConv.ConvertFromString("#4C06B6D4");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#67E8F9");
                }
                else
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#2AEF4444");
                    border.BorderBrush = (Brush)_brushConv.ConvertFromString("#4CEF4444");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#FCA5A5");
                }
            });
        }

        private static void SetStatus(string msg, int percent)
        {
            if (_window == null) return;
            OnUi(delegate
            {
                _txtStatus.Text = msg;
                if (percent >= 0)
                {
                    _progressBar.Value = percent;
                    _txtPercent.Text = percent + "%";
                }
            });
        }

        private static void RunDiagnosticChecks(bool queryCloud)
        {
            // 1. OS Check using RtlGetVersion + Registry + Win10/11 Manifest
            DetectWindowsVersion();

            // 2. Local Drivers (GPU, DirectX 11/DXGI, Audio)
            InspectLocalDrivers();

            // 3. WebView2 Runtime
            _state.WebView2Version = GetWebView2Version() ?? "";
            _state.WebView2Ok = !string.IsNullOrEmpty(_state.WebView2Version);

            // 4. Visual C++ 2015-2022 x64
            _state.VcRedistVersion = GetVcRedistVersion() ?? "";
            _state.VcRedistOk = !string.IsNullOrEmpty(_state.VcRedistVersion);

            // 5. Disk space & package source
            _state.FreeDiskGb = GetFreeDiskGb(_installDir);
            _state.DiskOk = _state.FreeDiskGb >= 0.3;
            _state.LocalPackageZip = FindLocalPackageZip() ?? "";
            _state.CloudRelease = null;

            bool netAvailable = NetworkInterface.GetIsNetworkAvailable();
            if (queryCloud && netAvailable)
            {
                try { _state.CloudRelease = FetchLatestGitHubRelease(); } catch { }
            }
            _state.NetOk = netAvailable && _state.CloudRelease != null &&
                (!string.IsNullOrEmpty(_state.CloudRelease.ZipUrl) || !string.IsNullOrEmpty(_state.CloudRelease.LegacySetupUrl));
        }

        private static string BuildCheckReport()
        {
            StringBuilder sb = new StringBuilder();
            sb.AppendLine("OS: " + _state.OsDisplayName + " | OK=" + _state.OsOk + " (Major=" + _state.OsMajor + ", Build=" + _state.OsBuild + ", x64=" + Environment.Is64BitOperatingSystem + ")");
            sb.AppendLine("Drivers: " + _state.DriverDetail + " | OK=" + _state.DriversOk + " | Warn=" + _state.DriversWarn);
            sb.AppendLine("WebView2: " + (_state.WebView2Ok ? _state.WebView2Version : "MISSING"));
            sb.AppendLine("VC++ x64: " + (_state.VcRedistOk ? _state.VcRedistVersion : "MISSING"));
            sb.AppendLine("Disk Free: " + string.Format("{0:0.0} GB (OK={1})", _state.FreeDiskGb, _state.DiskOk));
            sb.AppendLine("Local Zip: " + (string.IsNullOrEmpty(_state.LocalPackageZip) ? "none" : _state.LocalPackageZip));
            sb.AppendLine("GitHub Cloud: " + (_state.CloudRelease != null ? (_state.CloudRelease.TagName + " -> " + (_state.CloudRelease.ZipName ?? _state.CloudRelease.LegacySetupName)) : "unavailable"));
            return sb.ToString();
        }

        private static void RunChecksAsync()
        {
            _isBusy = true;
            OnUi(delegate
            {
                _btnRecheck.IsEnabled = false;
                _btnInstall.IsEnabled = false;
                _btnBrowse.IsEnabled = false;
            });

            Thread worker = new Thread(delegate()
            {
                try
                {
                    SetStatus("Проверка Windows, локальных драйверов и компонентов...", 12);
                    RunDiagnosticChecks(true);

                    OnUi(delegate
                    {
                        _txtOsDetail.Text = string.Format("{0} (Build {1}) • {2}",
                            _state.OsDisplayName, _state.OsBuild, Environment.Is64BitOperatingSystem ? "x64" : "x86");
                    });
                    SetBadge(_badgeOs, _txtOsBadge, _state.OsOk ? "Готово" : "Нужна Win 10+ x64", _state.OsOk ? "ok" : "err");

                    OnUi(delegate { _txtDrvDetail.Text = _state.DriverDetail; });
                    if (_state.DriversOk && !_state.DriversWarn)
                        SetBadge(_badgeDrv, _txtDrvBadge, "Драйверы OK", "ok");
                    else if (_state.DriversWarn)
                        SetBadge(_badgeDrv, _txtDrvBadge, "Нужен драйвер GPU", "warn");
                    else
                        SetBadge(_badgeDrv, _txtDrvBadge, "Ошибка драйвера", "err");

                    OnUi(delegate
                    {
                        _txtWvDetail.Text = _state.WebView2Ok
                            ? "Установлен Microsoft Edge WebView2 v" + _state.WebView2Version
                            : "Отсутствует — будет установлен автоматически";
                    });
                    SetBadge(_badgeWv, _txtWvBadge, _state.WebView2Ok ? "Установлен" : "Будет установлен", _state.WebView2Ok ? "ok" : "warn");

                    OnUi(delegate
                    {
                        _txtVcDetail.Text = _state.VcRedistOk
                            ? "Установлен Visual C++ x64 (" + _state.VcRedistVersion + ")"
                            : "Отсутствует — будет установлен автоматически";
                    });
                    SetBadge(_badgeVc, _txtVcBadge, _state.VcRedistOk ? "Установлен" : "Будет установлен", _state.VcRedistOk ? "ok" : "warn");

                    OnUi(delegate
                    {
                        if (!string.IsNullOrEmpty(_state.LocalPackageZip))
                        {
                            double mb = new FileInfo(_state.LocalPackageZip).Length / (1024.0 * 1024.0);
                            _txtNetDetail.Text = string.Format("Локальный пакет {0} ({1:0.1} МБ) • Свободно {2:0.0} ГБ",
                                Path.GetFileName(_state.LocalPackageZip), mb, _state.FreeDiskGb);
                            _txtSourceInfo.Text = "Источник: локальный архив " + Path.GetFileName(_state.LocalPackageZip);
                            SetBadge(_badgeNet, _txtNetBadge, _state.DiskOk ? "Готово локально" : "Мало места", _state.DiskOk ? "ok" : "err");
                        }
                        else if (_state.CloudRelease != null && (!string.IsNullOrEmpty(_state.CloudRelease.ZipUrl) || !string.IsNullOrEmpty(_state.CloudRelease.LegacySetupUrl)))
                        {
                            long bytes = _state.CloudRelease.ZipSize > 0 ? _state.CloudRelease.ZipSize : _state.CloudRelease.LegacySetupSize;
                            double mb = bytes > 0 ? (bytes / (1024.0 * 1024.0)) : 9.6;
                            _txtVersionPill.Text = "Cloud " + _state.CloudRelease.TagName;
                            _txtNetDetail.Text = string.Format("GitHub {0} (~{1:0.1} МБ) • Свободно {2:0.0} ГБ",
                                _state.CloudRelease.TagName, mb, _state.FreeDiskGb);
                            _txtSourceInfo.Text = string.Format("Источник: облачная загрузка с GitHub ({0} • {1})", RepoSlug, _state.CloudRelease.TagName);
                            SetBadge(_badgeNet, _txtNetBadge, _state.DiskOk ? "Облако готово" : "Мало места", _state.DiskOk ? "ok" : "err");
                        }
                        else if (NetworkInterface.GetIsNetworkAvailable())
                        {
                            _txtNetDetail.Text = string.Format("Сеть активна (релиз на GitHub не найден) • Свободно {0:0.0} ГБ", _state.FreeDiskGb);
                            _txtSourceInfo.Text = "Источник: GitHub Releases (" + RepoSlug + ")";
                            SetBadge(_badgeNet, _txtNetBadge, "Нет релиза", "warn");
                        }
                        else
                        {
                            _txtNetDetail.Text = string.Format("Нет подключения к сети • Свободно {0:0.0} ГБ", _state.FreeDiskGb);
                            SetBadge(_badgeNet, _txtNetBadge, "Офлайн", "err");
                        }
                    });

                    int missing = (!_state.WebView2Ok ? 1 : 0) + (!_state.VcRedistOk ? 1 : 0);
                    if (!_state.OsOk)
                        SetStatus("Требуется 64-разрядная Windows 10 или Windows 11", 0);
                    else if (!_state.DiskOk)
                        SetStatus("Недостаточно свободного места на диске", 0);
                    else if (missing == 0 && !_state.DriversWarn)
                        SetStatus("Система, драйверы и компоненты готовы — можно устанавливать Avello", 0);
                    else if (_state.DriversWarn)
                        SetStatus("Обнаружен базовый драйвер графики — рекомендуется обновить драйвер GPU", 0);
                    else
                        SetStatus("Недостающие компоненты (" + missing + ") установятся автоматически", 0);
                }
                finally
                {
                    _isBusy = false;
                    OnUi(delegate
                    {
                        _btnRecheck.IsEnabled = true;
                        _btnInstall.IsEnabled = _state.OsOk && _state.DiskOk;
                        _btnBrowse.IsEnabled = !_installDone;
                    });
                }
            });
            worker.IsBackground = true;
            worker.Start();
        }

        private static void StartInstallAsync()
        {
            if (_installDone)
            {
                _window.Close();
                return;
            }
            if (_isBusy) return;
            _isBusy = true;

            bool installDeps = false;
            bool makeDesktop = false;
            bool makeStartMenu = false;
            bool launchAfter = false;
            OnUi(delegate
            {
                _btnInstall.IsEnabled = false;
                _btnRecheck.IsEnabled = false;
                _btnBrowse.IsEnabled = false;
                installDeps = _chkDeps.IsChecked == true;
                makeDesktop = _chkDesktop.IsChecked == true;
                makeStartMenu = _chkStartMenu.IsChecked == true;
                launchAfter = _chkLaunch.IsChecked == true;
            });

            Thread worker = new Thread(delegate()
            {
                try
                {
                    PerformInstall(installDeps, makeDesktop, makeStartMenu, launchAfter, false);
                    _installDone = true;
                    OnUi(delegate
                    {
                        _btnInstall.Content = "Готово — Закрыть";
                        _btnInstall.IsEnabled = true;
                    });
                }
                catch (Exception ex)
                {
                    SetStatus("Ошибка: " + ex.Message, 0);
                    OnUi(delegate
                    {
                        MessageBox.Show(_window, ex.Message, "Ошибка установки Avello", MessageBoxButton.OK, MessageBoxImage.Error);
                        _btnInstall.IsEnabled = true;
                        _btnRecheck.IsEnabled = true;
                        _btnBrowse.IsEnabled = true;
                    });
                }
                finally
                {
                    _isBusy = false;
                }
            });
            worker.IsBackground = true;
            worker.Start();
        }

        private static int RunSilentInstallFlow()
        {
            try
            {
                RunDiagnosticChecks(string.IsNullOrEmpty(_cliPackagePath));
                if (!_state.OsOk) throw new Exception("Требуется Windows 10/11 x64.");
                if (!_state.DiskOk) throw new Exception("Недостаточно места на диске.");
                PerformInstall(true, true, true, !_cliNoLaunch, true);
                return 0;
            }
            catch (Exception ex)
            {
                WriteLog("SILENT_INSTALL_ERROR: " + ex.ToString());
                return 1;
            }
        }

        private static List<string> GetAllAvelloUserDataDirs()
        {
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string roamingApp = Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
            string[] candidates = new string[]
            {
                Path.Combine(localApp, "avello"),
                Path.Combine(roamingApp, "avello"),
                Path.Combine(localApp, "AvelloData"),
                Path.Combine(roamingApp, "Avello"),
                Path.Combine(localApp, "browser"),
                Path.Combine(roamingApp, "browser"),
                Path.Combine(localApp, "dev.browser.browser"),
                Path.Combine(roamingApp, "dev.browser.browser")
            };
            List<string> unique = new List<string>();
            HashSet<string> seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (string raw in candidates)
            {
                if (string.IsNullOrEmpty(raw)) continue;
                string full = Path.GetFullPath(raw);
                if (seen.Add(full)) unique.Add(full);
            }
            return unique;
        }

        private static long ComputeDirSizeBytes(string rootDir)
        {
            if (string.IsNullOrEmpty(rootDir) || !Directory.Exists(rootDir)) return 0;
            long total = 0;
            try
            {
                foreach (string file in Directory.GetFiles(rootDir, "*", SearchOption.AllDirectories))
                {
                    try { total += new FileInfo(file).Length; } catch { }
                }
            }
            catch { }
            return total;
        }

        private static string FormatSizeMb(long bytes)
        {
            double mb = bytes / (1024.0 * 1024.0);
            if (mb >= 1024.0) return string.Format("{0:0.0} ГБ", mb / 1024.0);
            return string.Format("{0:0.0} МБ", mb);
        }

        private static bool ForceDeleteDirectory(string dirPath)
        {
            if (string.IsNullOrEmpty(dirPath) || !Directory.Exists(dirPath)) return true;
            try
            {
                foreach (string file in Directory.GetFiles(dirPath, "*", SearchOption.AllDirectories))
                {
                    try
                    {
                        File.SetAttributes(file, FileAttributes.Normal);
                        File.Delete(file);
                    }
                    catch { }
                }
                foreach (string sub in Directory.GetDirectories(dirPath, "*", SearchOption.AllDirectories))
                {
                    try { File.SetAttributes(sub, FileAttributes.Normal); } catch { }
                }
                Directory.Delete(dirPath, true);
            }
            catch { }
            if (Directory.Exists(dirPath))
            {
                try
                {
                    ProcessStartInfo psi = new ProcessStartInfo("cmd.exe", string.Format("/c rmdir /s /q \"{0}\"", dirPath));
                    psi.WorkingDirectory = Path.GetTempPath();
                    psi.WindowStyle = ProcessWindowStyle.Hidden;
                    psi.CreateNoWindow = true;
                    psi.UseShellExecute = false;
                    using (Process p = Process.Start(psi))
                    {
                        p.WaitForExit(10000);
                    }
                }
                catch { }
            }
            return !Directory.Exists(dirPath);
        }

        private static void PerformUninstall(bool wipeUserData, bool isSilent, Action<string, int> progress)
        {
            progress("Завершение процессов Avello и WebView2...", 12);
            StopRunningAvelloProcesses(true);
            Thread.Sleep(250);

            progress("Удаление ярлыков и записей реестра Windows...", 32);
            string desktopLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Avello.lnk");
            string commonDesktopLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.CommonDesktopDirectory), "Avello.lnk");
            string startMenuDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Avello");
            string startMenuRootLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Avello.lnk");
            TryDeleteFile(desktopLnk);
            TryDeleteFile(commonDesktopLnk);
            TryDeleteFile(startMenuRootLnk);
            ForceDeleteDirectory(startMenuDir);

            try { Registry.CurrentUser.DeleteSubKeyTree(UninstallRegPath, false); } catch { }
            try
            {
                using (RegistryKey runKey = Registry.CurrentUser.OpenSubKey(RunRegPath, true))
                {
                    if (runKey != null) runKey.DeleteValue("Avello", false);
                }
            }
            catch { }

            List<string> pendingCleanup = new List<string>();
            if (wipeUserData)
            {
                progress("Очистка кэша, истории, профилей и сейфа паролей...", 58);
                List<string> dataDirs = GetAllAvelloUserDataDirs();
                foreach (string d in dataDirs)
                {
                    if (!Directory.Exists(d)) continue;
                    // Never delete the install folder inside data loop (handled cleanly below)
                    if (string.Equals(Path.GetFullPath(d).TrimEnd('\\'), Path.GetFullPath(_installDir).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                        continue;
                    if (!ForceDeleteDirectory(d))
                        pendingCleanup.Add(d);
                }

                // Clean temporary check / cache artifacts
                try
                {
                    string tempRoot = Path.GetTempPath();
                    ForceDeleteDirectory(Path.Combine(tempRoot, "AvelloSetupCache"));
                    TryDeleteFile(Path.Combine(tempRoot, "AvelloSetup-check.txt"));
                    TryDeleteFile(Path.Combine(tempRoot, "AvelloSetup.log"));
                    foreach (string dir in Directory.GetDirectories(tempRoot, "avello-check-*"))
                    {
                        ForceDeleteDirectory(dir);
                    }
                }
                catch { }
            }

            progress("Удаление файлов программы Avello...", 84);
            string installDir = Path.GetFullPath(_installDir);
            string selfExe = Path.GetFullPath(Assembly.GetEntryAssembly().Location);
            if (Directory.Exists(installDir))
            {
                TryDeleteFile(Path.Combine(installDir, "Avello.exe"));
                TryDeleteFile(Path.Combine(installDir, "browser-app.exe"));
                TryDeleteFile(Path.Combine(installDir, "WebView2Loader.dll"));
                TryDeleteFile(Path.Combine(installDir, "Avello.ru.txt"));
                ForceDeleteDirectory(Path.Combine(installDir, "EBWebView"));
                ForceDeleteDirectory(Path.Combine(installDir, "Avello.exe.WebView2"));

                string uninstExe = Path.GetFullPath(Path.Combine(installDir, "Uninstall.exe"));
                if (string.Equals(selfExe, uninstExe, StringComparison.OrdinalIgnoreCase)
                    || selfExe.StartsWith(installDir.TrimEnd('\\') + "\\", StringComparison.OrdinalIgnoreCase))
                {
                    pendingCleanup.Add(installDir);
                }
                else
                {
                    TryDeleteFile(uninstExe);
                    if (!ForceDeleteDirectory(installDir))
                        pendingCleanup.Add(installDir);
                }
            }

            if (pendingCleanup.Count > 0)
            {
                ScheduleSelfCleanup(pendingCleanup);
            }
            progress("Avello Browser и все выбранные данные полностью удалены.", 100);
            if (!isSilent) Thread.Sleep(250);
        }

        private static int RunUninstallFlow(bool isSilent)
        {
            try
            {
                if (isSilent)
                {
                    PerformUninstall(!_cliKeepData, true, delegate { });
                    return 0;
                }

                if (IsBasicDisplayDriverPresent())
                {
                    RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly;
                }

                long appBytes = ComputeDirSizeBytes(_installDir);
                long dataBytes = 0;
                foreach (string d in GetAllAvelloUserDataDirs())
                {
                    if (!string.Equals(Path.GetFullPath(d).TrimEnd('\\'), Path.GetFullPath(_installDir).TrimEnd('\\'), StringComparison.OrdinalIgnoreCase))
                        dataBytes += ComputeDirSizeBytes(d);
                }

                string uninstallXaml =
@"<Window xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
        xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'
        Title='Удаление Avello Browser'
        Width='620' Height='535'
        WindowStartupLocation='CenterScreen'
        WindowStyle='None'
        AllowsTransparency='True'
        Background='Transparent'
        ResizeMode='NoResize'
        FontFamily='Segoe UI'>
    <Window.Resources>
        <Style x:Key='DangerPrimaryButton' TargetType='Button'>
            <Setter Property='Foreground' Value='#FFFFFF'/>
            <Setter Property='FontSize' Value='13'/>
            <Setter Property='FontWeight' Value='SemiBold'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Padding' Value='20,10'/>
            <Setter Property='BorderThickness' Value='1'/>
            <Setter Property='BorderBrush' Value='#55FFFFFF'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='14' Padding='{TemplateBinding Padding}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
                            <Border.Background>
                                <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                    <GradientStop Color='#FFF43F5E' Offset='0'/>
                                    <GradientStop Color='#FFEC4899' Offset='0.55'/>
                                    <GradientStop Color='#FFA855F7' Offset='1'/>
                                </LinearGradientBrush>
                            </Border.Background>
                            <ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.9'/>
                            </Trigger>
                            <Trigger Property='IsEnabled' Value='False'>
                                <Setter TargetName='Bd' Property='Opacity' Value='0.45'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
        <Style x:Key='GhostBtn' TargetType='Button'>
            <Setter Property='Foreground' Value='#E2E8F0'/>
            <Setter Property='FontSize' Value='12.5'/>
            <Setter Property='FontWeight' Value='SemiBold'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Padding' Value='16,10'/>
            <Setter Property='Background' Value='#18FFFFFF'/>
            <Setter Property='BorderBrush' Value='#2EFFFFFF'/>
            <Setter Property='BorderThickness' Value='1'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='13' Padding='{TemplateBinding Padding}'
                                Background='{TemplateBinding Background}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
                            <ContentPresenter HorizontalAlignment='Center' VerticalAlignment='Center'/>
                        </Border>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsMouseOver' Value='True'>
                                <Setter TargetName='Bd' Property='Background' Value='#2BFFFFFF'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
        <Style x:Key='VisionSwitch' TargetType='CheckBox'>
            <Setter Property='Foreground' Value='#F1F5F9'/>
            <Setter Property='FontSize' Value='12.5'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='CheckBox'>
                        <StackPanel Orientation='Horizontal' Background='Transparent'>
                            <Border x:Name='Track' Width='36' Height='20' CornerRadius='10'
                                    Background='#26FFFFFF' BorderBrush='#34FFFFFF' BorderThickness='1'
                                    VerticalAlignment='Center' Margin='0,0,10,0'>
                                <Border x:Name='Thumb' Width='14' Height='14' CornerRadius='7'
                                        Background='#E2E8F0' HorizontalAlignment='Left' Margin='2,0,2,0'/>
                            </Border>
                            <ContentPresenter VerticalAlignment='Center'/>
                        </StackPanel>
                        <ControlTemplate.Triggers>
                            <Trigger Property='IsChecked' Value='True'>
                                <Setter TargetName='Track' Property='BorderBrush' Value='#88FB7185'/>
                                <Setter TargetName='Track' Property='Background'>
                                    <Setter.Value>
                                        <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                            <GradientStop Color='#FFF43F5E' Offset='0'/>
                                            <GradientStop Color='#FFA855F7' Offset='1'/>
                                        </LinearGradientBrush>
                                    </Setter.Value>
                                </Setter>
                                <Setter TargetName='Thumb' Property='HorizontalAlignment' Value='Right'/>
                                <Setter TargetName='Thumb' Property='Background' Value='#FFFFFF'/>
                            </Trigger>
                        </ControlTemplate.Triggers>
                    </ControlTemplate>
                </Setter.Value>
            </Setter>
        </Style>
    </Window.Resources>

    <Border CornerRadius='24' Margin='14' BorderThickness='1.3'>
        <Border.Background>
            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                <GradientStop Color='#F5090D19' Offset='0'/>
                <GradientStop Color='#F515162B' Offset='0.6'/>
                <GradientStop Color='#F50A1220' Offset='1'/>
            </LinearGradientBrush>
        </Border.Background>
        <Border.BorderBrush>
            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                <GradientStop Color='#66FFFFFF' Offset='0'/>
                <GradientStop Color='#55F43F5E' Offset='0.5'/>
                <GradientStop Color='#66A855F7' Offset='1'/>
            </LinearGradientBrush>
        </Border.BorderBrush>
        <Border.Effect>
            <DropShadowEffect BlurRadius='28' ShadowDepth='6' Opacity='0.7' Color='#000000'/>
        </Border.Effect>
        <Grid>
            <Grid.RowDefinitions>
                <RowDefinition Height='Auto'/>
                <RowDefinition Height='*'/>
                <RowDefinition Height='Auto'/>
            </Grid.RowDefinitions>

            <Border x:Name='UHeader' Background='Transparent' Padding='24,20,20,12'>
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width='*'/>
                        <ColumnDefinition Width='Auto'/>
                    </Grid.ColumnDefinitions>
                    <StackPanel>
                        <TextBlock Text='Удаление Avello Browser' Foreground='#FFFFFF' FontSize='20' FontWeight='Bold'/>
                        <TextBlock Text='Полное удаление браузера без остаточных файлов и кэша' Foreground='#94A3B8' FontSize='12' Margin='0,4,0,0'/>
                    </StackPanel>
                    <Button x:Name='UBtnClose' Grid.Column='1' Content='✕' Style='{StaticResource GhostBtn}' Padding='10,6'/>
                </Grid>
            </Border>

            <StackPanel Grid.Row='1' Margin='24,6,24,10'>
                <Border CornerRadius='14' Background='#12FFFFFF' BorderBrush='#22FFFFFF' BorderThickness='1' Padding='16,12' Margin='0,0,0,10'>
                    <StackPanel>
                        <TextBlock Text='ЧТО БУДЕТ УДАЛЕНО' Foreground='#94A3B8' FontSize='10.5' FontWeight='Bold' Margin='0,0,0,8'/>
                        <TextBlock x:Name='UTxtAppLine' Foreground='#F8FAFC' FontSize='12.5' Margin='0,0,0,4'/>
                        <TextBlock x:Name='UTxtDataLine' Foreground='#CBD5E1' FontSize='12.5' Margin='0,0,0,4'/>
                        <TextBlock Text='• Ярлыки на рабочем столе и в меню Пуск, запись автозапуска и реестр' Foreground='#94A3B8' FontSize='12'/>
                    </StackPanel>
                </Border>

                <Border CornerRadius='14' Background='#18F43F5E' BorderBrush='#3CF43F5E' BorderThickness='1' Padding='14,12' Margin='0,0,0,14'>
                    <CheckBox x:Name='UChkWipeData' Style='{StaticResource VisionSwitch}' IsChecked='True'
                              Content='Удалить весь кэш, профили, расширения, историю и сохранённые пароли'/>
                </Border>

                <Grid Margin='2,0,2,6'>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width='*'/>
                        <ColumnDefinition Width='Auto'/>
                    </Grid.ColumnDefinitions>
                    <TextBlock x:Name='UTxtStatus' Text='Готово к удалению Avello Browser.' Foreground='#E2E8F0' FontSize='12.5'/>
                    <TextBlock x:Name='UTxtPercent' Grid.Column='1' Text='0%' Foreground='#FB7185' FontSize='12.5' FontWeight='Bold'/>
                </Grid>
                <Border CornerRadius='6' Height='10' Background='#1AFFFFFF' BorderBrush='#28FFFFFF' BorderThickness='1' ClipToBounds='True'>
                    <ProgressBar x:Name='UProgress' Minimum='0' Maximum='100' Value='0' Background='Transparent' BorderThickness='0'>
                        <ProgressBar.Foreground>
                            <LinearGradientBrush StartPoint='0,0' EndPoint='1,0'>
                                <GradientStop Color='#FFF43F5E' Offset='0'/>
                                <GradientStop Color='#FFA855F7' Offset='1'/>
                            </LinearGradientBrush>
                        </ProgressBar.Foreground>
                    </ProgressBar>
                </Border>
            </StackPanel>

            <Border Grid.Row='2' Padding='24,14,24,18' BorderBrush='#18FFFFFF' BorderThickness='0,1,0,0' Background='#08FFFFFF'>
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width='Auto'/>
                        <ColumnDefinition Width='*'/>
                        <ColumnDefinition Width='Auto'/>
                    </Grid.ColumnDefinitions>
                    <Button x:Name='UBtnCancel' Content='Отмена' Style='{StaticResource GhostBtn}'/>
                    <Button x:Name='UBtnRemove' Grid.Column='2' Content='Удалить Avello' Style='{StaticResource DangerPrimaryButton}' MinWidth='180'/>
                </Grid>
            </Border>
        </Grid>
    </Border>
</Window>";

                Application app = new Application();
                Window uwin = (Window)XamlReader.Parse(uninstallXaml);
                Border uHeader = (Border)uwin.FindName("UHeader");
                Button uBtnClose = (Button)uwin.FindName("UBtnClose");
                Button uBtnCancel = (Button)uwin.FindName("UBtnCancel");
                Button uBtnRemove = (Button)uwin.FindName("UBtnRemove");
                TextBlock uTxtAppLine = (TextBlock)uwin.FindName("UTxtAppLine");
                TextBlock uTxtDataLine = (TextBlock)uwin.FindName("UTxtDataLine");
                CheckBox uChkWipe = (CheckBox)uwin.FindName("UChkWipeData");
                TextBlock uTxtStatus = (TextBlock)uwin.FindName("UTxtStatus");
                TextBlock uTxtPct = (TextBlock)uwin.FindName("UTxtPercent");
                ProgressBar uProg = (ProgressBar)uwin.FindName("UProgress");

                uTxtAppLine.Text = string.Format("• Программа Avello ({0}): {1}", _installDir, FormatSizeMb(appBytes));
                uTxtDataLine.Text = string.Format("• Кэш WebView2, профили и сейф паролей: {0}", FormatSizeMb(dataBytes));

                uHeader.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs e)
                {
                    if (e.LeftButton == MouseButtonState.Pressed) uwin.DragMove();
                };
                uBtnClose.Click += delegate { uwin.Close(); };
                uBtnCancel.Click += delegate { uwin.Close(); };

                bool done = false;
                uBtnRemove.Click += delegate
                {
                    if (done)
                    {
                        uwin.Close();
                        return;
                    }
                    bool wipe = uChkWipe.IsChecked == true;
                    uBtnRemove.IsEnabled = false;
                    uBtnCancel.IsEnabled = false;
                    uChkWipe.IsEnabled = false;

                    Thread w = new Thread(delegate()
                    {
                        try
                        {
                            PerformUninstall(wipe, false, delegate(string msg, int pct)
                            {
                                uwin.Dispatcher.Invoke(delegate
                                {
                                    uTxtStatus.Text = msg;
                                    uProg.Value = pct;
                                    uTxtPct.Text = pct + "%";
                                });
                            });
                            done = true;
                            uwin.Dispatcher.Invoke(delegate
                            {
                                uBtnRemove.Content = "Готово — Закрыть";
                                uBtnRemove.IsEnabled = true;
                            });
                        }
                        catch (Exception ex)
                        {
                            uwin.Dispatcher.Invoke(delegate
                            {
                                MessageBox.Show(uwin, "Ошибка удаления: " + ex.Message, "Удаление Avello Browser", MessageBoxButton.OK, MessageBoxImage.Error);
                                uBtnRemove.IsEnabled = true;
                                uBtnCancel.IsEnabled = true;
                            });
                        }
                    });
                    w.IsBackground = true;
                    w.Start();
                };

                app.Run(uwin);
                return 0;
            }
            catch (Exception ex)
            {
                if (!isSilent)
                {
                    MessageBox.Show("Ошибка удаления: " + ex.Message, "Удаление Avello Browser", MessageBoxButton.OK, MessageBoxImage.Error);
                }
                return 1;
            }
        }

        private static void PerformInstall(bool installDeps, bool makeDesktop, bool makeStartMenu, bool launchAfter, bool isSilent)
        {
            string tempDir = Path.Combine(Path.GetTempPath(), "AvelloSetupCache");
            Directory.CreateDirectory(tempDir);

            // 1. Install WebView2 if missing
            if (!_state.WebView2Ok && installDeps)
            {
                if (!isSilent) SetBadge(_badgeWv, _txtWvBadge, "Установка...", "busy");
                string wvInstaller = Path.Combine(tempDir, "MicrosoftEdgeWebview2Setup.exe");
                DownloadFile(WebView2BootstrapperUrl, wvInstaller, "Скачивание WebView2 Runtime", 5, 20, isSilent);
                if (!isSilent) SetStatus("Установка Microsoft Edge WebView2 Runtime...", 26);
                RunProcessWait(wvInstaller, "/silent /install");
                string ver = GetWebView2Version();
                _state.WebView2Ok = !string.IsNullOrEmpty(ver);
                if (!isSilent)
                {
                    OnUi(delegate
                    {
                        _txtWvDetail.Text = _state.WebView2Ok ? "Установлен Microsoft Edge WebView2 v" + ver : "Установка WebView2 завершена";
                    });
                    SetBadge(_badgeWv, _txtWvBadge, _state.WebView2Ok ? "Установлен" : "Внимание", _state.WebView2Ok ? "ok" : "warn");
                }
            }

            // 2. Install VC++ 2015-2022 x64 if missing
            if (!_state.VcRedistOk && installDeps)
            {
                if (!isSilent) SetBadge(_badgeVc, _txtVcBadge, "Установка...", "busy");
                string vcInstaller = Path.Combine(tempDir, "vc_redist.x64.exe");
                DownloadFile(VcRedistX64Url, vcInstaller, "Скачивание Visual C++ 2015–2022 x64", 28, 16, isSilent);
                if (!isSilent) SetStatus("Установка Visual C++ Redistributable (x64)...", 46);
                RunProcessWait(vcInstaller, "/install /quiet /norestart");
                string vc = GetVcRedistVersion();
                _state.VcRedistOk = !string.IsNullOrEmpty(vc);
                if (!isSilent)
                {
                    OnUi(delegate
                    {
                        _txtVcDetail.Text = _state.VcRedistOk ? "Установлен Visual C++ x64 (" + vc + ")" : "Установка Visual C++ завершена";
                    });
                    SetBadge(_badgeVc, _txtVcBadge, "Установлен", "ok");
                }
            }

            // 3. Acquire Avello package (local ZIP or Cloud ZIP from GitHub Releases)
            if (!isSilent) SetStatus("Получение пакета Avello Browser...", 50);
            string zipPath = null;
            string releaseVersion = "0.3.0";

            if (!string.IsNullOrEmpty(_cliPackagePath) && File.Exists(_cliPackagePath))
            {
                zipPath = _cliPackagePath;
                releaseVersion = ExtractVersionFromFilename(zipPath, "0.3.0");
            }
            else if (!string.IsNullOrEmpty(_state.LocalPackageZip) && File.Exists(_state.LocalPackageZip))
            {
                zipPath = _state.LocalPackageZip;
                releaseVersion = ExtractVersionFromFilename(zipPath, "0.3.0");
                string localSums = Path.Combine(Path.GetDirectoryName(zipPath), "SHA256SUMS.txt");
                if (File.Exists(localSums))
                {
                    if (!VerifySha256FromManifest(zipPath, File.ReadAllText(localSums, Encoding.UTF8)))
                        throw new Exception("Локальный архив не прошёл проверку целостности SHA-256.");
                }
            }
            else
            {
                if (!isSilent) SetStatus("Поиск последнего релиза на GitHub (" + RepoSlug + ")...", 52);
                ReleaseAssetInfo rel = _state.CloudRelease ?? FetchLatestGitHubRelease();
                if (rel == null || (string.IsNullOrEmpty(rel.ZipUrl) && string.IsNullOrEmpty(rel.LegacySetupUrl)))
                    throw new Exception("На GitHub (" + RepoSlug + ") не найден релизный пакет Avello.");

                releaseVersion = string.IsNullOrEmpty(rel.Version) ? "0.3.0" : rel.Version;
                if (!string.IsNullOrEmpty(rel.ZipUrl))
                {
                    string dlZip = Path.Combine(tempDir, rel.ZipName);
                    DownloadFile(rel.ZipUrl, dlZip, "Облачная загрузка Avello " + rel.TagName, 55, 28, isSilent);
                    if (!string.IsNullOrEmpty(rel.SumsUrl))
                    {
                        if (!isSilent) SetStatus("Проверка целостности SHA-256...", 84);
                        string manifest = DownloadString(rel.SumsUrl);
                        if (!VerifySha256FromManifest(dlZip, manifest))
                            throw new Exception("Контрольная сумма SHA-256 загруженного архива не совпала.");
                    }
                    zipPath = dlZip;
                }
                else
                {
                    // Legacy fallback ONLY for *-x64-setup.exe, strictly rejecting self/AvelloSetup.exe
                    string selfPath = Path.GetFullPath(Assembly.GetEntryAssembly().Location);
                    if (string.Equals(rel.LegacySetupName, "AvelloSetup.exe", StringComparison.OrdinalIgnoreCase))
                        throw new Exception("В релизе отсутствует архив Avello_*_x64.zip.");
                    string dlExe = Path.Combine(tempDir, rel.LegacySetupName);
                    if (string.Equals(Path.GetFullPath(dlExe), selfPath, StringComparison.OrdinalIgnoreCase))
                        throw new Exception("Некорректный путь установщика.");
                    DownloadFile(rel.LegacySetupUrl, dlExe, "Облачная загрузка Avello " + rel.TagName, 55, 28, isSilent);
                    if (!string.IsNullOrEmpty(rel.SumsUrl))
                    {
                        string manifest = DownloadString(rel.SumsUrl);
                        if (!VerifySha256FromManifest(dlExe, manifest))
                            throw new Exception("Контрольная сумма SHA-256 не совпала.");
                    }
                    int rc = RunProcessWait(dlExe, "/S");
                    if (rc != 0) throw new Exception("Установщик завершился с кодом " + rc + ".");
                    FinalizeInstallAndLaunch(FindInstalledAvelloExe(_installDir), releaseVersion, makeDesktop, makeStartMenu, launchAfter, isSilent);
                    return;
                }
            }

            // 4. Close running Avello processes before extracting files
            StopRunningAvelloProcesses(isSilent);

            // 5. Extract archive safely into _installDir
            if (!isSilent) SetStatus("Распаковка файлов Avello в " + _installDir + "...", 88);
            Directory.CreateDirectory(_installDir);
            string normalizedRoot = Path.GetFullPath(_installDir).TrimEnd('\\') + "\\";

            using (ZipArchive archive = ZipFile.OpenRead(zipPath))
            {
                foreach (ZipArchiveEntry entry in archive.Entries)
                {
                    if (string.IsNullOrEmpty(entry.Name)) continue;
                    string destPath = Path.GetFullPath(Path.Combine(_installDir, entry.FullName));
                    if (!destPath.StartsWith(normalizedRoot, StringComparison.OrdinalIgnoreCase))
                        throw new Exception("Обнаружен некорректный путь в архиве: " + entry.FullName);

                    string entryDir = Path.GetDirectoryName(destPath);
                    if (!string.IsNullOrEmpty(entryDir)) Directory.CreateDirectory(entryDir);
                    entry.ExtractToFile(destPath, true);
                }
            }

            string installedExe = FindInstalledAvelloExe(_installDir);
            if (string.IsNullOrEmpty(installedExe) || !File.Exists(installedExe))
                throw new Exception("Не удалось найти Avello.exe после распаковки.");

            // Copy self as Uninstall.exe inside install folder
            string selfExe = Path.GetFullPath(Assembly.GetEntryAssembly().Location);
            string uninstExe = Path.GetFullPath(Path.Combine(_installDir, "Uninstall.exe"));
            if (!string.Equals(selfExe, uninstExe, StringComparison.OrdinalIgnoreCase))
            {
                try { File.Copy(selfExe, uninstExe, true); } catch { }
            }

            RegisterUninstallEntry(_installDir, installedExe, uninstExe, releaseVersion);
            FinalizeInstallAndLaunch(installedExe, releaseVersion, makeDesktop, makeStartMenu, launchAfter, isSilent);
        }

        private static void FinalizeInstallAndLaunch(string installedExe, string releaseVersion, bool makeDesktop, bool makeStartMenu, bool launchAfter, bool isSilent)
        {
            if (!string.IsNullOrEmpty(installedExe) && File.Exists(installedExe))
            {
                if (!isSilent) SetStatus("Настройка ярлыков и интеграции с Windows...", 95);
                string deskLnk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Avello.lnk");
                if (makeDesktop)
                    CreateShortcut(deskLnk, installedExe, "Avello — быстрый VisionOS-браузер", null);
                else if (!isSilent)
                    TryDeleteFile(deskLnk);

                string smDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Avello");
                string smLnk = Path.Combine(smDir, "Avello.lnk");
                string smUninstLnk = Path.Combine(smDir, "Удалить Avello.lnk");
                string uninstTarget = Path.Combine(_installDir, "Uninstall.exe");
                if (makeStartMenu)
                {
                    CreateShortcut(smLnk, installedExe, "Avello — быстрый VisionOS-браузер", null);
                    if (File.Exists(uninstTarget))
                        CreateShortcut(smUninstLnk, uninstTarget, "Полное удаление Avello Browser", "--uninstall");
                }
                else if (!isSilent)
                {
                    TryDeleteFile(smLnk);
                    TryDeleteFile(smUninstLnk);
                }
            }

            if (!isSilent) SetStatus("Avello Browser v" + releaseVersion + " успешно установлен!", 100);

            if (launchAfter && !string.IsNullOrEmpty(installedExe) && File.Exists(installedExe))
            {
                Process.Start(new ProcessStartInfo(installedExe) { UseShellExecute = true });
            }
        }

        private static void StopRunningAvelloProcesses(bool autoClose)
        {
            string[] names = new string[] { "Avello", "browser-app" };
            List<Process> active = new List<Process>();
            foreach (string n in names)
            {
                foreach (Process p in Process.GetProcessesByName(n))
                {
                    active.Add(p);
                }
            }
            if (active.Count == 0) return;

            if (!autoClose && _window != null)
            {
                bool userApproved = false;
                OnUi(delegate
                {
                    MessageBoxResult r = MessageBox.Show(
                        _window,
                        "Avello Browser сейчас запущен. Закрыть открытые окна браузера для установки?",
                        "Закрыть Avello",
                        MessageBoxButton.YesNo,
                        MessageBoxImage.Question);
                    userApproved = (r == MessageBoxResult.Yes);
                });
                if (!userApproved)
                {
                    foreach (Process p in active) p.Dispose();
                    throw new Exception("Установка отменена: закройте окно Avello и повторите попытку.");
                }
            }

            // Wait briefly in silent mode for app_for_exit.exit(0)
            DateTime deadline = DateTime.UtcNow.AddSeconds(autoClose ? 4 : 2);
            foreach (Process p in active)
            {
                try { p.CloseMainWindow(); } catch { }
            }
            while (DateTime.UtcNow < deadline)
            {
                bool anyAlive = false;
                foreach (Process p in active)
                {
                    try { if (!p.HasExited) anyAlive = true; } catch { }
                }
                if (!anyAlive) break;
                Thread.Sleep(250);
            }
            foreach (Process p in active)
            {
                try
                {
                    if (!p.HasExited)
                    {
                        p.Kill();
                        p.WaitForExit(3000);
                    }
                }
                catch { }
                p.Dispose();
            }

            // Terminate child WebView2 processes holding locks on Avello data/cache dirs
            try
            {
                using (ManagementObjectSearcher wvSearch = new ManagementObjectSearcher(
                    "SELECT ProcessId, CommandLine FROM Win32_Process WHERE Name='msedgewebview2.exe'"))
                {
                    foreach (ManagementObject obj in wvSearch.Get())
                    {
                        string cmdLine = Convert.ToString(obj["CommandLine"] ?? "").ToLowerInvariant();
                        if (cmdLine.Contains(@"\avello\")
                            || cmdLine.Contains(@"\dev.browser.browser\")
                            || cmdLine.Contains(Path.GetFullPath(_installDir).ToLowerInvariant()))
                        {
                            try
                            {
                                int pid = Convert.ToInt32(obj["ProcessId"]);
                                using (Process wvProc = Process.GetProcessById(pid))
                                {
                                    wvProc.Kill();
                                    wvProc.WaitForExit(2000);
                                }
                            }
                            catch { }
                        }
                    }
                }
            }
            catch { }
        }

        private static void RegisterUninstallEntry(string installDir, string exePath, string uninstallExe, string version)
        {
            try
            {
                long bytes = 0;
                foreach (string f in Directory.GetFiles(installDir, "*", SearchOption.TopDirectoryOnly))
                {
                    try { bytes += new FileInfo(f).Length; } catch { }
                }
                int sizeKb = Math.Max(1024, (int)(bytes / 1024));

                using (RegistryKey key = Registry.CurrentUser.CreateSubKey(UninstallRegPath))
                {
                    if (key == null) return;
                    key.SetValue("DisplayName", "Avello");
                    key.SetValue("DisplayVersion", version);
                    key.SetValue("Publisher", "Avello");
                    key.SetValue("DisplayIcon", exePath + ",0");
                    key.SetValue("InstallLocation", installDir);
                    key.SetValue("UninstallString", "\"" + uninstallExe + "\" --uninstall");
                    key.SetValue("QuietUninstallString", "\"" + uninstallExe + "\" --uninstall --silent");
                    key.SetValue("URLInfoAbout", "https://github.com/" + RepoSlug);
                    key.SetValue("EstimatedSize", sizeKb, RegistryValueKind.DWord);
                    key.SetValue("NoModify", 1, RegistryValueKind.DWord);
                    key.SetValue("NoRepair", 1, RegistryValueKind.DWord);
                }
            }
            catch { }
        }

        private static void DetectWindowsVersion()
        {
            int rtlMajor = 0;
            int rtlBuild = 0;
            try
            {
                OsVersionInfoExW osv = new OsVersionInfoExW();
                osv.dwOSVersionInfoSize = Marshal.SizeOf(typeof(OsVersionInfoExW));
                if (RtlGetVersion(ref osv) == 0)
                {
                    rtlMajor = osv.dwMajorVersion;
                    rtlBuild = osv.dwBuildNumber;
                }
            }
            catch { }

            int regBuild = 0;
            string displayVer = "";
            try
            {
                using (RegistryKey key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion"))
                {
                    if (key != null)
                    {
                        int b;
                        if (int.TryParse(Convert.ToString(key.GetValue("CurrentBuildNumber") ?? "0"), out b))
                            regBuild = b;
                        displayVer = Convert.ToString(key.GetValue("DisplayVersion") ?? key.GetValue("ReleaseId") ?? "").Trim();
                    }
                }
            }
            catch { }

            int build = Math.Max(rtlBuild, regBuild);
            if (build == 0) build = Environment.OSVersion.Version.Build;

            int major = Math.Max(rtlMajor, Environment.OSVersion.Version.Major);
            if (build >= 10240 && major < 10) major = 10;

            bool is64 = Environment.Is64BitOperatingSystem;
            _state.OsMajor = major;
            _state.OsBuild = build;
            _state.OsOk = is64 && (major >= 10 || build >= 10240);

            string baseName = build >= 22000 ? "Windows 11" : (major >= 10 || build >= 10240 ? "Windows 10" : "Windows");
            _state.OsDisplayName = string.IsNullOrEmpty(displayVer) ? baseName : (baseName + " " + displayVer);
        }

        private static void InspectLocalDrivers()
        {
            _state.DriversOk = true;
            _state.DriversWarn = false;
            List<string> notes = new List<string>();
            bool hasDx11 = File.Exists(Path.Combine(Environment.SystemDirectory, "d3d11.dll"))
                        && File.Exists(Path.Combine(Environment.SystemDirectory, "dxgi.dll"));

            try
            {
                ManagementObjectSearcher gpuSearcher = new ManagementObjectSearcher("SELECT Name, DriverVersion, ConfigManagerErrorCode FROM Win32_VideoController");
                bool foundRealGpu = false;
                string gpuName = "";
                string gpuVer = "";
                int gpuErrorCode = 0;

                foreach (ManagementObject obj in gpuSearcher.Get())
                {
                    string name = Convert.ToString(obj["Name"] ?? "").Trim();
                    if (string.IsNullOrEmpty(name)) continue;
                    string ver = Convert.ToString(obj["DriverVersion"] ?? "").Trim();
                    int errCode = obj["ConfigManagerErrorCode"] != null ? Convert.ToInt32(obj["ConfigManagerErrorCode"]) : 0;

                    bool isBasic = name.IndexOf("Microsoft Basic", StringComparison.OrdinalIgnoreCase) >= 0
                                || name.IndexOf("Базовый видеоадаптер", StringComparison.OrdinalIgnoreCase) >= 0;

                    if (!isBasic)
                    {
                        foundRealGpu = true;
                        gpuName = name;
                        gpuVer = ver;
                        gpuErrorCode = errCode;
                        break;
                    }
                    else if (string.IsNullOrEmpty(gpuName))
                    {
                        gpuName = name;
                        gpuVer = ver;
                        gpuErrorCode = errCode;
                    }
                }

                if (!foundRealGpu)
                {
                    _state.DriversWarn = true;
                    notes.Add((string.IsNullOrEmpty(gpuName) ? "Нет GPU драйвера" : gpuName) + " (рекомендуется драйвер GPU)");
                }
                else if (gpuErrorCode != 0)
                {
                    _state.DriversWarn = true;
                    notes.Add(gpuName + " (код устройства " + gpuErrorCode + ")");
                }
                else
                {
                    notes.Add(string.IsNullOrEmpty(gpuVer) ? gpuName : string.Format("{0} (v{1})", gpuName, gpuVer));
                }

                ManagementObjectSearcher audioSearcher = new ManagementObjectSearcher("SELECT Name, ConfigManagerErrorCode FROM Win32_SoundDevice");
                int audioBroken = 0;
                int audioOk = 0;
                foreach (ManagementObject obj in audioSearcher.Get())
                {
                    int errCode = obj["ConfigManagerErrorCode"] != null ? Convert.ToInt32(obj["ConfigManagerErrorCode"]) : 0;
                    if (errCode == 0) audioOk++; else audioBroken++;
                }
                if (audioBroken > 0 && audioOk == 0)
                {
                    _state.DriversWarn = true;
                    notes.Add("проблема аудиодрайвера");
                }
            }
            catch
            {
                notes.Add("GPU адаптер");
            }

            if (!hasDx11)
            {
                _state.DriversOk = false;
                notes.Add("отсутствует DirectX 11 (d3d11.dll)");
            }
            else
            {
                notes.Add("DirectX 11 / DXGI OK");
            }

            _state.GpuSummary = notes.Count > 0 ? notes[0] : "Display Adapter";
            _state.DriverDetail = string.Join(" • ", notes.ToArray());
        }

        private static bool IsBasicDisplayDriverPresent()
        {
            try
            {
                ManagementObjectSearcher s = new ManagementObjectSearcher("SELECT Name FROM Win32_VideoController");
                bool anyNonBasic = false;
                foreach (ManagementObject obj in s.Get())
                {
                    string name = Convert.ToString(obj["Name"] ?? "");
                    if (!string.IsNullOrEmpty(name)
                        && name.IndexOf("Microsoft Basic", StringComparison.OrdinalIgnoreCase) < 0
                        && name.IndexOf("Базовый видеоадаптер", StringComparison.OrdinalIgnoreCase) < 0)
                    {
                        anyNonBasic = true;
                    }
                }
                return !anyNonBasic;
            }
            catch
            {
                return false;
            }
        }

        private static void OpenDriverUpdateTools()
        {
            try
            {
                Process.Start(new ProcessStartInfo("ms-settings:windowsupdate") { UseShellExecute = true });
            }
            catch
            {
                try { Process.Start(new ProcessStartInfo("devmgmt.msc") { UseShellExecute = true }); } catch { }
            }
        }

        private static string GetWebView2Version()
        {
            string guid = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
            RegistryKey[] roots = new RegistryKey[] { Registry.LocalMachine, Registry.CurrentUser };
            string[] subKeys = new string[]
            {
                @"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\" + guid,
                @"SOFTWARE\Microsoft\EdgeUpdate\Clients\" + guid
            };

            foreach (RegistryKey root in roots)
            {
                foreach (string sub in subKeys)
                {
                    try
                    {
                        using (RegistryKey k = root.OpenSubKey(sub))
                        {
                            if (k != null)
                            {
                                string pv = Convert.ToString(k.GetValue("pv") ?? "");
                                if (!string.IsNullOrEmpty(pv) && pv != "0.0.0.0") return pv;
                            }
                        }
                    }
                    catch { }
                }
            }
            return null;
        }

        private static string GetVcRedistVersion()
        {
            try
            {
                using (RegistryKey k = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64"))
                {
                    if (k != null)
                    {
                        object inst = k.GetValue("Installed");
                        if (inst != null && Convert.ToInt32(inst) == 1)
                        {
                            return string.Format("v{0}.{1}.{2}",
                                Convert.ToInt32(k.GetValue("Major") ?? 14),
                                Convert.ToInt32(k.GetValue("Minor") ?? 0),
                                Convert.ToInt32(k.GetValue("Bld") ?? 0));
                        }
                    }
                }
            }
            catch { }
            return null;
        }

        private static double GetFreeDiskGb(string targetPath)
        {
            try
            {
                string root = Path.GetPathRoot(string.IsNullOrEmpty(targetPath)
                    ? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)
                    : targetPath);
                if (string.IsNullOrEmpty(root))
                    root = Path.GetPathRoot(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData));
                DriveInfo drive = new DriveInfo(root);
                return drive.AvailableFreeSpace / (1024.0 * 1024.0 * 1024.0);
            }
            catch
            {
                return 10.0;
            }
        }

        private static string FindLocalPackageZip()
        {
            try
            {
                if (!string.IsNullOrEmpty(_cliPackagePath) && File.Exists(_cliPackagePath))
                    return _cliPackagePath;

                string dir = AppDomain.CurrentDomain.BaseDirectory;
                string[] files = Directory.GetFiles(dir, "Avello_*_x64.zip");
                if (files.Length > 0)
                {
                    Array.Sort(files, delegate(string a, string b)
                    {
                        return File.GetLastWriteTimeUtc(b).CompareTo(File.GetLastWriteTimeUtc(a));
                    });
                    return files[0];
                }
            }
            catch { }
            return null;
        }

        private static string FindInstalledAvelloExe(string preferredDir)
        {
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            List<string> candidates = new List<string>();
            if (!string.IsNullOrEmpty(preferredDir))
            {
                candidates.Add(Path.Combine(preferredDir, "Avello.exe"));
                candidates.Add(Path.Combine(preferredDir, "browser-app.exe"));
            }
            candidates.Add(Path.Combine(localApp, "Avello", "Avello.exe"));
            candidates.Add(Path.Combine(localApp, "Avello", "browser-app.exe"));
            candidates.Add(Path.Combine(localApp, "Programs", "Avello", "Avello.exe"));

            foreach (string c in candidates)
            {
                if (File.Exists(c)) return c;
            }
            return null;
        }

        private static ReleaseAssetInfo FetchLatestGitHubRelease()
        {
            string url = string.Format("https://api.github.com/repos/{0}/releases/latest", RepoSlug);
            string raw = DownloadString(url);
            JavaScriptSerializer serializer = new JavaScriptSerializer();
            Dictionary<string, object> obj = serializer.DeserializeObject(raw) as Dictionary<string, object>;
            if (obj == null) return null;

            ReleaseAssetInfo info = new ReleaseAssetInfo();
            info.TagName = obj.ContainsKey("tag_name") ? Convert.ToString(obj["tag_name"]) : "";
            info.Version = info.TagName.TrimStart('v', 'V');
            object[] assets = obj.ContainsKey("assets") ? obj["assets"] as object[] : null;
            if (assets == null) return info;

            foreach (object item in assets)
            {
                Dictionary<string, object> asset = item as Dictionary<string, object>;
                if (asset == null) continue;
                string name = Convert.ToString(asset["name"] ?? "");
                string dl = Convert.ToString(asset["browser_download_url"] ?? "");
                long size = asset.ContainsKey("size") ? Convert.ToInt64(asset["size"]) : 0;

                if (Regex.IsMatch(name, @"^Avello_[a-zA-Z0-9._-]+_x64\.zip$", RegexOptions.IgnoreCase))
                {
                    info.ZipName = name;
                    info.ZipUrl = dl;
                    info.ZipSize = size;
                }
                else if (Regex.IsMatch(name, @"^Avello_[a-zA-Z0-9._-]+_x64-setup\.exe$", RegexOptions.IgnoreCase))
                {
                    info.LegacySetupName = name;
                    info.LegacySetupUrl = dl;
                    info.LegacySetupSize = size;
                }
                else if (name == "SHA256SUMS.txt")
                {
                    info.SumsUrl = dl;
                }
            }
            return info;
        }

        private static string ExtractVersionFromFilename(string path, string fallback)
        {
            Match m = Regex.Match(Path.GetFileName(path), @"Avello_([0-9]+\.[0-9]+\.[0-9]+(?:[-.][a-zA-Z0-9.-]+)?)_x64", RegexOptions.IgnoreCase);
            return m.Success ? m.Groups[1].Value : fallback;
        }

        private static string DownloadString(string url)
        {
            HttpWebRequest req = (HttpWebRequest)WebRequest.Create(url);
            req.UserAgent = UserAgentHeader;
            req.Accept = "application/vnd.github+json";
            req.Timeout = 20000;
            using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
            using (Stream stream = resp.GetResponseStream())
            using (StreamReader reader = new StreamReader(stream, Encoding.UTF8))
            {
                return reader.ReadToEnd();
            }
        }

        private static void DownloadFile(string url, string outFile, string label, int basePct, int spanPct, bool isSilent)
        {
            if (!isSilent) SetStatus(label + "...", basePct);
            HttpWebRequest req = (HttpWebRequest)WebRequest.Create(url);
            req.UserAgent = UserAgentHeader;
            req.Timeout = 30000;
            req.AllowAutoRedirect = true;

            using (HttpWebResponse resp = (HttpWebResponse)req.GetResponse())
            using (Stream inStream = resp.GetResponseStream())
            using (FileStream outStream = File.Create(outFile))
            {
                long total = resp.ContentLength;
                byte[] buffer = new byte[65536];
                long downloaded = 0;
                int lastTick = Environment.TickCount;
                int read;
                while ((read = inStream.Read(buffer, 0, buffer.Length)) > 0)
                {
                    outStream.Write(buffer, 0, read);
                    downloaded += read;
                    if (isSilent) continue;

                    int now = Environment.TickCount;
                    if (now - lastTick >= 80)
                    {
                        lastTick = now;
                        double mbDone = downloaded / (1024.0 * 1024.0);
                        if (total > 0)
                        {
                            double frac = Math.Min(1.0, (double)downloaded / (double)total);
                            int pct = (int)(basePct + spanPct * frac);
                            double mbAll = total / (1024.0 * 1024.0);
                            SetStatus(string.Format("{0} ({1:0.0} / {2:0.0} МБ)...", label, mbDone, mbAll), pct);
                        }
                        else
                        {
                            SetStatus(string.Format("{0} ({1:0.0} МБ)...", label, mbDone), basePct + (spanPct / 2));
                        }
                    }
                }
            }
        }

        private static bool VerifySha256FromManifest(string filePath, string manifest)
        {
            string leaf = Regex.Escape(Path.GetFileName(filePath));
            MatchCollection matches = Regex.Matches(
                manifest,
                @"(?m)^([a-fA-F0-9]{64})[ \t]+\*?" + leaf + @"[ \t]*\r?$"
            );
            if (matches.Count != 1) return false;
            string expected = matches[0].Groups[1].Value.ToLowerInvariant();
            using (SHA256 sha = SHA256.Create())
            using (FileStream fs = File.OpenRead(filePath))
            {
                byte[] hash = sha.ComputeHash(fs);
                StringBuilder sb = new StringBuilder(64);
                foreach (byte b in hash) sb.Append(b.ToString("x2"));
                return sb.ToString() == expected;
            }
        }

        private static int RunProcessWait(string filePath, string args)
        {
            ProcessStartInfo psi = new ProcessStartInfo(filePath, args);
            psi.UseShellExecute = true;
            using (Process p = Process.Start(psi))
            {
                p.WaitForExit();
                return p.ExitCode;
            }
        }

        private static void CreateShortcut(string shortcutPath, string targetPath, string description, string arguments)
        {
            string dir = Path.GetDirectoryName(shortcutPath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
                Directory.CreateDirectory(dir);

            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null) return;
            object shell = Activator.CreateInstance(shellType);
            try
            {
                object lnk = shellType.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { shortcutPath });
                Type lnkType = lnk.GetType();
                lnkType.InvokeMember("TargetPath", BindingFlags.SetProperty, null, lnk, new object[] { targetPath });
                if (!string.IsNullOrEmpty(arguments))
                    lnkType.InvokeMember("Arguments", BindingFlags.SetProperty, null, lnk, new object[] { arguments });
                lnkType.InvokeMember("WorkingDirectory", BindingFlags.SetProperty, null, lnk, new object[] { Path.GetDirectoryName(targetPath) });
                lnkType.InvokeMember("IconLocation", BindingFlags.SetProperty, null, lnk, new object[] { targetPath + ",0" });
                lnkType.InvokeMember("Description", BindingFlags.SetProperty, null, lnk, new object[] { description });
                lnkType.InvokeMember("Save", BindingFlags.InvokeMethod, null, lnk, null);
                Marshal.FinalReleaseComObject(lnk);
            }
            finally
            {
                Marshal.FinalReleaseComObject(shell);
            }
        }

        private static void TryDeleteFile(string path)
        {
            try { if (File.Exists(path)) { File.SetAttributes(path, FileAttributes.Normal); File.Delete(path); } } catch { }
        }

        private static void TryDeleteDirectory(string path)
        {
            try { if (Directory.Exists(path)) Directory.Delete(path, true); } catch { }
        }

        private static void ScheduleSelfCleanup(List<string> cleanupDirs)
        {
            try
            {
                if (cleanupDirs == null || cleanupDirs.Count == 0) return;
                StringBuilder cmds = new StringBuilder();
                cmds.Append("/c ping 127.0.0.1 -n 3 > nul");
                foreach (string d in cleanupDirs)
                {
                    if (string.IsNullOrWhiteSpace(d)) continue;
                    cmds.Append(" & if exist \"");
                    cmds.Append(d.Replace("\"", ""));
                    cmds.Append("\" rmdir /s /q \"");
                    cmds.Append(d.Replace("\"", ""));
                    cmds.Append("\"");
                }
                ProcessStartInfo psi = new ProcessStartInfo("cmd.exe", cmds.ToString());
                psi.WorkingDirectory = Path.GetTempPath();
                psi.WindowStyle = ProcessWindowStyle.Hidden;
                psi.CreateNoWindow = true;
                psi.UseShellExecute = false;
                Process.Start(psi);
            }
            catch { }
        }

        private static void WriteLog(string msg)
        {
            try
            {
                File.AppendAllText(
                    Path.Combine(Path.GetTempPath(), "AvelloSetup.log"),
                    DateTime.UtcNow.ToString("o") + " " + msg + Environment.NewLine,
                    Encoding.UTF8);
            }
            catch { }
        }
    }
}
