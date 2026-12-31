using System;
using System.IO;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text;
using System.Web.Script.Serialization;

class SetupTests {
    static string Hash(string file) {
        using (var sha = SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(File.ReadAllBytes(file))).Replace("-", "");
    }

    static void Require(bool success, string message) {
        if (!success) throw new Exception(message);
    }

    static void Add(ZipArchive zip, string name, string text) {
        using (var writer = new StreamWriter(zip.CreateEntry(name).Open()))
            writer.Write(text);
    }

    static void ReleaseTests(string root, string home) {
        string live = Path.Combine(home, "hs-bg-overlay.exe");
        string manifest = Path.Combine(home, "release.txt");
        string original = File.ReadAllText(manifest);
        string path = Path.Combine(root, "test.zip");
        string app = Path.Combine(root, "client");
        File.WriteAllText(app, "third");
        var next = "0.10.0|3|42|" + Hash(app) + "|" + Hash(Path.Combine(home, "bg-names-42.json"));
        using (var zip = new ZipArchive(File.Create(path), ZipArchiveMode.Create)) {
            Add(zip, "release.txt", next);
            Add(zip, "hs-bg-overlay.exe", "third");
            Add(zip, "bg-names-42.json", "second catalogue");
            Add(zip, "Setup.exe", "must not execute or install");
            Add(zip, "../escape.txt", "must not escape");
        }
        var asset = new GitHubUpdate.Asset {
            name = "HS-BG-Overlay-Windows-x64.zip", size = new FileInfo(path).Length,
            digest = "sha256:" + Hash(path).ToLowerInvariant(), state = "uploaded"
        };
        var release = new GitHubUpdate.Release {
            tag_name = "v0.10.0", prerelease = false, draft = false, assets = new[] {asset}
        };
        int downloads = 0;
        Func<string, int, int, byte[]> fetch = (url, limit, timeout) => {
            if (url == "https://api.github.com/repos/alen-ich/rollbert/releases/latest")
                return Encoding.UTF8.GetBytes(new JavaScriptSerializer().Serialize(release));
            Require(url == "https://github.com/alen-ich/rollbert/releases/download/" + release.tag_name + "/" + asset.name, "Unexpected URL");
            downloads++;
            return File.ReadAllBytes(path);
        };
        foreach (string tag in new[] {"v0.1.9", "v0.2.0", "v0.3.1-beta", "../0.3.1"}) {
            release.tag_name = tag;
            Require(!GitHubUpdate.Check(home, fetch), "Invalid upgrade " + tag);
        }
        release.tag_name = "v0.10.0";
        release.prerelease = true;
        Require(!GitHubUpdate.Check(home, fetch), "Prerelease installed");
        release.prerelease = false;
        release.draft = true;
        Require(!GitHubUpdate.Check(home, fetch), "Draft installed");
        release.draft = false;
        Action reject = () => {
            try { GitHubUpdate.Check(home, fetch); throw new Exception("Accepted a bad update"); }
            catch (InvalidDataException) {}
            Require(File.ReadAllText(manifest) == original && File.ReadAllText(live) == "second", "Damaged installed client");
        };
        string digest = asset.digest;
        asset.digest = null;
        reject();
        asset.digest = "sha256:" + new string('0', 64);
        asset.state = "starter";
        reject();
        asset.state = "uploaded";
        Require(downloads == 0, "Unnecessary download");
        reject();
        asset.digest = digest;
        asset.size++;
        reject();
        asset.size--;
        release.tag_name = "v0.11.0";
        reject();
        release.tag_name = "v0.10.0";
        string legacySource = Path.Combine(home, "source.txt");
        string localBuild = Path.Combine(root, "current");
        File.WriteAllText(legacySource, localBuild);
        // Even a valid newer local build must be ignored, including when GitHub is offline.
        string localExe = Path.Combine(localBuild, "hs-bg-overlay.exe");
        File.WriteAllText(localExe, "local build");
        File.WriteAllText(Path.Combine(localBuild, "release.txt"),
            "9.0.0|4|42|" + Hash(localExe) + "|" + Hash(Path.Combine(localBuild, "bg-names-42.json")));
        Setup.TryUpdate(home, (url, limit, timeout) => { throw new IOException("Offline"); });
        Require(File.ReadAllText(live) == "second", "Offline fallback failed");
        Require(File.ReadAllText(Path.Combine(home, "update-error.txt")) == "Offline", "GitHub failure was not recorded");
        string launcher = Path.Combine(home, "Launcher.exe");
        string previous = Hash(launcher);
        Setup.TryUpdate(home, fetch);
        Require(File.ReadAllText(live) == "third" && File.ReadAllText(manifest) == next, "Wrong release installed");
        Require(!File.Exists(Path.Combine(home, "escape.txt")) && previous == Hash(launcher), "Unexpected file installed");
        Require(!GitHubUpdate.Check(home, fetch) && downloads == 4, "Duplicate download");
        Setup.Install(home, root);
        Require(!File.Exists(legacySource), "Reinstall retained a legacy update source");
        Console.WriteLine("PASS GitHub version, metadata, ZIP, digest, offline fallback, isolated install, repeat");
    }

    static int Main(string[] args) {
        var root = Path.Combine(Path.GetTempPath(), "overlay-test-" + Guid.NewGuid().ToString("N"));
        var source = Path.Combine(root, "current");
        var home = Path.Combine(root, "installed");
        Directory.CreateDirectory(source);
        string exe = Path.Combine(source, "hs-bg-overlay.exe");
        string db = Path.Combine(source, "bg-names-42.json");
        string live = Path.Combine(home, Path.GetFileName(exe));
        string manifest = Path.Combine(source, "release.txt");
        try {
            if (args.Length == 2 && args[0] == "--live") {
                Directory.CreateDirectory(home);
                string installed = Path.Combine(home, "release.txt");
                File.WriteAllText(installed, "0.0.0|1|1||");
                Require(GitHubUpdate.Check(home), "Expected a newer GitHub release");
                Require(File.ReadAllText(installed).Split('|')[0] == args[1], "Unexpected version");
                Require(!GitHubUpdate.Check(home), "Repeat update");
                Console.WriteLine("PASS live GitHub download, verification, install and repeat " + args[1] + " " + Hash(live));
                return 0;
            }
            File.WriteAllText(exe, "first");
            File.WriteAllText(db, "catalogue");
            string first = "0.2.0|1|42|" + Hash(exe) + "|" + Hash(db);
            File.WriteAllText(manifest, first);
            if (!Setup.Update(source, home) || File.ReadAllText(live) != "first") return 1;
            if (Setup.Update(source, home)) return 2;
            File.WriteAllText(Path.Combine(home, "source.txt"), source);
            Setup.Install(home, root);
            string shortcut = Path.Combine(root, "Rollbert.lnk");
            string legacy = Path.Combine(root, "HS BG Overlay.lnk");
            if (!File.Exists(shortcut) ||
                !File.Exists(Path.Combine(home, "Launcher.exe")) ||
                File.Exists(Path.Combine(home, "source.txt"))) return 12;
            File.Move(shortcut, legacy);
            Setup.Install(home, root);
            Require(File.Exists(shortcut) && !File.Exists(legacy), "Legacy shortcut was not migrated");
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
            dynamic link = shell.CreateShortcut(shortcut);
            Require(String.Equals(link.TargetPath, Path.Combine(home, "Launcher.exe"), StringComparison.OrdinalIgnoreCase) && link.Arguments == "--run",
                "Rollbert shortcut must use the launcher");
            File.Move(shortcut, legacy);
            dynamic other = shell.CreateShortcut(legacy);
            other.TargetPath = exe;
            other.Save();
            Setup.Install(home, root);
            Require(File.Exists(shortcut) && File.Exists(legacy), "Unrelated shortcut was moved");
            File.WriteAllText(exe, "second");
            File.WriteAllText(manifest, first.Replace("|1|","|2|"));
            try {
                Setup.Update(source, home);
                return 3;
            } catch (InvalidDataException) {}
            if (File.ReadAllText(live) != "first") return 4;
            File.WriteAllText(db, "second catalogue");
            File.WriteAllText(manifest, "0.2.0|2|42|" + Hash(exe) + "|" + Hash(db));
            using (var locked = File.Open(live, FileMode.Open, FileAccess.Read, FileShare.Read)) {
                try { Setup.Update(source, home); return 7; }
                catch (IOException) {}
                if (File.ReadAllText(Path.Combine(home, Path.GetFileName(db))) != "catalogue") return 8;
            }
            using (var locked = File.Open(Path.Combine(home, "release.txt"), FileMode.Open, FileAccess.Read, FileShare.Read)) {
                try { Setup.Update(source, home); return 9; }
                catch (IOException) {}
                if (File.ReadAllText(live) != "first" || File.ReadAllText(Path.Combine(home, Path.GetFileName(db))) != "catalogue") return 10;
            }
            if (!Setup.Update(source, home) || File.ReadAllText(live) != "second") return 5;
            File.WriteAllText(manifest, first);
            try { Setup.Update(source, home); return 6; }
            catch (InvalidDataException) {}
            if (File.ReadAllText(live) != "second") return 11;
            ReleaseTests(root, home);
            Console.WriteLine("PASS install, shortcut, repeat, corrupt release, locked exe, rollback after manifest lock, same-version update, rollback guard");
            return 0;
        } finally {
            Directory.Delete(root, true);
        }
    }
}
