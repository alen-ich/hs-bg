using System;
using System.Diagnostics;
using System.IO;
using System.Security.Cryptography;
using System.Threading;
using System.Windows.Forms;

[assembly: System.Reflection.AssemblyTitle("Rollbert")]
[assembly: System.Reflection.AssemblyProduct("Rollbert")]

// The desktop shortcut checks for updates before starting the client.
static class Setup {
    const string App = "hs-bg-overlay.exe";
    const string Manifest = "release.txt";
    static readonly string Home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "HS BG Overlay");

    static string Hash(string file) {
        using (var sha = SHA256.Create())
        using (var stream = File.OpenRead(file))
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
    }

    static void Replace(string staged, string dest, string backup = null) {
        if (File.Exists(dest)) File.Replace(staged, dest, backup);
        else File.Move(staged, dest);
    }

    static void Restore(string backup, string dest) {
        if (File.Exists(backup)) Replace(backup, dest);
        else File.Delete(dest);
    }

    static void Save(string dest, string text) {
        File.WriteAllText(dest + ".new", text);
        Replace(dest + ".new", dest);
    }

    internal static bool Update(string source, string home) {
        if (!Path.IsPathRooted(source) || new Uri(source).IsUnc ||
            new DriveInfo(Path.GetPathRoot(source)).DriveType != DriveType.Fixed)
            throw new InvalidDataException("Choose a trusted local release folder.");
        string remote = Path.Combine(source, Manifest);
        string local = Path.Combine(home, Manifest);
        string text = File.ReadAllText(remote);
        var info = text.Trim().Split('|');
        if (info.Length != 5) throw new InvalidDataException("Incomplete release.");
        var version = Version.Parse(info[0]);
        long stamp = long.Parse(info[1]);
        string cards = "bg-names-" + uint.Parse(info[2]) + ".json";
        string exe = Path.Combine(home, App);
        string db = Path.Combine(home, cards);
        if (File.Exists(local)) {
            var prior = File.ReadAllText(local);
            var old = prior.Trim().Split('|');
            var current = Version.Parse(old[0]);
            if (current > version || (current == version && long.Parse(old[1]) > stamp))
                throw new InvalidDataException("A newer version is installed.");
            if (prior == text && File.Exists(exe) && File.Exists(db)) return false;
        }
        Directory.CreateDirectory(home);
        string temp = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        string oldExe = Path.Combine(temp, "old.exe");
        string oldDb = Path.Combine(temp, "old.json");
        bool committed = false;
        try {
            string newExe = Path.Combine(temp, App);
            string newDb = Path.Combine(temp, cards);
            File.Copy(Path.Combine(source, App), newExe);
            File.Copy(Path.Combine(source, cards), newDb);
            if (Hash(newExe) != info[3] || Hash(newDb) != info[4])
                throw new InvalidDataException("Release checksum mismatch.");
            Replace(newExe, exe, oldExe);
            try {
                Replace(newDb, db, oldDb);
                try {
                    Save(local, text);
                } catch {
                    Restore(oldDb, db);
                    throw;
                }
            } catch {
                Restore(oldExe, exe);
                throw;
            }
            committed = true;
            return true;
        } finally {
            // Leave any recovery copies intact if Windows blocked rollback.
            if (committed || (!File.Exists(oldExe) && !File.Exists(oldDb)))
                Directory.Delete(temp, true);
        }
    }

    internal static void Install(string source, string home, string desktop) {
        string launcher = Path.Combine(home, "Launcher.exe");
        File.Copy(Application.ExecutablePath, launcher + ".new", true);
        Replace(launcher + ".new", launcher);
        string path = Path.Combine(home, "source.txt");
        if (source == null) File.Delete(path);
        else Save(path, source);
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        string shortcut = Path.Combine(desktop, "Rollbert.lnk");
        string legacy = Path.Combine(desktop, "HS BG Overlay.lnk");
        if (!File.Exists(shortcut) && File.Exists(legacy)) {
            dynamic old = shell.CreateShortcut(legacy);
            if (String.Equals(old.TargetPath, launcher, StringComparison.OrdinalIgnoreCase) && old.Arguments == "--run")
                File.Move(legacy, shortcut);
        }
        dynamic link = shell.CreateShortcut(shortcut);
        if (File.Exists(shortcut) && !String.Equals(link.TargetPath, launcher, StringComparison.OrdinalIgnoreCase))
            throw new IOException("Rollbert.lnk already points to another application.");
        link.TargetPath = launcher;
        link.Description = "Rollbert · Battlegrounds Companion";
        link.Arguments = "--run";
        link.WorkingDirectory = home;
        link.IconLocation = Path.Combine(home, App) + ",0";
        link.Save();
    }

    internal static void TryUpdate(string home, Func<string, bool> check) {
        try {
            check(home);
        } catch (Exception e) {
            if (!File.Exists(Path.Combine(home, App))) throw;
            try { File.WriteAllText(Path.Combine(home, "update-error.txt"), e.Message); }
            catch (IOException) {}
            catch (UnauthorizedAccessException) {}
        }
    }

    [STAThread]
    static int Main(string[] args) {
        try {
            bool owner;
            using (var mutex = new Mutex(true, @"Local\HS-BG-Overlay-Launcher", out owner)) {
                if (!owner) return 0;
                try { return Start(args); }
                finally { mutex.ReleaseMutex(); }
            }
        } catch (Exception e) {
            MessageBox.Show(e.Message, "Rollbert", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }

    static int Start(string[] args) {
        if (args.Length != 1 || args[0] != "--run") {
            string source = AppDomain.CurrentDomain.BaseDirectory;
            bool local = args.Length == 1 && args[0] == "--local";
            Update(source, Home);
            Install(local ? source : null, Home, Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory));
            MessageBox.Show("Готово! Откройте Rollbert с рабочего стола.\nПри запуске ярлык проверит обновления на GitHub.\n\nRollbert is installed. Launch it from the desktop for automatic GitHub updates.", "Rollbert");
            return 0;
        }
        if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(App)).Length > 0) {
            MessageBox.Show("Rollbert уже запущен. Откройте окно через Ctrl+Shift+M.\n\nRollbert is already running. Press Ctrl+Shift+M to open it.", "Rollbert");
            return 0;
        }
        var sourceFile = Path.Combine(Home, "source.txt");
        if (File.Exists(sourceFile))
            TryUpdate(Home, home => Update(File.ReadAllText(sourceFile), home));
        TryUpdate(Home, GitHubUpdate.Check);
        Process.Start(new ProcessStartInfo(Path.Combine(Home, App)) {WorkingDirectory = Home, UseShellExecute = false});
        return 0;
    }
}
