using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;

static class GitHubSetupTests {
    static void Install(string home, long build, string text, bool corrupt, Action<string> finish) {
        byte[] data = Encoding.UTF8.GetBytes(text);
        using (var sha = SHA256.Create())
        using (var input = new MemoryStream(data))
            GitHubSetup.Apply(home, input, build, corrupt ? "broken" :
                BitConverter.ToString(sha.ComputeHash(data)).Replace("-", ""), finish);
    }

    [STAThread]
    static int Main() {
        string home = Path.Combine(Path.GetTempPath(), Guid.NewGuid().ToString("N"));
        string exe = Path.Combine(home, GitHubSetup.App);
        string version = Path.Combine(home, "github-build.txt");
        try {
            Install(home, 1, "first", false, path => {});
            if (File.ReadAllText(exe) != "first") return 1;
            try { Install(home, 2, "second", true, path => {}); return 2; }
            catch (InvalidDataException) {}
            try { Install(home, 2, "second", false, path => { throw new IOException("launch failed"); }); return 3; }
            catch (IOException) {}
            if (File.ReadAllText(exe) != "first" || File.ReadAllText(version) != "1") return 4;
            Install(home, 2, "second", false, path => {});
            try { Install(home, 1, "first", false, path => {}); return 5; }
            catch (InvalidDataException) {}
            if (File.ReadAllText(exe) != "second" || File.ReadAllText(version) != "2") return 6;
            if (Environment.OSVersion.Platform == PlatformID.Win32NT) {
                GitHubSetup.Shortcut(home, exe);
                if (!File.Exists(Path.Combine(home,"HS BG Overlay.lnk"))) return 7;
            }
            Console.WriteLine("PASS initial install, corruption, rollback, upgrade, downgrade guard");
            return 0;
        } finally {
            if (Directory.Exists(home)) Directory.Delete(home, true);
        }
    }
}
