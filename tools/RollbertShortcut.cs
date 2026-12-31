using System;
using System.IO;

static class RollbertShortcut {
    static bool IsOurs(dynamic link, string launcher, string client) {
        return (String.Equals(link.TargetPath, launcher, StringComparison.OrdinalIgnoreCase) && link.Arguments == "--run")
            || (String.Equals(link.TargetPath, client, StringComparison.OrdinalIgnoreCase) && link.Arguments == "");
    }

    internal static void Install(string desktop, string home, bool automatic, Action start) {
        string launcher = Path.Combine(home, "Launcher.exe");
        string client = Path.Combine(home, "GitHub", "hs-bg-overlay.exe");
        string path = Path.Combine(desktop, "Rollbert.lnk");
        string legacy = Path.Combine(desktop, "HS BG Overlay.lnk");
        dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
        dynamic link = shell.CreateShortcut(path);
        if (File.Exists(path) && !IsOurs(link, launcher, client))
            throw new IOException("Rollbert.lnk already points to another application.");
        byte[] previous = File.Exists(path) ? File.ReadAllBytes(path) : null;
        bool migrate = !File.Exists(path) && File.Exists(legacy) && IsOurs(shell.CreateShortcut(legacy), launcher, client);
        try {
            link.TargetPath = automatic ? launcher : client;
            link.Description = "Rollbert · Battlegrounds Companion";
            link.Arguments = automatic ? "--run" : "";
            link.WorkingDirectory = automatic ? home : Path.GetDirectoryName(client);
            link.IconLocation = (automatic ? Path.Combine(home, "hs-bg-overlay.exe") : client) + ",0";
            link.Save();
            if (start != null) start();
        } catch {
            if (previous == null) File.Delete(path);
            else File.WriteAllBytes(path, previous);
            throw;
        }
        if (migrate) {
            try { File.Delete(legacy); }
            catch (IOException) {}
            catch (UnauthorizedAccessException) {}
        }
    }
}
