// Windows .NET Framework installer for the GitHub channel. The launcher used by
// tools/publish.ps1 remains independent and cannot overwrite this executable.
using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.Cryptography;
using System.Windows.Forms;

static class GitHubSetup {
    internal const string App = "hs-bg-overlay.exe";
    const string Name = "HS BG Overlay";

    static void Swap(string source, string target, string backup) {
        if (File.Exists(target)) File.Replace(source, target, backup);
        else File.Move(source, target);
    }

    static void Undo(string target, string backup) {
        if (File.Exists(backup)) File.Replace(backup, target, null);
        else File.Delete(target);
    }

    internal static void Apply(string home, Stream payload, long build, string digest, Action<string> finish) {
        Directory.CreateDirectory(home);
        string version = Path.Combine(home, "github-build.txt");
        if (build <= 0 || (File.Exists(version) && long.Parse(File.ReadAllText(version)) > build))
            throw new InvalidDataException("A newer version is already installed.");
        string exe = Path.Combine(home, App);
        string temp = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(temp);
        string staged = Path.Combine(temp, App);
        string stamp = Path.Combine(temp, "build.txt");
        string oldApp = Path.Combine(temp, "previous.exe");
        string oldStamp = Path.Combine(temp, "previous.txt");
        bool done = false;
        try {
            using (var file = File.Create(staged)) payload.CopyTo(file);
            using (var sha = SHA256.Create())
            using (var file = File.OpenRead(staged)) {
                if (file.Length == 0 || BitConverter.ToString(sha.ComputeHash(file)).Replace("-", "") != digest)
                    throw new InvalidDataException("Invalid embedded application.");
            }
            File.WriteAllText(stamp, build.ToString());
            Swap(staged, exe, oldApp);
            try {
                Swap(stamp, version, oldStamp);
                try {
                    finish(exe);
                } catch {
                    Undo(version, oldStamp);
                    throw;
                }
            } catch {
                Undo(exe, oldApp);
                throw;
            }
            done = true;
        } finally {
            // Keep any backups if Windows denied a rollback.
            if (done || (!File.Exists(oldApp) && !File.Exists(oldStamp))) {
                try { Directory.Delete(temp, true); }
                catch (IOException) {}
                catch (UnauthorizedAccessException) {}
            }
        }
    }

    internal static void Shortcut(string desktop, string exe) {
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link = shell.CreateShortcut(Path.Combine(desktop, Name + ".lnk"));
        link.TargetPath = exe;
        link.Arguments = "";
        link.WorkingDirectory = Path.GetDirectoryName(exe);
        link.IconLocation = exe + ",0";
        link.Save();
    }

    // Preserve a legacy launcher link
    // if the first start of the GitHub build fails.
    static void Start(string exe) {
        string desktop = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory);
        string path = Path.Combine(desktop, Name + ".lnk");
        byte[] previous = File.Exists(path) ? File.ReadAllBytes(path) : null;
        try {
            Shortcut(desktop, exe);
            using (var child = Process.Start(new ProcessStartInfo(exe) {
                WorkingDirectory = Path.GetDirectoryName(exe), UseShellExecute = false
            })) {
                if (child.WaitForExit(2000) && child.ExitCode != 0)
                    throw new IOException("The updated application failed to start.");
            }
        } catch {
            if (previous == null) File.Delete(path);
            else File.WriteAllBytes(path, previous);
            throw;
        }
    }

    static void WaitForExit(int pid) {
        Process owner;
        try { owner = Process.GetProcessById(pid); }
        catch (ArgumentException) { return; } // Already exited.
        using (owner) {
            if (!owner.WaitForExit(30000)) throw new TimeoutException("Close HS BG Overlay and retry.");
        }
    }

    [STAThread]
    static int Main(string[] args) {
        try {
            if (args.Length == 2 && args[0] == "--update") WaitForExit(int.Parse(args[1]));
            else if (args.Length != 0) throw new ArgumentException("Invalid installer arguments.");
            using (var mutex = new System.Threading.Mutex(false, @"Local\HSBGOverlayGitHubSetup")) {
                if (!mutex.WaitOne(0)) throw new IOException("Setup is already running.");
                if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(App)).Length > 0)
                    throw new IOException("Закройте HS BG Overlay через Ctrl+Shift+Q и повторите установку.");
                string home = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                    "Programs", Name, "GitHub");
                var assembly = Assembly.GetExecutingAssembly();
                using (var reader = new StreamReader(assembly.GetManifestResourceStream("release.txt")))
                using (var payload = assembly.GetManifestResourceStream(App)) {
                    string[] data = reader.ReadToEnd().Trim().Split('|');
                    Apply(home, payload, long.Parse(data[0]), data[1], Start);
                }
            }
            return 0;
        } catch (Exception e) {
            MessageBox.Show(e.Message, Name, MessageBoxButtons.OK, MessageBoxIcon.Error);
            return 1;
        }
    }
}
