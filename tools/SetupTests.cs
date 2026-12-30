using System;
using System.IO;
using System.Security.Cryptography;

class SetupTests {
    static string Hash(string file) {
        using (var sha = SHA256.Create())
            return BitConverter.ToString(sha.ComputeHash(File.ReadAllBytes(file))).Replace("-", "");
    }

    static int Main() {
        var root = Path.Combine(Path.GetTempPath(), "overlay-test-" + Guid.NewGuid().ToString("N"));
        var source = Path.Combine(root, "current");
        var home = Path.Combine(root, "installed");
        Directory.CreateDirectory(source);
        string exe = Path.Combine(source, "hs-bg-overlay.exe");
        string db = Path.Combine(source, "bg-names-42.json");
        string live = Path.Combine(home, Path.GetFileName(exe));
        string manifest = Path.Combine(source, "release.txt");
        try {
            File.WriteAllText(exe, "first");
            File.WriteAllText(db, "catalogue");
            string first = "0.2.0|1|42|" + Hash(exe) + "|" + Hash(db);
            File.WriteAllText(manifest, first);
            if (!Setup.Update(source, home) || File.ReadAllText(live) != "first") return 1;
            if (Setup.Update(source, home)) return 2;
            Setup.Install(source, home, root);
            if (!File.Exists(Path.Combine(root, "HS BG Overlay.lnk")) ||
                !File.Exists(Path.Combine(home, "Launcher.exe")) ||
                File.ReadAllText(Path.Combine(home, "source.txt")) != source) return 12;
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
            Console.WriteLine("PASS install, shortcut, repeat, corrupt release, locked exe, rollback after manifest lock, same-version update, rollback guard");
            return 0;
        } finally {
            Directory.Delete(root, true);
        }
    }
}
