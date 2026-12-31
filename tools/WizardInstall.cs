using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;

sealed class WizardInstall {
    readonly Assembly bundle;
    internal readonly bool Direct;
    internal readonly string Version;
    internal readonly string DefaultFolder;
    internal readonly string Size;
    internal string Target { get { return Direct ? Setup.App : "Launcher.exe"; } }
    internal string Arguments { get { return Direct ? "" : "--run"; } }

    internal WizardInstall(Assembly assembly) {
        bundle = assembly;
        Version = assembly.GetName().Version.ToString(3);
        Direct = assembly.GetManifestResourceInfo("Launcher.exe") == null;
        DefaultFolder = Setup.Home;
        long bytes = 0;
        foreach (string name in new[] {Setup.App, "Launcher.exe", "cards.json"})
            using (var file = assembly.GetManifestResourceStream(name))
                if (file != null) bytes += file.Length;
        Size = Math.Ceiling(bytes / 1048576.0).ToString();
    }

    internal string Validate(string path, bool ru) {
        path = path.Trim();
        if (path.Length < 4 || path.Length > 200 || path[1] != ':' || path[2] != '\\' ||
            new DriveInfo(path.Substring(0, 3)).DriveType != DriveType.Fixed)
            throw new IOException(ru ? "Выберите папку на локальном диске." : "Choose a folder on a local drive.");
        string home = Path.GetFullPath(path).TrimEnd('\\');
        if (home.Length <= 3 || File.Exists(home))
            throw new IOException(ru ? "Укажите папку приложения." : "Choose an application folder.");
        if (Directory.Exists(home)) {
            string marker = Path.Combine(home, Direct ? "github-build.txt" : "release.txt");
            if (!File.Exists(marker) && Directory.GetFileSystemEntries(home).Length != 0)
                throw new IOException(ru ? "Выберите пустую папку или папку этой версии Rollbert." :
                    "Select an empty folder or an existing installation of this edition of Rollbert.");
            if (File.Exists(marker) && !File.Exists(Path.Combine(home, Setup.App)))
                throw new IOException(ru ? "Установка не распознана. Выберите пустую папку." :
                    "Unknown installation. Choose an empty folder.");
        }
        return home;
    }

    void InstallDirect(string home, Action shortcuts) {
        string exe = Path.Combine(home, Setup.App);
        string stamp = Path.Combine(home, "github-build.txt");
        string[] data;
        using (var reader = new StreamReader(bundle.GetManifestResourceStream("release.txt")))
            data = reader.ReadToEnd().Trim().Split('|');
        long build;
        if (data.Length != 2 || !long.TryParse(data[0], out build) || build <= 0)
            throw new InvalidDataException("Invalid Rollbert build.");
        if (File.Exists(stamp) && long.Parse(File.ReadAllText(stamp)) > build)
            throw new InvalidDataException("Уже установлена более новая версия Rollbert. / A newer version is installed.");
        string stage = Path.Combine(home, Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(stage);
        string previous = Path.Combine(stage, "previous.exe");
        string oldStamp = Path.Combine(stage, "previous.txt");
        bool done = false;
        try {
            Setup.WriteResource(bundle, stage, Setup.App, Setup.App);
            string app = Path.Combine(stage, Setup.App);
            if (Setup.Hash(app) != data[1]) throw new InvalidDataException("Rollbert SHA-256 mismatch.");
            string number = Path.Combine(stage, "build.txt");
            File.WriteAllText(number, data[0]);
            Setup.Replace(app, exe, previous);
            try {
                Setup.Replace(number, stamp, oldStamp);
                try { shortcuts(); }
                catch { Setup.Restore(oldStamp, stamp); throw; }
            } catch { Setup.Restore(previous, exe); throw; }
            done = true;
        } finally {
            if (done || (!File.Exists(previous) && !File.Exists(oldStamp)))
                Directory.Delete(stage, true);
        }
    }

    internal void Apply(string folder, string desktop, string menu, bool ru) {
        string home = Validate(folder, ru);
        var links = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        foreach (string path in new[] {desktop, menu}) {
            if (path == null) continue;
            if (String.IsNullOrWhiteSpace(path)) throw new DirectoryNotFoundException();
            string file = Path.Combine(path, "Rollbert.lnk");
            if (File.Exists(file)) {
                dynamic link = shell.CreateShortcut(file);
                string target = link.TargetPath;
                string legacy = Path.Combine(Path.GetDirectoryName(DefaultFolder), "HS BG Overlay");
                bool ours = ((String.Equals(target, Path.Combine(home, Target), StringComparison.OrdinalIgnoreCase) ||
                    String.Equals(target, Path.Combine(DefaultFolder, Target), StringComparison.OrdinalIgnoreCase) ||
                    InstalledApp.Same(Path.GetDirectoryName(target), InstalledApp.RegisteredFolder()) &&
                    InstalledApp.Same(Path.GetFileName(target), Target))
                    && link.Arguments == Arguments) ||
                    (String.Equals(target, Path.Combine(legacy, "GitHub", Setup.App), StringComparison.OrdinalIgnoreCase)
                    && link.Arguments == "") ||
                    (String.Equals(target, Path.Combine(legacy, "Launcher.exe"), StringComparison.OrdinalIgnoreCase)
                    && link.Arguments == "--run");
                if (!ours) throw new IOException(ru ? "Ярлык Rollbert уже занят. Снимите флажок для этого ярлыка или переименуйте его.\n" + file :
                    "Shortcut in use. Uncheck it or rename the existing shortcut.\n" + file);
            }
            links[file] = File.Exists(file) ? File.ReadAllBytes(file) : null;
        }
        Action createLinks = delegate {
            var touched = new List<string>();
            try {
                foreach (var file in links.Keys) {
                    Directory.CreateDirectory(Path.GetDirectoryName(file));
                    dynamic link = shell.CreateShortcut(file);
                    link.TargetPath = Path.Combine(home, Target);
                    link.Arguments = Arguments;
                    link.WorkingDirectory = home;
                    link.Description = "Rollbert";
                    link.IconLocation = Path.Combine(home, Setup.App) + ",0";
                    touched.Add(file);
                    link.Save();
                }
                InstalledApp.Register(bundle, home, Direct);
            } catch {
                foreach (string file in touched) {
                    if (links[file] == null) File.Delete(file);
                    else File.WriteAllBytes(file, links[file]);
                }
                throw;
            }
        };
        if (Direct) InstallDirect(home, createLinks);
        else {
            Setup.InstallBundle(bundle, home, null);
            createLinks();
        }
    }
}
