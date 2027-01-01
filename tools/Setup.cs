using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Threading;
using System.Windows.Forms;

[assembly: System.Reflection.AssemblyTitle("Rollbert")]
[assembly: System.Reflection.AssemblyProduct("Rollbert")]

// The desktop shortcut checks for updates before starting the client.
static class Setup {
    internal const string App = "hs-bg-overlay.exe";
    const string Manifest = "release.txt";
    internal static readonly string Home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Rollbert");

    internal enum Logging { Skipped, Ready, Changed, Failed }

    internal static Logging ConfigurePowerLog(string home) {
        // Use the same backup and merge logic as the Match tab, without opening the HUD.
        try {
            var info = new ProcessStartInfo(Path.Combine(home, App), "--enable-power-log") {
                WorkingDirectory = home, UseShellExecute = false, CreateNoWindow = true
            };
            using (var client = Process.Start(info)) {
                if (client == null || !client.WaitForExit(10000)) return Logging.Failed;
                switch (client.ExitCode) {
                    case 0: return Logging.Ready;
                    case 10: return Logging.Changed;
                    default: return Logging.Failed;
                }
            }
        } catch (System.ComponentModel.Win32Exception) { return Logging.Failed; }
        catch (InvalidOperationException) { return Logging.Failed; }
        catch (IOException) { return Logging.Failed; }
        catch (UnauthorizedAccessException) { return Logging.Failed; }
    }

    internal static string LoggingMessage(Logging result, bool ru) {
        switch (result) {
            case Logging.Changed:
                return ru ? "Запись Power.log включена. Если Hearthstone уже открыт, полностью закройте игру после партии и запустите заново."
                    : "Power.log enabled. If Hearthstone is running, quit and restart the game after your match.";
            case Logging.Ready:
                return ru ? "Запись Power.log уже включена." : "Power.log is already enabled.";
            case Logging.Failed:
                return ru ? "Не удалось включить Power.log. Откройте вкладку «Матч» в Rollbert и проверьте настройки журнала."
                    : "Could not enable Power.log. Open Match in Rollbert to check game logging.";
            default: return "";
        }
    }

    internal static string Hash(string file) {
        using (var sha = SHA256.Create())
        using (var stream = File.OpenRead(file))
            return BitConverter.ToString(sha.ComputeHash(stream)).Replace("-", "");
    }

    internal static void Replace(string staged, string dest, string backup = null) {
        if (File.Exists(dest)) File.Replace(staged, dest, backup);
        else File.Move(staged, dest);
    }

    internal static void Restore(string backup, string dest) {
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

    internal static void WriteResource(Assembly assembly, string stage, string resource, string name) {
        using (var input = assembly.GetManifestResourceStream(resource)) {
            if (input == null || input.Length == 0) throw new InvalidDataException("Missing " + resource);
            using (var output = new FileStream(Path.Combine(stage, name), FileMode.CreateNew))
                input.CopyTo(output);
        }
    }

    internal static void InstallBundle(Assembly assembly, string home, string desktop) {
        string stage = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        try {
            WriteResource(assembly, stage, Manifest, Manifest);
            var fields = File.ReadAllText(Path.Combine(stage, Manifest)).Trim().Split('|');
            uint catalogue;
            if (fields.Length != 5 || fields[0] != assembly.GetName().Version.ToString(3) ||
                !uint.TryParse(fields[2], out catalogue))
                throw new InvalidDataException("Invalid installer manifest.");
            WriteResource(assembly, stage, App, App);
            WriteResource(assembly, stage, "cards.json", "bg-names-" + catalogue + ".json");
            WriteResource(assembly, stage, "Launcher.exe", "Launcher.exe");
            Update(stage, home);
            Install(home, desktop, Path.Combine(stage, "Launcher.exe"));
        } finally {
            Directory.Delete(stage, true);
        }
    }

    internal static void Install(string home, string desktop, string source = null) {
        string launcher = Path.Combine(home, "Launcher.exe");
        File.Copy(source ?? Application.ExecutablePath, launcher + ".new", true);
        Replace(launcher + ".new", launcher);
        // Older development installs remembered a directory for automatic updates.
        File.Delete(Path.Combine(home, "source.txt"));
        if (desktop == null) return;
        RollbertShortcut.Install(desktop, home, true, null);
    }

    internal static void TryUpdate(string home, Func<string, int, int, byte[]> fetch = null) {
        try {
            GitHubUpdate.Check(home, fetch);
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
        if (args.Length == 0) {
            Update(AppDomain.CurrentDomain.BaseDirectory, Home);
            Install(Home, Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory));
            MessageBox.Show("Готово! Откройте Rollbert с рабочего стола.\nПри запуске ярлык проверит обновления на GitHub.\n\nRollbert is installed. Launch it from the desktop for automatic GitHub updates.", "Rollbert");
            return 0;
        }
        if (args.Length != 1 || args[0] != "--run")
            throw new ArgumentException("Run Setup.exe without arguments to install. Use the desktop shortcut to launch.");
        if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(App)).Length > 0) {
            MessageBox.Show("Rollbert уже запущен. Откройте окно через Ctrl+Shift+M.\n\nRollbert is already running. Press Ctrl+Shift+M to open it.", "Rollbert");
            return 0;
        }
        string folder = AppDomain.CurrentDomain.BaseDirectory;
        TryUpdate(folder);
        Process.Start(new ProcessStartInfo(Path.Combine(folder, App)) {WorkingDirectory = folder, UseShellExecute = false});
        return 0;
    }
}
