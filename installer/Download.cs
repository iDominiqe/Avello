using System;
using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Net;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;
using Microsoft.Win32;

partial class Setup {
    const string Api = "https://api.github.com/repos/iDominiqe/Avello/releases/latest";
    const string Archive = "Avello-Native-x64.zip";
    public class Release { public string tag_name {get;set;} public Asset[] assets {get;set;} }
    public class Asset { public string name {get;set;} public string digest {get;set;} public long size {get;set;} }

    static bool HasRuntime() {
        const string key = @"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
        foreach (string scope in new[]{@"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\", @"HKEY_CURRENT_USER\Software\"}) {
            Version v;
            if (Version.TryParse(Registry.GetValue(scope + key, "pv", null) as string, out v) && v.Major > 0) return true;
        }
        return false;
    }
    static int Run(string exe, string args, string dir) {
        using (var p = Process.Start(new ProcessStartInfo(exe,args) {
            WorkingDirectory = dir, UseShellExecute = false, CreateNoWindow = true
        })) {
            p.WaitForExit();
            return p.ExitCode;
        }
    }
    static void CheckPublisher(string dir) {
        string ps = Path.Combine(Environment.SystemDirectory, @"WindowsPowerShell\v1.0\powershell.exe");
        if (Run(ps, "-NoProfile -NonInteractive -Command \""
            + "$s=Get-AuthenticodeSignature -LiteralPath .\\WebView.exe; "
            + "if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -match '^CN=Microsoft Corporation,') {exit 0}; exit 1\"", dir) != 0)
            throw new Exception("Не удалось подтвердить подпись Microsoft. Установка остановлена.");
    }
    static void EnsureRuntime(WebClient client, string dir) {
        if (HasRuntime()) return;
        Report(16,"Загрузка Microsoft WebView2…");
        string exe = Path.Combine(dir,"WebView.exe");
        client.DownloadFile("https://go.microsoft.com/fwlink/p/?LinkId=2124703",exe);
        CheckPublisher(dir);
        Report(25,"Установка Microsoft WebView2… Это может занять несколько минут.");
        int code = Run(exe,"/silent /install",dir);
        if (!HasRuntime()) throw new Exception("WebView2 не установлен. Код Microsoft " + code + ". Проверьте подключение и повторите попытку.");
    }
    static void Extract(string dir, string digest) {
        using (var sha = SHA256.Create())
        using (var input = File.OpenRead(Path.Combine(dir,Archive))) {
            string hash = BitConverter.ToString(sha.ComputeHash(input)).Replace("-","");
            if (!String.Equals("sha256:"+hash,digest,StringComparison.OrdinalIgnoreCase))
                throw new Exception("Контрольная сумма архива не совпала с данными GitHub.");
            input.Position = 0;
            using (var zip = new ZipArchive(input,ZipArchiveMode.Read)) {
                foreach (string name in Files) {
                    if (name == Installer) continue;
                    var entry = zip.GetEntry(name);
                    if (entry == null || entry.Length == 0 || entry.Length > 104857600)
                        throw new Exception("Ошибка содержимого архива Avello.");
                    entry.ExtractToFile(Path.Combine(dir,name));
                }
            }
        }
    }
    static string Fetch(string dir, bool check) {
        if (Environment.OSVersion.Version.Major < 10) throw new Exception("Нужна Windows 10 или 11 x64.");
        using (var client = new WebClient()) {
            client.Headers["User-Agent"] = "AvelloSetup/1.0";
            Report(8,"Проверка Windows, WebView2 и последнего выпуска на GitHub…");
            var rel = new JavaScriptSerializer().Deserialize<Release>(client.DownloadString(Api));
            var asset = Array.Find(rel.assets, a => a.name == Archive);
            if (asset == null || asset.size <= 0 || asset.size > 104857600 || String.IsNullOrEmpty(asset.digest)
                || !Regex.IsMatch(rel.tag_name,@"^native-v\d+\.\d+\.\d+$"))
                throw new Exception("В последнем выпуске GitHub нет подходящей сборки Avello Native.");
            if (!check) EnsureRuntime(client,dir);
            Report(50,"Скачиваем Avello " + rel.tag_name.Substring(8) + " с GitHub…");
            client.DownloadFile("https://github.com/iDominiqe/Avello/releases/download/"+rel.tag_name+"/"+Archive,Path.Combine(dir,Archive));
            Report(78,"Проверяем SHA-256 и распаковываем файлы…");
            Extract(dir,asset.digest);
            return rel.tag_name.Substring(8);
        }
    }
}
