// Avello Browser — Lightweight Cloud Setup & Dependency/Driver Wizard
// Compiled to standalone Windows x64 executable (AvelloSetup.exe) with .NET Framework 4.x (C# 5).
// Checks OS, local GPU/Display/DirectX/Audio/Network drivers, WebView2 Runtime, VC++ 2015-2022 x64,
// installs missing runtimes, cloud-downloads Avello from GitHub Releases (with SHA-256 verification),
// and runs installation cleanly without any .bat or console window.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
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

[assembly: AssemblyTitle("Avello Browser Online Setup")]
[assembly: AssemblyDescription("Lightweight Cloud Installer & Driver/Dependency Wizard for Avello Browser")]
[assembly: AssemblyProduct("Avello Browser")]
[assembly: AssemblyCompany("Avello")]
[assembly: AssemblyCopyright("Copyright (c) 2026 Avello")]
[assembly: AssemblyVersion("0.2.0.0")]
[assembly: AssemblyFileVersion("0.2.0.0")]

namespace AvelloSetup
{
    internal class CheckState
    {
        public bool OsOk;
        public bool DriversOk;
        public bool DriversWarn;
        public bool WebView2Ok;
        public bool VcRedistOk;
        public bool NetOk;
        public bool DiskOk;
        public string GpuSummary = "";
        public string DriverDetail = "";
    }

    internal class ReleaseAssetInfo
    {
        public string TagName = "";
        public string SetupUrl = "";
        public string SetupName = "";
        public string SumsUrl = "";
        public long SetupSize = 0;
    }

    public static class Program
    {
        private const string RepoSlug = "iDominiqe/Avello";
        private const string WebView2BootstrapperUrl = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
        private const string VcRedistX64Url = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
        private const string UserAgentHeader = "Avello-Online-Setup/0.2.0";

        private static Window _window;
        private static Button _btnRecheck;
        private static Button _btnDrivers;
        private static Button _btnInstall;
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
        private static bool _installDone = false;
        private static bool _isBusy = false;

        [STAThread]
        public static void Main()
        {
            ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12 | (SecurityProtocolType)3072;

            // Use software rendering for the wizard if display driver is missing or basic
            if (IsBasicDisplayDriverPresent())
            {
                RenderOptions.ProcessRenderMode = RenderMode.SoftwareOnly;
            }

            Application app = new Application();
            _window = BuildWindow();
            _window.ContentRendered += delegate { RunChecksAsync(); };
            app.Run(_window);
        }

        private static Window BuildWindow()
        {
            string xaml =
@"<Window xmlns='http://schemas.microsoft.com/winfx/2006/xaml/presentation'
        xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'
        Title='Установка Avello Browser'
        Width='670' Height='665'
        WindowStartupLocation='CenterScreen'
        WindowStyle='None'
        AllowsTransparency='True'
        Background='Transparent'
        ResizeMode='NoResize'
        FontFamily='Segoe UI'>
    <Window.Resources>
        <Style x:Key='PillButton' TargetType='Button'>
            <Setter Property='Foreground' Value='#F8FAFC'/>
            <Setter Property='FontSize' Value='13'/>
            <Setter Property='FontWeight' Value='SemiBold'/>
            <Setter Property='Cursor' Value='Hand'/>
            <Setter Property='Padding' Value='18,10'/>
            <Setter Property='BorderThickness' Value='0'/>
            <Setter Property='Template'>
                <Setter.Value>
                    <ControlTemplate TargetType='Button'>
                        <Border x:Name='Bd' CornerRadius='12' Padding='{TemplateBinding Padding}'
                                Background='{TemplateBinding Background}'
                                BorderBrush='{TemplateBinding BorderBrush}'
                                BorderThickness='{TemplateBinding BorderThickness}'>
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
        <Style x:Key='GlassCheck' TargetType='CheckBox'>
            <Setter Property='Foreground' Value='#CBD5E1'/>
            <Setter Property='FontSize' Value='12.5'/>
            <Setter Property='Margin' Value='0,4,0,4'/>
            <Setter Property='Cursor' Value='Hand'/>
        </Style>
    </Window.Resources>

    <Border CornerRadius='22' Margin='14' Background='#F50B0F1A' BorderThickness='1.2'>
        <Border.BorderBrush>
            <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                <GradientStop Color='#88A855F7' Offset='0'/>
                <GradientStop Color='#44334155' Offset='0.5'/>
                <GradientStop Color='#8806B6D4' Offset='1'/>
            </LinearGradientBrush>
        </Border.BorderBrush>
        <Border.Effect>
            <DropShadowEffect BlurRadius='26' ShadowDepth='6' Opacity='0.6' Color='#000000'/>
        </Border.Effect>

        <Grid>
            <Grid.RowDefinitions>
                <RowDefinition Height='Auto'/>
                <RowDefinition Height='*'/>
                <RowDefinition Height='Auto'/>
            </Grid.RowDefinitions>

            <Border x:Name='HeaderDrag' Grid.Row='0' Padding='24,20,20,14' CornerRadius='22,22,0,0'>
                <Border.Background>
                    <LinearGradientBrush StartPoint='0,0' EndPoint='1,0'>
                        <GradientStop Color='#24A855F7' Offset='0'/>
                        <GradientStop Color='#1406B6D4' Offset='1'/>
                    </LinearGradientBrush>
                </Border.Background>
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width='Auto'/>
                        <ColumnDefinition Width='*'/>
                        <ColumnDefinition Width='Auto'/>
                    </Grid.ColumnDefinitions>

                    <Border Width='52' Height='52' CornerRadius='15' Background='#090D16' BorderBrush='#33FFFFFF' BorderThickness='1' Margin='0,0,16,0'>
                        <Viewbox Width='40' Height='40'>
                            <Canvas Width='256' Height='256'>
                                <Path Data='M128,42 A86,86 0 1 1 56,176' StrokeThickness='24' StrokeStartLineCap='Round' StrokeEndLineCap='Round'>
                                    <Path.Stroke>
                                        <LinearGradientBrush StartPoint='0,0' EndPoint='1,1'>
                                            <GradientStop Color='#A855F7' Offset='0'/>
                                            <GradientStop Color='#06B6D4' Offset='1'/>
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
                            <TextBlock Text='Avello Browser' Foreground='#F8FAFC' FontSize='20' FontWeight='Bold'/>
                            <Border CornerRadius='8' Background='#28A855F7' BorderBrush='#55A855F7' BorderThickness='1' Padding='8,2' Margin='10,2,0,2' VerticalAlignment='Center'>
                                <TextBlock Text='Cloud Setup' Foreground='#E9D5FF' FontSize='11' FontWeight='SemiBold'/>
                            </Border>
                        </StackPanel>
                        <TextBlock Text='Проверка драйверов, установка зависимостей и облачная загрузка с GitHub'
                                   Foreground='#94A3B8' FontSize='12' Margin='0,4,0,0'/>
                    </StackPanel>

                    <StackPanel Grid.Column='2' Orientation='Horizontal' VerticalAlignment='Top'>
                        <Button x:Name='BtnMinimize' Content='—' Width='32' Height='28' Background='#16FFFFFF' Foreground='#CBD5E1'
                                BorderThickness='0' Cursor='Hand' Margin='0,0,6,0' FontSize='12'/>
                        <Button x:Name='BtnClose' Content='✕' Width='32' Height='28' Background='#16FFFFFF' Foreground='#CBD5E1'
                                BorderThickness='0' Cursor='Hand' FontSize='12'/>
                    </StackPanel>
                </Grid>
            </Border>

            <StackPanel Grid.Row='1' Margin='24,12,24,10'>
                <TextBlock Text='СИСТЕМА, ЛОКАЛЬНЫЕ ДРАЙВЕРЫ И ЗАВИСИМОСТИ' Foreground='#94A3B8' FontSize='11' FontWeight='Bold' Margin='2,0,0,8'/>

                <Border CornerRadius='14' Background='#10FFFFFF' BorderBrush='#1FFFFFFF' BorderThickness='1' Padding='14,8'>
                    <StackPanel>
                        <Grid Margin='0,5'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text='Windows 10 / 11 (64-bit)' Foreground='#F1F5F9' FontSize='13' FontWeight='SemiBold'/>
                                <TextBlock x:Name='TxtOsDetail' Text='Проверка ОС...' Foreground='#94A3B8' FontSize='11.5'/>
                            </StackPanel>
                            <Border x:Name='BadgeOs' Grid.Column='1' CornerRadius='10' Padding='10,4' VerticalAlignment='Center' Background='#223B82F6'>
                                <TextBlock x:Name='TxtOsBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                            </Border>
                        </Grid>

                        <Separator Background='#14FFFFFF' Margin='0,2'/>

                        <Grid Margin='0,5'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <StackPanel Margin='0,0,10,0'>
                                <TextBlock Text='Драйверы GPU, DirectX 11 (WDDM), звук и сеть' Foreground='#F1F5F9' FontSize='13' FontWeight='SemiBold'/>
                                <TextBlock x:Name='TxtDrvDetail' Text='Анализ видеодрайвера и DXGI...' Foreground='#94A3B8' FontSize='11.5' TextTrimming='CharacterEllipsis'/>
                            </StackPanel>
                            <Border x:Name='BadgeDrv' Grid.Column='1' CornerRadius='10' Padding='10,4' VerticalAlignment='Center' Background='#223B82F6'>
                                <TextBlock x:Name='TxtDrvBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                            </Border>
                        </Grid>

                        <Separator Background='#14FFFFFF' Margin='0,2'/>

                        <Grid Margin='0,5'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text='Microsoft Edge WebView2 Runtime (Chromium)' Foreground='#F1F5F9' FontSize='13' FontWeight='SemiBold'/>
                                <TextBlock x:Name='TxtWvDetail' Text='Поиск установленного движка...' Foreground='#94A3B8' FontSize='11.5'/>
                            </StackPanel>
                            <Border x:Name='BadgeWv' Grid.Column='1' CornerRadius='10' Padding='10,4' VerticalAlignment='Center' Background='#223B82F6'>
                                <TextBlock x:Name='TxtWvBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                            </Border>
                        </Grid>

                        <Separator Background='#14FFFFFF' Margin='0,2'/>

                        <Grid Margin='0,5'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text='Visual C++ 2015–2022 Redistributable (x64)' Foreground='#F1F5F9' FontSize='13' FontWeight='SemiBold'/>
                                <TextBlock x:Name='TxtVcDetail' Text='Проверка библиотек C++...' Foreground='#94A3B8' FontSize='11.5'/>
                            </StackPanel>
                            <Border x:Name='BadgeVc' Grid.Column='1' CornerRadius='10' Padding='10,4' VerticalAlignment='Center' Background='#223B82F6'>
                                <TextBlock x:Name='TxtVcBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                            </Border>
                        </Grid>

                        <Separator Background='#14FFFFFF' Margin='0,2'/>

                        <Grid Margin='0,5'>
                            <Grid.ColumnDefinitions>
                                <ColumnDefinition Width='*'/>
                                <ColumnDefinition Width='Auto'/>
                            </Grid.ColumnDefinitions>
                            <StackPanel>
                                <TextBlock Text='Облачное подключение к GitHub и место на диске' Foreground='#F1F5F9' FontSize='13' FontWeight='SemiBold'/>
                                <TextBlock x:Name='TxtNetDetail' Text='Проверка GitHub Releases и диска...' Foreground='#94A3B8' FontSize='11.5'/>
                            </StackPanel>
                            <Border x:Name='BadgeNet' Grid.Column='1' CornerRadius='10' Padding='10,4' VerticalAlignment='Center' Background='#223B82F6'>
                                <TextBlock x:Name='TxtNetBadge' Text='Проверка...' Foreground='#93C5FD' FontSize='11.5' FontWeight='SemiBold'/>
                            </Border>
                        </Grid>
                    </StackPanel>
                </Border>

                <TextBlock Text='ПАРАМЕТРЫ УСТАНОВКИ' Foreground='#94A3B8' FontSize='11' FontWeight='Bold' Margin='2,12,0,6'/>
                <Border CornerRadius='14' Background='#0CFFFFFF' BorderBrush='#1AFFFFFF' BorderThickness='1' Padding='14,8'>
                    <UniformGrid Columns='2'>
                        <CheckBox x:Name='ChkDeps' Content='Доустановить WebView2 и VC++' IsChecked='True' Style='{StaticResource GlassCheck}'/>
                        <CheckBox x:Name='ChkDesktop' Content='Ярлык на рабочем столе' IsChecked='True' Style='{StaticResource GlassCheck}'/>
                        <CheckBox x:Name='ChkStartMenu' Content='Ярлык в меню «Пуск»' IsChecked='True' Style='{StaticResource GlassCheck}'/>
                        <CheckBox x:Name='ChkLaunch' Content='Запустить Avello после установки' IsChecked='True' Style='{StaticResource GlassCheck}'/>
                    </UniformGrid>
                </Border>

                <StackPanel Margin='0,12,0,0'>
                    <Grid Margin='2,0,2,6'>
                        <Grid.ColumnDefinitions>
                            <ColumnDefinition Width='*'/>
                            <ColumnDefinition Width='Auto'/>
                        </Grid.ColumnDefinitions>
                        <TextBlock x:Name='TxtStatus' Text='Готово к проверке и установке' Foreground='#E2E8F0' FontSize='12.5'/>
                        <TextBlock x:Name='TxtPercent' Grid.Column='1' Text='0%' Foreground='#22D3EE' FontSize='12.5' FontWeight='SemiBold'/>
                    </Grid>
                    <Border CornerRadius='6' Height='10' Background='#1CFFFFFF' ClipToBounds='True'>
                        <ProgressBar x:Name='ProgressBar' Minimum='0' Maximum='100' Value='0' Height='10'
                                     Background='Transparent' BorderThickness='0'>
                            <ProgressBar.Foreground>
                                <LinearGradientBrush StartPoint='0,0' EndPoint='1,0'>
                                    <GradientStop Color='#A855F7' Offset='0'/>
                                    <GradientStop Color='#06B6D4' Offset='1'/>
                                </LinearGradientBrush>
                            </ProgressBar.Foreground>
                        </ProgressBar>
                    </Border>
                    <TextBlock x:Name='TxtSourceInfo' Text='Источник: облачная загрузка с GitHub Releases (iDominiqe/Avello)'
                               Foreground='#64748B' FontSize='11' Margin='2,6,0,0'/>
                </StackPanel>
            </StackPanel>

            <Border Grid.Row='2' Padding='24,14,24,18' BorderBrush='#14FFFFFF' BorderThickness='0,1,0,0'>
                <Grid>
                    <Grid.ColumnDefinitions>
                        <ColumnDefinition Width='Auto'/>
                        <ColumnDefinition Width='Auto'/>
                        <ColumnDefinition Width='*'/>
                        <ColumnDefinition Width='Auto'/>
                    </Grid.ColumnDefinitions>

                    <Button x:Name='BtnRecheck' Content='Проверить снова' Style='{StaticResource PillButton}'
                            Background='#16FFFFFF' BorderBrush='#26FFFFFF' BorderThickness='1' Margin='0,0,8,0'/>

                    <Button x:Name='BtnDrivers' Grid.Column='1' Content='Драйверы Windows' Style='{StaticResource PillButton}'
                            Background='#16FFFFFF' BorderBrush='#26FFFFFF' BorderThickness='1'/>

                    <Button x:Name='BtnInstall' Grid.Column='3' Content='Установить Avello' Style='{StaticResource PillButton}' MinWidth='190'>
                        <Button.Background>
                            <LinearGradientBrush StartPoint='0,0' EndPoint='1,0'>
                                <GradientStop Color='#A855F7' Offset='0'/>
                                <GradientStop Color='#06B6D4' Offset='1'/>
                            </LinearGradientBrush>
                        </Button.Background>
                    </Button>
                </Grid>
            </Border>
        </Grid>
    </Border>
</Window>";

            Window win = (Window)XamlReader.Parse(xaml);
            Border header = (Border)win.FindName("HeaderDrag");
            Button btnMin = (Button)win.FindName("BtnMinimize");
            Button btnClose = (Button)win.FindName("BtnClose");
            _btnRecheck = (Button)win.FindName("BtnRecheck");
            _btnDrivers = (Button)win.FindName("BtnDrivers");
            _btnInstall = (Button)win.FindName("BtnInstall");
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
            _chkDeps = (CheckBox)win.FindName("ChkDeps");
            _chkDesktop = (CheckBox)win.FindName("ChkDesktop");
            _chkStartMenu = (CheckBox)win.FindName("ChkStartMenu");
            _chkLaunch = (CheckBox)win.FindName("ChkLaunch");
            _txtStatus = (TextBlock)win.FindName("TxtStatus");
            _txtPercent = (TextBlock)win.FindName("TxtPercent");
            _progressBar = (ProgressBar)win.FindName("ProgressBar");
            _txtSourceInfo = (TextBlock)win.FindName("TxtSourceInfo");

            header.MouseLeftButtonDown += delegate(object s, MouseButtonEventArgs e)
            {
                if (e.LeftButton == MouseButtonState.Pressed) win.DragMove();
            };
            btnMin.Click += delegate { win.WindowState = WindowState.Minimized; };
            btnClose.Click += delegate { win.Close(); };
            _btnRecheck.Click += delegate { if (!_isBusy) RunChecksAsync(); };
            _btnDrivers.Click += delegate { OpenDriverUpdateTools(); };
            _btnInstall.Click += delegate { StartInstallAsync(); };

            return win;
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
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#6EE7B7");
                }
                else if (state == "warn")
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#28F59E0B");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#FCD34D");
                }
                else if (state == "busy")
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#2806B6D4");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#67E8F9");
                }
                else
                {
                    border.Background = (Brush)_brushConv.ConvertFromString("#2AEF4444");
                    txt.Foreground = (Brush)_brushConv.ConvertFromString("#FCA5A5");
                }
            });
        }

        private static void SetStatus(string msg, int percent)
        {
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

        private static void RunChecksAsync()
        {
            _isBusy = true;
            OnUi(delegate
            {
                _btnRecheck.IsEnabled = false;
                _btnInstall.IsEnabled = false;
            });

            Thread worker = new Thread(delegate()
            {
                try
                {
                    SetStatus("Проверка ОС, локальных драйверов и компонентов...", 10);

                    // 1. Windows OS & Architecture
                    bool is64 = Environment.Is64BitOperatingSystem;
                    int build = GetWindowsBuildNumber();
                    string winName = build >= 22000 ? string.Format("Windows 11 (Build {0})", build) : string.Format("Windows 10 (Build {0})", build);
                    _state.OsOk = is64 && Environment.OSVersion.Version.Major >= 10;
                    OnUi(delegate { _txtOsDetail.Text = string.Format("{0} • {1}", winName, is64 ? "x64" : "x86"); });
                    SetBadge(_badgeOs, _txtOsBadge, _state.OsOk ? "Готово" : "Нужна Win 10+ x64", _state.OsOk ? "ok" : "err");

                    // 2. Local GPU, DirectX 11 / DXGI, Audio & Network Drivers
                    InspectLocalDrivers();
                    OnUi(delegate { _txtDrvDetail.Text = _state.DriverDetail; });
                    if (_state.DriversOk && !_state.DriversWarn)
                        SetBadge(_badgeDrv, _txtDrvBadge, "Драйверы OK", "ok");
                    else if (_state.DriversWarn)
                        SetBadge(_badgeDrv, _txtDrvBadge, "Нужен драйвер GPU", "warn");
                    else
                        SetBadge(_badgeDrv, _txtDrvBadge, "Ошибка драйвера", "err");

                    // 3. WebView2 Runtime
                    string wvVer = GetWebView2Version();
                    _state.WebView2Ok = !string.IsNullOrEmpty(wvVer);
                    OnUi(delegate
                    {
                        _txtWvDetail.Text = _state.WebView2Ok
                            ? "Установлен Microsoft Edge WebView2 v" + wvVer
                            : "Отсутствует — будет скачан и установлен автоматически";
                    });
                    SetBadge(_badgeWv, _txtWvBadge, _state.WebView2Ok ? "Установлен" : "Будет установлен", _state.WebView2Ok ? "ok" : "warn");

                    // 4. VC++ 2015-2022 x64
                    string vcVer = GetVcRedistVersion();
                    _state.VcRedistOk = !string.IsNullOrEmpty(vcVer);
                    OnUi(delegate
                    {
                        _txtVcDetail.Text = _state.VcRedistOk
                            ? "Установлен Visual C++ x64 (" + vcVer + ")"
                            : "Отсутствует — будет скачан и установлен автоматически";
                    });
                    SetBadge(_badgeVc, _txtVcBadge, _state.VcRedistOk ? "Установлен" : "Будет установлен", _state.VcRedistOk ? "ok" : "warn");

                    // 5. Disk & Cloud Connection to GitHub
                    double freeGb = GetFreeDiskGb();
                    _state.DiskOk = freeGb >= 0.3;
                    string localSetup = FindLocalSetupInSameDir();
                    bool netOk = NetworkInterface.GetIsNetworkAvailable();
                    ReleaseAssetInfo ghInfo = null;
                    if (netOk)
                    {
                        try { ghInfo = FetchLatestGitHubRelease(); } catch { }
                    }
                    _state.NetOk = netOk && ghInfo != null;

                    OnUi(delegate
                    {
                        if (!string.IsNullOrEmpty(localSetup))
                        {
                            _txtNetDetail.Text = string.Format("Локальный пакет найден • Свободно {0:0.0} ГБ", freeGb);
                            _txtSourceInfo.Text = "Источник: локальный пакет " + Path.GetFileName(localSetup);
                            SetBadge(_badgeNet, _txtNetBadge, "Локально + Диск OK", "ok");
                        }
                        else if (ghInfo != null)
                        {
                            double mb = ghInfo.SetupSize > 0 ? (ghInfo.SetupSize / (1024.0 * 1024.0)) : 9.0;
                            _txtNetDetail.Text = string.Format("GitHub {0} (~{1:0.1} МБ) • Свободно {2:0.0} ГБ", ghInfo.TagName, mb, freeGb);
                            _txtSourceInfo.Text = string.Format("Источник: облачная загрузка с GitHub ({0} • {1})", RepoSlug, ghInfo.TagName);
                            SetBadge(_badgeNet, _txtNetBadge, _state.DiskOk ? "Облако готово" : "Мало места", _state.DiskOk ? "ok" : "err");
                        }
                        else if (netOk)
                        {
                            _txtNetDetail.Text = string.Format("Сеть активна (релиз ещё не опубликован) • Свободно {0:0.0} ГБ", freeGb);
                            _txtSourceInfo.Text = "Источник: GitHub Releases (" + RepoSlug + ")";
                            SetBadge(_badgeNet, _txtNetBadge, "Нет релиза", "warn");
                        }
                        else
                        {
                            _txtNetDetail.Text = string.Format("Нет подключения к сети • Свободно {0:0.0} ГБ", freeGb);
                            SetBadge(_badgeNet, _txtNetBadge, "Офлайн", "err");
                        }
                    });

                    int missing = (!_state.WebView2Ok ? 1 : 0) + (!_state.VcRedistOk ? 1 : 0);
                    if (missing == 0 && !_state.DriversWarn)
                        SetStatus("Все драйверы и компоненты готовы — можно устанавливать Avello", 0);
                    else if (_state.DriversWarn)
                        SetStatus("Обнаружен базовый видеодрайвер Windows — рекомендуем обновить драйвер GPU", 0);
                    else
                        SetStatus("Недостающие компоненты (" + missing + ") установятся автоматически", 0);
                }
                finally
                {
                    _isBusy = false;
                    OnUi(delegate
                    {
                        _btnRecheck.IsEnabled = true;
                        _btnInstall.IsEnabled = true;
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
                installDeps = _chkDeps.IsChecked == true;
                makeDesktop = _chkDesktop.IsChecked == true;
                makeStartMenu = _chkStartMenu.IsChecked == true;
                launchAfter = _chkLaunch.IsChecked == true;
            });

            Thread worker = new Thread(delegate()
            {
                try
                {
                    string tempDir = Path.Combine(Path.GetTempPath(), "AvelloOnlineSetup");
                    Directory.CreateDirectory(tempDir);

                    // 1. WebView2 Runtime if missing
                    if (!_state.WebView2Ok && installDeps)
                    {
                        SetBadge(_badgeWv, _txtWvBadge, "Установка...", "busy");
                        string wvInstaller = Path.Combine(tempDir, "MicrosoftEdgeWebview2Setup.exe");
                        DownloadFile(WebView2BootstrapperUrl, wvInstaller, "Скачивание WebView2 Runtime", 5, 20);
                        SetStatus("Установка Microsoft Edge WebView2 Runtime...", 26);
                        RunProcessWait(wvInstaller, "/silent /install");
                        string ver = GetWebView2Version();
                        if (!string.IsNullOrEmpty(ver))
                        {
                            _state.WebView2Ok = true;
                            OnUi(delegate { _txtWvDetail.Text = "Установлен Microsoft Edge WebView2 v" + ver; });
                            SetBadge(_badgeWv, _txtWvBadge, "Установлен", "ok");
                        }
                        else
                        {
                            SetBadge(_badgeWv, _txtWvBadge, "Предупреждение", "warn");
                        }
                    }

                    // 2. VC++ Redistributable x64 if missing
                    if (!_state.VcRedistOk && installDeps)
                    {
                        SetBadge(_badgeVc, _txtVcBadge, "Установка...", "busy");
                        string vcInstaller = Path.Combine(tempDir, "vc_redist.x64.exe");
                        DownloadFile(VcRedistX64Url, vcInstaller, "Скачивание Visual C++ 2015–2022 x64", 28, 16);
                        SetStatus("Установка Visual C++ Redistributable (x64)...", 46);
                        RunProcessWait(vcInstaller, "/install /quiet /norestart");
                        string vc = GetVcRedistVersion();
                        _state.VcRedistOk = !string.IsNullOrEmpty(vc);
                        OnUi(delegate
                        {
                            _txtVcDetail.Text = _state.VcRedistOk
                                ? "Установлен Visual C++ x64 (" + vc + ")"
                                : "Установка Visual C++ завершена";
                        });
                        SetBadge(_badgeVc, _txtVcBadge, "Установлен", "ok");
                    }

                    // 3. Locate local setup next to EXE OR cloud-download from GitHub Releases
                    SetStatus("Получение установщика Avello...", 50);
                    string setupExe = FindLocalSetupInSameDir();
                    if (string.IsNullOrEmpty(setupExe))
                    {
                        SetStatus("Поиск последнего релиза на GitHub (" + RepoSlug + ")...", 52);
                        ReleaseAssetInfo release = FetchLatestGitHubRelease();
                        if (release == null || string.IsNullOrEmpty(release.SetupUrl))
                        {
                            throw new Exception("На GitHub (" + RepoSlug + ") не найден релиз установщика Avello_*_x64-setup.exe.");
                        }

                        string downloadedSetup = Path.Combine(tempDir, release.SetupName);
                        DownloadFile(release.SetupUrl, downloadedSetup, "Облачная загрузка Avello " + release.TagName, 55, 28);

                        if (!string.IsNullOrEmpty(release.SumsUrl))
                        {
                            SetStatus("Проверка целостности SHA-256...", 84);
                            string manifest = DownloadString(release.SumsUrl);
                            if (!VerifySha256FromManifest(downloadedSetup, manifest))
                            {
                                throw new Exception("Контрольная сумма SHA-256 загруженного файла не совпала.");
                            }
                        }
                        setupExe = downloadedSetup;
                    }
                    else
                    {
                        string localSums = Path.Combine(Path.GetDirectoryName(setupExe), "SHA256SUMS.txt");
                        if (File.Exists(localSums))
                        {
                            if (!VerifySha256FromManifest(setupExe, File.ReadAllText(localSums, Encoding.UTF8)))
                            {
                                throw new Exception("Локальный установщик не прошёл проверку SHA-256.");
                            }
                        }
                    }

                    // Ensure running Avello processes are closed before upgrading
                    Process[] running = Process.GetProcessesByName("Avello");
                    Process[] runningDev = Process.GetProcessesByName("browser-app");
                    if (running.Length > 0 || runningDev.Length > 0)
                    {
                        throw new Exception("Закройте открытое окно Avello и нажмите «Установить Avello» снова.");
                    }

                    // 4. Run NSIS installer silently
                    SetStatus("Установка Avello Browser...", 88);
                    int exitCode = RunProcessWait(setupExe, "/S");
                    if (exitCode != 0)
                    {
                        throw new Exception("Установщик завершился с кодом " + exitCode + ".");
                    }

                    string installedExe = FindInstalledAvelloExe();
                    if (!string.IsNullOrEmpty(installedExe) && File.Exists(installedExe))
                    {
                        SetStatus("Создание ярлыков Avello...", 95);
                        if (makeDesktop)
                        {
                            string desk = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Avello.lnk");
                            CreateShortcut(desk, installedExe, "Avello — пространственный браузер VisionOS");
                        }
                        if (makeStartMenu)
                        {
                            string sm = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Avello", "Avello.lnk");
                            CreateShortcut(sm, installedExe, "Avello — пространственный браузер VisionOS");
                        }
                    }

                    SetStatus("Установка Avello успешно завершена!", 100);
                    _installDone = true;
                    OnUi(delegate
                    {
                        _btnInstall.Content = "Готово — Закрыть";
                        _btnInstall.IsEnabled = true;
                    });

                    if (launchAfter && !string.IsNullOrEmpty(installedExe) && File.Exists(installedExe))
                    {
                        Process.Start(new ProcessStartInfo(installedExe) { UseShellExecute = true });
                    }
                }
                catch (Exception ex)
                {
                    SetStatus("Ошибка: " + ex.Message, 0);
                    OnUi(delegate
                    {
                        MessageBox.Show(_window, ex.Message, "Ошибка установки Avello", MessageBoxButton.OK, MessageBoxImage.Error);
                        _btnInstall.IsEnabled = true;
                        _btnRecheck.IsEnabled = true;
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
                bool basicAdapterOnly = true;
                int gpuErrorCode = 0;
                string gpuName = "";
                string gpuVer = "";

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
                        basicAdapterOnly = false;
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

                if (!foundRealGpu && basicAdapterOnly)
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

                // Check audio devices presence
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
                    if (!string.IsNullOrEmpty(name) && name.IndexOf("Microsoft Basic", StringComparison.OrdinalIgnoreCase) < 0)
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
                try
                {
                    Process.Start(new ProcessStartInfo("devmgmt.msc") { UseShellExecute = true });
                }
                catch { }
            }
        }

        private static int GetWindowsBuildNumber()
        {
            try
            {
                using (RegistryKey key = Registry.LocalMachine.OpenSubKey(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion"))
                {
                    if (key != null)
                    {
                        string val = Convert.ToString(key.GetValue("CurrentBuildNumber") ?? "0");
                        int b;
                        if (int.TryParse(val, out b)) return b;
                    }
                }
            }
            catch { }
            return Environment.OSVersion.Version.Build;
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

        private static double GetFreeDiskGb()
        {
            try
            {
                string root = Path.GetPathRoot(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData));
                DriveInfo drive = new DriveInfo(root);
                return drive.AvailableFreeSpace / (1024.0 * 1024.0 * 1024.0);
            }
            catch
            {
                return 10.0;
            }
        }

        private static string FindLocalSetupInSameDir()
        {
            try
            {
                string dir = AppDomain.CurrentDomain.BaseDirectory;
                string[] files = Directory.GetFiles(dir, "Avello*setup*.exe");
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

        private static string FindInstalledAvelloExe()
        {
            string localApp = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string progFiles = Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles);
            string[] candidates = new string[]
            {
                Path.Combine(localApp, "Avello", "Avello.exe"),
                Path.Combine(localApp, "Avello", "browser-app.exe"),
                Path.Combine(localApp, "Programs", "Avello", "Avello.exe"),
                Path.Combine(progFiles, "Avello", "Avello.exe")
            };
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
            object[] assets = obj.ContainsKey("assets") ? obj["assets"] as object[] : null;
            if (assets == null) return info;

            foreach (object item in assets)
            {
                Dictionary<string, object> asset = item as Dictionary<string, object>;
                if (asset == null) continue;
                string name = Convert.ToString(asset["name"] ?? "");
                string dl = Convert.ToString(asset["browser_download_url"] ?? "");
                long size = asset.ContainsKey("size") ? Convert.ToInt64(asset["size"]) : 0;

                if (Regex.IsMatch(name, @"^Avello_[a-zA-Z0-9._-]+_x64-setup\.exe$"))
                {
                    info.SetupName = name;
                    info.SetupUrl = dl;
                    info.SetupSize = size;
                }
                else if (name == "SHA256SUMS.txt")
                {
                    info.SumsUrl = dl;
                }
            }
            return info;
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

        private static void DownloadFile(string url, string outFile, string label, int basePct, int spanPct)
        {
            SetStatus(label + "...", basePct);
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

        private static void CreateShortcut(string shortcutPath, string targetPath, string description)
        {
            string dir = Path.GetDirectoryName(shortcutPath);
            if (!string.IsNullOrEmpty(dir) && !Directory.Exists(dir))
            {
                Directory.CreateDirectory(dir);
            }
            Type shellType = Type.GetTypeFromProgID("WScript.Shell");
            if (shellType == null) return;
            object shell = Activator.CreateInstance(shellType);
            try
            {
                object lnk = shellType.InvokeMember("CreateShortcut", BindingFlags.InvokeMethod, null, shell, new object[] { shortcutPath });
                Type lnkType = lnk.GetType();
                lnkType.InvokeMember("TargetPath", BindingFlags.SetProperty, null, lnk, new object[] { targetPath });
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
    }
}
