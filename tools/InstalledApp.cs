using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
using System.Text;
using System.Text.RegularExpressions;

// Use the Unicode Shell interface even on Windows installations with a different ANSI code page.
sealed class WizardShortcut {
    [ComImport, Guid("00021401-0000-0000-C000-000000000046")]
    class ShellLink {}

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellLinkW {
        void GetPath([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder path, int length, IntPtr data, uint flags);
        void GetIDList(out IntPtr item);
        void SetIDList(IntPtr item);
        void GetDescription(IntPtr buffer, int length);
        void SetDescription([MarshalAs(UnmanagedType.LPWStr)] string text);
        void GetWorkingDirectory(IntPtr buffer, int length);
        void SetWorkingDirectory([MarshalAs(UnmanagedType.LPWStr)] string path);
        void GetArguments([Out, MarshalAs(UnmanagedType.LPWStr)] StringBuilder args, int length);
        void SetArguments([MarshalAs(UnmanagedType.LPWStr)] string args);
        void GetHotkey(out short key);
        void SetHotkey(short key);
        void GetShowCmd(out int command);
        void SetShowCmd(int command);
        void GetIconLocation(IntPtr buffer, int length, out int index);
        void SetIconLocation([MarshalAs(UnmanagedType.LPWStr)] string path, int index);
        void SetRelativePath([MarshalAs(UnmanagedType.LPWStr)] string path, uint reserved);
        void Resolve(IntPtr window, uint flags);
        void SetPath([MarshalAs(UnmanagedType.LPWStr)] string path);
    }

    internal readonly string TargetPath, Arguments;

    internal WizardShortcut(string file) {
        var link = (IShellLinkW)new ShellLink();
        try {
            ((IPersistFile)link).Load(file, 0);
            var path = new StringBuilder(32768);
            link.GetPath(path, path.Capacity, IntPtr.Zero, 4); // SLGP_RAWPATH, never resolve a moved target.
            TargetPath = path.ToString();
            var args = new StringBuilder(32768);
            link.GetArguments(args, args.Capacity);
            Arguments = args.ToString();
        } finally { Marshal.ReleaseComObject(link); }
    }

    internal static void Save(string file, string home, string target, string arguments) {
        var link = (IShellLinkW)new ShellLink();
        try {
            link.SetPath(Path.Combine(home, target));
            link.SetArguments(arguments);
            link.SetWorkingDirectory(home);
            link.SetDescription("Rollbert");
            link.SetIconLocation(Path.Combine(home, InstalledApp.Client), 0);
            ((IPersistFile)link).Save(file, true);
        } finally { Marshal.ReleaseComObject(link); }
    }
}

static class InstalledApp {
    internal const string Client = "hs-bg-overlay.exe";
    internal const string Uninstaller = "rollbert-uninstall.exe";
#if WIZARD_TESTS
    internal static readonly string Key = @"Software\RollbertTest-" + Guid.NewGuid().ToString("N");
#else
    internal const string Key = @"Software\Microsoft\Windows\CurrentVersion\Uninstall\Rollbert";
#endif

    internal static bool Same(string a, string b) {
        return String.Equals(a, b, StringComparison.OrdinalIgnoreCase);
    }

    internal static string RegisteredFolder() {
        using (var key = Registry.CurrentUser.OpenSubKey(Key)) {
            if (key == null) return null;
            string folder = key.GetValue("InstallLocation") as string;
            if (String.IsNullOrWhiteSpace(folder) || !Path.IsPathRooted(folder) ||
                !Same(Path.GetFullPath(folder), folder) || folder.Length <= 3 ||
                !Same(key.GetValue("UninstallString") as string, Command(folder)))
                throw new InvalidDataException("Invalid Rollbert registration.");
            return folder;
        }
    }

    static string Command(string home) {
        return "\"" + Path.Combine(home, Uninstaller) + "\"";
    }

    static void CheckFolder(string path) {
        if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0)
            throw new IOException("Unexpected directory link: " + path);
    }

    internal static bool? PowerLogChoice() {
        using (var key = Registry.CurrentUser.OpenSubKey(Key)) {
            if (key == null) return null;
            object choice = key.GetValue("ConfigurePowerLog");
            if (choice == null) return null;
            return Object.Equals(choice, 1);
        }
    }

    internal static void Register(Assembly installer, string home, bool direct, bool? configurePowerLog = null) {
        CheckFolder(home);
        string exe = Path.Combine(home, Client);
        string path = Path.Combine(home, Uninstaller);
        string version = installer.GetName().Version.ToString(3);
        string previous = RegisteredFolder();
        if (!File.Exists(exe) || !File.Exists(Path.Combine(home, direct ? "github-build.txt" : "release.txt")))
            throw new InvalidDataException("Missing Rollbert files.");
        if (File.Exists(path) && !Same(home, previous))
            throw new IOException("File already exists: " + path);
        string temp = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        string backup = Path.Combine(temp, "backup.exe");
        bool success = false;
        try {
            string staged = Path.Combine(temp, Uninstaller);
            using (var input = installer.GetManifestResourceStream(Uninstaller))
            using (var output = new FileStream(staged, FileMode.CreateNew))
                input.CopyTo(output);
            if (File.Exists(path)) File.Replace(staged, path, backup);
            else File.Move(staged, path);
            try {
                using (var key = Registry.CurrentUser.CreateSubKey(Key)) {
                    var values = new Dictionary<string, object> {
                        {"DisplayName", "Rollbert"}, {"DisplayVersion", version},
                        {"Publisher", "Rollbert"}, {"InstallLocation", home},
                        {"DisplayIcon", "\"" + exe + "\",0"}, {"UninstallString", Command(home)},
                        {"NoModify", 1}, {"NoRepair", 1}, {"Direct", direct ? 1 : 0},
                        {"URLInfoAbout", "https://alen-ich.github.io/rollbert/"},
                        {"EstimatedSize", (int)((new FileInfo(exe).Length + new FileInfo(path).Length + 1023) / 1024)}
                    };
                    if (configurePowerLog.HasValue)
                        values["ConfigurePowerLog"] = configurePowerLog.Value ? 1 : 0;
                    var old = new Dictionary<string, object>();
                    try {
                        foreach (var pair in values) {
                            old[pair.Key] = key.GetValue(pair.Key);
                            key.SetValue(pair.Key, pair.Value);
                        }
                    } catch {
                        foreach (var pair in old) {
                            if (pair.Value == null) key.DeleteValue(pair.Key, false);
                            else key.SetValue(pair.Key, pair.Value);
                        }
                        throw;
                    }
                }
            } catch {
                if (File.Exists(backup)) File.Replace(backup, path, null);
                else File.Delete(path);
                if (previous == null) Registry.CurrentUser.DeleteSubKey(Key, false);
                throw;
            }
            success = true;
        } finally {
            if (success || !File.Exists(backup)) Directory.Delete(temp, true);
        }
    }

    static void DeleteIfEmpty(string folder) {
        if (Directory.Exists(folder) && Directory.GetFileSystemEntries(folder).Length == 0)
            Directory.Delete(folder);
    }

    // Never follow a junction into another directory or delete the whole user profile.
    static void Purge(string folder, bool combats) {
        if (!Directory.Exists(folder)) return;
        CheckFolder(folder);
        foreach (string path in Directory.GetFiles(folder)) {
            string name = Path.GetFileName(path);
            if (combats ? Regex.IsMatch(name, @"\A[0-9a-f]{16}-[0-9]+\.(json|tmp)\z") :
                Regex.IsMatch(name, @"\A((bg-names-|hero-skins-|manacost-|tc-)[\w-]+\.(json|[0-9]+\.tmp)|card-\w+\.(jpg|[0-9]+\.part))\z"))
                File.Delete(path);
        }
        foreach (string child in Directory.GetDirectories(folder)) {
            if (combats ? Regex.IsMatch(Path.GetFileName(child), @"\A[0-9]+\z") : Path.GetFileName(child) == "portraits")
                Purge(child, combats);
        }
        DeleteIfEmpty(folder);
    }

    static void CleanData(string data, bool keepSettings, bool keepHistory) {
        if (!Directory.Exists(data)) return;
        CheckFolder(data);
        Purge(Path.Combine(data, "cache"), false);
        File.Delete(Path.Combine(data, "rollbert.log"));
        File.Delete(Path.Combine(data, "rollbert.old.log"));
        string updates = Path.Combine(data, "updates");
        if (Directory.Exists(updates)) {
            CheckFolder(updates);
            File.Delete(Path.Combine(updates, "HS-BG-Setup.exe"));
            File.Delete(Path.Combine(updates, "rollbert-setup.exe"));
            DeleteIfEmpty(updates);
        }
        if (!keepSettings) {
            File.Delete(Path.Combine(data, "settings.json"));
            File.Delete(Path.Combine(data, "settings.json.tmp"));
        }
        if (!keepHistory) {
            Purge(Path.Combine(data, "combats-v1"), true);
            File.Delete(Path.Combine(data, "history-v1.json"));
            foreach (string path in Directory.GetFiles(data, "history-v1.*.tmp"))
                if (Regex.IsMatch(Path.GetFileName(path), @"\Ahistory-v1\.[0-9]+\.tmp\z")) File.Delete(path);
            File.Delete(Path.Combine(data, "combat-salt"));
        }
        DeleteIfEmpty(data);
    }

    static void RemoveLink(string directory, string home, bool direct) {
        if (String.IsNullOrEmpty(directory)) return;
        string path = Path.Combine(directory, "Rollbert.lnk");
        if (!File.Exists(path) || (File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) return;
        var link = new WizardShortcut(path);
        if (Same(link.TargetPath, Path.Combine(home, direct ? Client : "Launcher.exe")) &&
            link.Arguments == (direct ? "" : "--run")) File.Delete(path);
    }

    internal static void Remove(string home, string data, string desktop, string menu,
                                bool keepSettings, bool keepHistory) {
        if (!Same(home, RegisteredFolder())) throw new IOException("Rollbert installation changed.");
        CheckFolder(home);
        bool direct;
        using (var key = Registry.CurrentUser.OpenSubKey(Key))
            direct = (int)key.GetValue("Direct") == 1;
        string app = Path.Combine(home, Client);
        string marker = Path.Combine(home, direct ? "github-build.txt" : "release.txt");
        string uninstaller = Path.Combine(home, Uninstaller);
        if (!File.Exists(uninstaller) || (File.Exists(app) && !File.Exists(marker)))
            throw new IOException("Unrecognized Rollbert installation.");
        if (File.Exists(app)) {
            using (File.Open(app, FileMode.Open, FileAccess.Read, FileShare.None)) {}
        }
        RemoveLink(desktop, home, direct);
        RemoveLink(menu, home, direct);
        if (!direct) {
            File.Delete(Path.Combine(home, "Launcher.exe"));
            File.Delete(Path.Combine(home, "update-error.txt"));
            if (File.Exists(marker)) {
                string[] fields = File.ReadAllText(marker).Trim().Split('|');
                uint build;
                if (fields.Length == 5 && uint.TryParse(fields[2], out build))
                    File.Delete(Path.Combine(home, "bg-names-" + build + ".json"));
            }
        }
        File.Delete(app);
        File.Delete(marker);
        CleanData(data, keepSettings, keepHistory);
        File.Delete(uninstaller);
        Registry.CurrentUser.DeleteSubKey(Key, false);
        DeleteIfEmpty(home);
    }
}
