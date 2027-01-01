using Microsoft.Win32;
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

// Setup can also package clients that do not implement --enable-power-log.
static class HearthstoneLogging {
    internal const string LimitCommand = "--remove-hearthstone-log-limit";
    const string Uninstall = @"Microsoft\Windows\CurrentVersion\Uninstall\Hearthstone";
    static readonly UTF8Encoding Utf8 = new UTF8Encoding(false, true);

    static bool IsGame(string directory) {
        return !String.IsNullOrWhiteSpace(directory) && directory.Length > 3 &&
            directory[1] == ':' && directory[2] == '\\' &&
            File.Exists(Path.Combine(directory, "Hearthstone.exe"));
    }

    // The elevated helper discovers the machine installation itself. It never takes a file path.
    internal static string GameDirectory() {
#if WIZARD_TESTS
        string test = Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"), "Test Hearthstone");
        return IsGame(test) ? test : null;
#else
        foreach (string root in new[] { @"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\", @"HKEY_LOCAL_MACHINE\SOFTWARE\" }) {
            string path = Registry.GetValue(root + Uninstall, "InstallLocation", null) as string;
            if (IsGame(path)) return path;
        }
        foreach (var folder in new[] { Environment.SpecialFolder.ProgramFilesX86, Environment.SpecialFolder.ProgramFiles }) {
            string path = Path.Combine(Environment.GetFolderPath(folder), "Hearthstone");
            if (IsGame(path)) return path;
        }
        return null;
#endif
    }

    // Keep unrelated sections, comments, BOM and line endings intact.
    static string Merge(string text, string section, string[] entries) {
        if (text.IndexOf('\0') >= 0) throw new InvalidDataException();
        string newline = text.Contains("\r\n") || !text.Contains("\n") ? "\r\n" : "\n";
        string bom = text.StartsWith("\uFEFF", StringComparison.Ordinal) ? "\uFEFF" : "";
        var lines = Regex.Split(text.Substring(bom.Length), @"(?<=\n)").ToList();
        var values = entries.Select(e => e.Split('=')).ToDictionary(e => e[0], e => e[1], StringComparer.OrdinalIgnoreCase);
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        int insert = -1;
        bool active = false;
        for (int i = 0; i < lines.Count; i++) {
            string line = lines[i];
            string content = line.Split(';', '#')[0].Trim();
            if (content.StartsWith("[")) {
                active = content.Equals("[" + section + "]", StringComparison.OrdinalIgnoreCase);
                if (active) {
                    if (insert >= 0) throw new InvalidDataException("Duplicate section");
                    insert = i + 1;
                }
                continue;
            }
            int equals = content.IndexOf('=');
            if (!active || equals < 0) continue;
            string key = content.Substring(0, equals).Trim();
            string expected;
            if (!values.TryGetValue(key, out expected)) continue;
            if (!seen.Add(key)) throw new InvalidDataException("Duplicate setting");
            string value = content.Substring(equals + 1).Trim();
            if (!value.Equals(expected, StringComparison.OrdinalIgnoreCase)) {
                int start = line.IndexOf('=') + 1;
                while (start < line.Length && (line[start] == ' ' || line[start] == '\t')) start++;
                lines[i] = line.Remove(start, value.Length).Insert(start, expected);
            }
        }
        var added = new List<string>();
        if (insert < 0) {
            insert = lines.Count;
            added.Add("[" + section + "]");
            if (section == "Power") added.AddRange(new[] { "ConsolePrinting=false", "ScreenPrinting=false" });
        }
        added.AddRange(entries.Where(e => !seen.Contains(e.Split('=')[0])));
        if (added.Count > 0) {
            string prefix = insert == lines.Count ? text.Substring(bom.Length) : lines[insert - 1];
            string separator = prefix.Length > 0 && !prefix.EndsWith("\n") ? newline : "";
            lines.Insert(insert, separator + String.Join(newline, added) + newline);
        }
        return bom + String.Concat(lines);
    }

    static bool Update(string path, string section, params string[] entries) {
        byte[] before = null;
        if (File.Exists(path)) {
            if ((File.GetAttributes(path) & FileAttributes.ReparsePoint) != 0) throw new InvalidDataException();
            before = File.ReadAllBytes(path);
        }
        string original = before == null ? "" : Utf8.GetString(before);
        string merged = Merge(original, section, entries);
        if (merged == original) return false;
        string name = path + ".rollbert-" + Guid.NewGuid().ToString("N");
        string temp = name + ".tmp";
        var file = new FileStream(temp, FileMode.CreateNew, FileAccess.Write);
        try {
            using (file)
            using (var writer = new StreamWriter(file, Utf8)) writer.Write(merged);
            if (before == null) File.Move(temp, path);
            else {
                if (!before.SequenceEqual(File.ReadAllBytes(path))) throw new IOException("Configuration changed");
                File.Replace(temp, path, name + ".bak");
            }
        } finally { File.Delete(temp); }
        return true;
    }

    static string PowerLogPath() {
        return Path.Combine(Environment.GetEnvironmentVariable("LOCALAPPDATA"), @"Blizzard\Hearthstone\log.config");
    }

    internal static bool PowerLogEnabled() {
        string path = PowerLogPath();
        if (!File.Exists(path)) return false;
        string text = Utf8.GetString(File.ReadAllBytes(path));
        // Use the same section and key rules as setup without writing to log.config.
        return Merge(text, "Power", new[] { "FilePrinting=true" }) == text;
    }

    internal static bool EnablePowerLog() {
        string path = PowerLogPath();
        Directory.CreateDirectory(Path.GetDirectoryName(path));
        return Update(path, "Power", "LogLevel=1", "FilePrinting=true", "Verbose=true");
    }

    static bool RemoveLimit(string folder) {
        return Update(Path.Combine(folder, "client.config"), "Log", "FileSizeLimit.Int=-1");
    }

    internal static int ElevatedMain() {
        try {
            string folder = GameDirectory();
            if (folder == null) return 1;
            RemoveLimit(folder);
            return 0;
        } catch (Exception) { return 1; }
    }

    internal static bool RemoveLimitWithConsent(string folder) {
        try { return RemoveLimit(folder); }
        catch (UnauthorizedAccessException) {
#if WIZARD_TESTS
            throw;
#else
            // Keep the per-user install and subsequent HUD launch unelevated.
            var info = new ProcessStartInfo(System.Windows.Forms.Application.ExecutablePath, LimitCommand) {
                UseShellExecute = true, Verb = "runas"
            };
            using (var helper = Process.Start(info)) {
                if (helper == null) throw;
                helper.WaitForExit();
                if (helper.ExitCode != 0) throw;
            }
            return true;
#endif
        }
    }
}
