using System;
using System.IO;
using System.Reflection;
using System.Windows;
using Microsoft.Win32;

partial class Setup {
    const string App = "AvelloNative.exe", Installer = "AvelloSetup.exe";
    const string Registration = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\AvelloNative";
    static readonly string Root = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Programs\AvelloNative");
    static readonly string Self = Assembly.GetExecutingAssembly().Location;
    static readonly string[] Files = { App, "WebView2Loader.dll", "README.md", Installer };
    static readonly string[] Binaries = { App, "WebView2Loader.dll" };
    static readonly string Previous = Path.Combine(Root, ".avello-previous");
    static readonly string[] Links = {
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Avello Native.lnk"),
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Avello Native.lnk")
    };

    static void Shortcut(string path, bool remove) {
        if (remove && !File.Exists(path)) return;
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link = shell.CreateShortcut(path);
        string target = Path.Combine(Root,App);
        if (remove) {
            if (String.Equals((string)link.TargetPath,target,StringComparison.OrdinalIgnoreCase)) File.Delete(path);
        } else {
            link.TargetPath = target;
            link.WorkingDirectory = Root;
            link.Save();
        }
    }
    static string FileDigest(string path) {
        using (var sha = System.Security.Cryptography.SHA256.Create())
        using (var input = File.OpenRead(path))
            return BitConverter.ToString(sha.ComputeHash(input)).Replace("-", "");
    }
    // Use the same manifest as the built-in updater. Keep user data separate.
    static void SavePrevious(string dir, string version, string destination) {
        string old = Path.Combine(dir, App+".old");
        if (!File.Exists(old) || !File.Exists(Path.Combine(dir, Binaries[1]+".old"))) return;
        string previous = System.Diagnostics.FileVersionInfo.GetVersionInfo(old).ProductVersion;
        Version before, after;
        if (!Version.TryParse(previous, out before) || !Version.TryParse(version, out after) || before >= after) return;
        Directory.CreateDirectory(destination);
        if ((File.GetAttributes(destination) & FileAttributes.ReparsePoint) != 0)
            throw new IOException("Недопустимая папка резервной копии.");
        string[] hashes = new string[Binaries.Length];
        for (int i = 0; i < Binaries.Length; i++) {
            string source = Path.Combine(dir, Binaries[i]+".old");
            string copy = Path.Combine(destination, Binaries[i]);
            hashes[i] = FileDigest(source);
            File.Copy(source, copy, true);
            if (FileDigest(copy) != hashes[i]) throw new IOException("Ошибка проверки резервной копии.");
        }
        var json = new System.Web.Script.Serialization.JavaScriptSerializer();
        File.WriteAllText(Path.Combine(destination,"manifest.json"),
            json.Serialize(new {installed=version, previous=previous, hashes=hashes}));
    }
    static void Install(string dir, string version, bool desktop) {
        Report(90,"Устанавливаем файлы и создаём ярлыки…");
        Directory.CreateDirectory(Root);
        File.Copy(Self,Path.Combine(dir,Installer));
        var changed = new System.Collections.Generic.Stack<string>();
        try {
            foreach (string name in Files) {
                string path = Path.Combine(Root,name);
                if (name == Installer && String.Equals(Self,path,StringComparison.OrdinalIgnoreCase)) continue;
                if (File.Exists(path)) File.Move(path,Path.Combine(dir,name+".old"));
                changed.Push(name);
                File.Move(Path.Combine(dir,name),path);
            }
            SavePrevious(dir,version,Previous);
            using (var reg = Registry.CurrentUser.CreateSubKey(Registration)) {
                reg.SetValue("DisplayName","Avello Native");
                reg.SetValue("DisplayVersion",version);
                reg.SetValue("DisplayIcon",Path.Combine(Root,App));
                reg.SetValue("UninstallString","\""+Path.Combine(Root,Installer)+"\" /remove");
            }
        } catch {
            foreach (string name in changed) {
                string path = Path.Combine(Root,name), old = Path.Combine(dir,name+".old");
                File.Delete(path);
                if (File.Exists(old)) File.Move(old,path);
            }
            throw;
        }
        Shortcut(Links[0],false);
        if (desktop) Shortcut(Links[1],false);
    }
    static void Remove() {
        if (!String.Equals(Self,Path.Combine(Root,Installer),StringComparison.OrdinalIgnoreCase)) return;
        if (MessageBox.Show("Удалить Avello Native? Профиль и закладки сохранятся.","Avello",MessageBoxButton.YesNo) != MessageBoxResult.Yes) return;
        foreach (string name in Files) if (name != Installer) File.Delete(Path.Combine(Root,name));
        if (Directory.Exists(Previous) && (File.GetAttributes(Previous) & FileAttributes.ReparsePoint) == 0) {
            foreach (string name in Binaries) File.Delete(Path.Combine(Previous,name));
            File.Delete(Path.Combine(Previous,"manifest.json"));
            if (Directory.GetFileSystemEntries(Previous).Length == 0) Directory.Delete(Previous);
        }
        foreach (string path in Links) Shortcut(path,true);
        File.Move(Self,Path.Combine(Path.GetTempPath(),Guid.NewGuid()+".tmp"));
        Registry.CurrentUser.DeleteSubKeyTree(Registration,false);
        if (Directory.GetFileSystemEntries(Root).Length == 0) Directory.Delete(Root);
    }
    static string ProcessRelease(bool check, bool desktop) {
        string dir = Path.Combine(Path.GetDirectoryName(Root),"Avello-"+Guid.NewGuid());
        Directory.CreateDirectory(dir);
        try {
            string version = Fetch(dir,check);
            if (!check) Install(dir,version,desktop);
            return version;
        } finally {
            try { Directory.Delete(dir,true); } catch (IOException) {} catch (UnauthorizedAccessException) {}
        }
    }
}
