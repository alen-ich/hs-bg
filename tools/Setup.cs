using System;
using System.Diagnostics;
using System.IO;
using System.Security.Cryptography;
using System.Windows.Forms;

// The desktop shortcut always opens the installed launcher. Its source is
// the local folder explicitly chosen by running Setup.exe there.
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
        Save(Path.Combine(home, "source.txt"), source);
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link = shell.CreateShortcut(Path.Combine(desktop, "HS BG Overlay.lnk"));
        link.TargetPath = launcher;
        link.Arguments = "--run";
        link.WorkingDirectory = home;
        link.IconLocation = Path.Combine(home, App) + ",0";
        link.Save();
    }

    [STAThread]
    static int Main(string[] args) {
        try {
            bool run = args.Length == 1 && args[0] == "--run";
            string exe = Path.Combine(Home, App);
            if (!run) {
                string source = AppDomain.CurrentDomain.BaseDirectory;
                Update(source, Home);
                Install(source, Home, Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory));
                MessageBox.Show("Готово. Запускайте HS BG Overlay с рабочего стола.\nПри запуске обновления будут загружаться из " + source, "HS BG Overlay");
                return 0;
            }
            if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(App)).Length > 0) {
                MessageBox.Show("Оверлей уже запущен. Откройте окно через Ctrl+Shift+M.", "HS BG Overlay");
                return 0;
            }
            try {
                Update(File.ReadAllText(Path.Combine(Home, "source.txt")), Home);
            } catch (Exception e) {
                if (!File.Exists(exe)) throw;
                try { File.WriteAllText(Path.Combine(Home, "update-error.txt"), e.Message); }
                catch (IOException) {}
                catch (UnauthorizedAccessException) {}
            }
            Process.Start(new ProcessStartInfo(exe) {WorkingDirectory = Home, UseShellExecute = false});
            return 0;
        } catch (Exception e) {
            MessageBox.Show(e.Message, "HS BG Overlay", MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
