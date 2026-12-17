using System;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Reflection;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;

partial class Setup {
    static Window window;
    static TextBlock details;
    static ProgressBar progress;
    static void Report(int value,string status) {
        if (window != null) window.Dispatcher.Invoke(new Action(delegate { details.Text=status; progress.Value=value; }));
    }
    static void Show() {
        using (var xml = Assembly.GetExecutingAssembly().GetManifestResourceStream("Setup.xaml"))
            window = (Window)XamlReader.Load(xml);
        var heading = (TextBlock)window.FindName("Heading");
        details = (TextBlock)window.FindName("Details");
        progress = (ProgressBar)window.FindName("Progress");
        var desktop = (CheckBox)window.FindName("Desktop");
        var action = (Button)window.FindName("Action");
        bool busy = false, done = false;
        window.Closing += (s,e) => e.Cancel = busy;
        action.Click += async (s,e) => {
            if (done) {
                try { Process.Start(Path.Combine(Root,App)); window.Close(); }
                catch (Exception ex) { MessageBox.Show(ex.Message,"Avello"); }
                return;
            }
            bool create = desktop.IsChecked == true;
            busy = true;
            action.IsEnabled = false;
            action.Content = "Идёт установка…";
            desktop.Visibility = Visibility.Collapsed;
            progress.Visibility = Visibility.Visible;
            heading.Text = "Подготовка Avello";
            try {
                string version = await Task.Run(() => ProcessRelease(false,create));
                heading.Text = "Avello "+version+" установлен";
                Report(100,"Всё готово. Ярлык Avello Native доступен в меню «Пуск».");
                action.Content = "Открыть Avello";
                done = true;
            } catch (Exception ex) {
                heading.Text = "Установка не завершена";
                progress.Visibility = Visibility.Collapsed;
                string message = ex.Message;
                details.Text = message.Length > 175 ? message.Substring(0,172)+"…" : message;
                details.ToolTip = message;
                action.Content = "Повторить";
            } finally { busy = false; action.IsEnabled = true; }
        };
        window.ShowDialog();
    }
    [STAThread] static int Main(string[] args) {
        ServicePointManager.SecurityProtocol = SecurityProtocolType.Tls12;
        bool check = args.Length == 1 && args[0] == "/check";
        try {
            bool first;
            using (var mutex = new Mutex(true,@"Local\AvelloNativeSetup",out first)) {
                if (!first) throw new Exception("Установщик уже открыт.");
                if (check) ProcessRelease(true,false);
                else if (args.Length == 1 && args[0] == "/remove") Remove();
                else Show();
            }
            return 0;
        } catch (Exception ex) {
            if (!check) MessageBox.Show(ex.Message,"Avello");
            return 1;
        }
    }
}
