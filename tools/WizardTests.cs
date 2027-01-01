using System;
using System.Collections.Generic;
using System.IO;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;
using Microsoft.Win32;

static class WizardTests {
    static void Require(bool ok, string message) {
        if (!ok) throw new Exception(message);
    }

    static void Preview(Window window, string filename) {
        var content = (FrameworkElement)window.Content;
        content.Measure(new Size(610, Double.PositiveInfinity));
        var size = new Size(610, Math.Ceiling(content.DesiredSize.Height));
        content.Arrange(new Rect(size));
        content.UpdateLayout();
        var image = new RenderTargetBitmap(610, (int)size.Height, 96, 96, PixelFormats.Pbgra32);
        image.Render(content);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(image));
        using (var file = File.Create(filename)) encoder.Save(file);
    }

    [STAThread]
    static int Main(string[] args) {
        string root = Path.Combine(Path.GetTempPath(), "rollbert-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(root);
        try {
            // WIZARD_TESTS resolves both files inside this disposable profile.
            string profile = Path.Combine(root, "game profile");
            Environment.SetEnvironmentVariable("LOCALAPPDATA", profile);
            string config = Path.Combine(profile, @"Blizzard\Hearthstone\log.config");
            string game = Path.Combine(profile, "Test Hearthstone");
            Directory.CreateDirectory(game);
            File.WriteAllText(Path.Combine(game, "Hearthstone.exe"), "");
            string clientConfig = Path.Combine(game, "client.config");
            var assembly = Assembly.Load(File.ReadAllBytes(args[0]));
            var install = new WizardInstall(assembly);
            string home = Path.Combine(root, "Rollbert Тест 測試");
            string desktop = Path.Combine(root, "Desktop");
            string menu = Path.Combine(root, "Menu");
            string work = Path.GetDirectoryName(args[0]);
            Require(WizardView.Russian(new System.Globalization.CultureInfo("ru-RU")) &&
                !WizardView.Russian(new System.Globalization.CultureInfo("en-US")) &&
                !WizardView.Russian(new System.Globalization.CultureInfo("de-DE")), "Wrong setup language");
            var automatic = new Wizard(assembly);
            Require(automatic.View.Title == (WizardView.Russian(System.Globalization.CultureInfo.CurrentUICulture) ?
                "Установка Rollbert" : "Rollbert Setup"), "Setup ignored the Windows language");
            automatic.View.Close();
            var wizard = new Wizard(assembly, true);
            Require(wizard.Item<TextBox>("Folder").Text == Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Rollbert"),
                "Unexpected installation folder");
            wizard.Item<TextBox>("Folder").Text = @"C:\Users\Player\AppData\Local\Programs\Rollbert";
            Preview(wizard.View, Path.Combine(work, "options.png"));
            wizard.Item<TextBox>("Folder").Text = home;
            wizard.Item<CheckBox>("Menu").IsChecked = false;
            wizard.Advance();
            Require(wizard.Item<StackPanel>("Review").Visibility == Visibility.Visible, "Review not shown");
            Require(wizard.Item<CheckBox>("PowerLog").IsChecked == true &&
                wizard.Item<TextBlock>("Note").Text.Contains("автообновлениях"), "Power.log must default on");
            Preview(wizard.View, Path.Combine(work, "review.png"));
            wizard.Item<Button>("Back").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            wizard.Item<Button>("Lang").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Require(wizard.Item<TextBox>("Folder").Text == home && wizard.Item<CheckBox>("Menu").IsChecked == false, "Lost options");
            Require(!Directory.Exists(home) && !File.Exists(config) && !File.Exists(clientConfig), "Navigation changed files");
            wizard.Item<CheckBox>("PowerLog").IsChecked = false;
            wizard.Advance();
            Require(!wizard.Item<TextBlock>("Note").Text.Contains("Power.log"), "Ignoring Power.log opt-out");
            wizard.Item<Button>("Back").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            wizard.Item<CheckBox>("PowerLog").IsChecked = true;
            wizard.Item<CheckBox>("Desktop").IsChecked = false;
            wizard.Item<CheckBox>("Launch").IsChecked = false;
            wizard.Advance();
            FinishInstall(wizard);
            Require(InstalledApp.PowerLogChoice() == true && File.Exists(config) &&
                wizard.Item<TextBlock>("LoggingResult").Text.Contains("without a size limit") &&
                File.ReadAllText(clientConfig) == "[Log]\r\nFileSizeLimit.Int=-1\r\n",
                "Installation did not configure Power.log before Finish");
            Preview(wizard.View, Path.Combine(work, "complete.png"));
            wizard.Advance();
            TestLogging(config, clientConfig);
            File.Delete(config);
            File.Delete(clientConfig);
            var optOut = new Wizard(assembly);
            optOut.Item<TextBox>("Folder").Text = home;
            foreach (string name in new[] {"Desktop", "Menu", "Launch", "PowerLog"})
                optOut.Item<CheckBox>(name).IsChecked = false;
            optOut.Advance();
            FinishInstall(optOut);
            Require(InstalledApp.PowerLogChoice() == false && !File.Exists(config) && !File.Exists(clientConfig),
                "Opt-out changed logging or was not saved");
            optOut.Advance();
            var reinstall = new Wizard(assembly);
            Require(reinstall.Item<CheckBox>("PowerLog").IsChecked == false, "Forgot logging opt-out");
            reinstall.View.Close();
            string app = Path.Combine(home, Setup.App);
            string digest = Setup.Hash(Path.Combine(args[1], Setup.App));
            Require(Setup.Hash(app) == digest && !Directory.Exists(desktop) && !Directory.Exists(menu), "First install");
            install.Apply(home, desktop, menu, true);
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
            foreach (string folder in new[] {desktop, menu}) {
                var link = new WizardShortcut(Path.Combine(folder, "Rollbert.lnk"));
                Require(String.Equals(link.TargetPath, Path.Combine(home, install.Target), StringComparison.OrdinalIgnoreCase)
                    && link.Arguments == install.Arguments, "Wrong shortcut");
            }
            string existing = Path.Combine(desktop, "Rollbert.lnk");
            string before = Setup.Hash(existing);
            install.Apply(home, null, menu, false);
            Require(Setup.Hash(existing) == before, "Unchecked shortcut changed");
            dynamic other = shell.CreateShortcut(existing);
            string legacy = Path.Combine(Path.GetDirectoryName(install.DefaultFolder), "HS BG Overlay");
            foreach (bool direct in new[] { true, false }) {
                other.TargetPath = direct ? Path.Combine(legacy, "GitHub", Setup.App) : Path.Combine(legacy, "Launcher.exe");
                other.Arguments = direct ? "" : "--run";
                other.Save();
                install.Apply(home, desktop, null, true);
                Require(String.Equals(new WizardShortcut(existing).TargetPath, Path.Combine(home, install.Target),
                    StringComparison.OrdinalIgnoreCase), "Legacy shortcut was not migrated");
            }
            other.TargetPath = Path.Combine(root, "unrelated.exe");
            other.Save();
            try { install.Apply(home, desktop, null, true); return 2; } catch (IOException) {}
            try { install.Apply(root, null, null, true); return 3; } catch (IOException) {}
            if (install.Direct) {
                TestRestartUpdate(install, home, digest, config, clientConfig, existing);
                File.WriteAllText(Path.Combine(home, "github-build.txt"), "999999999");
                try { install.Apply(home, null, null, true); return 4; } catch (InvalidDataException) {}
            } else {
                string cards = "bg-names-" + File.ReadAllText(Path.Combine(args[1], "release.txt")).Split('|')[2] + ".json";
                Require(Setup.Hash(Path.Combine(home, cards)) == Setup.Hash(Path.Combine(args[1], cards)), "Wrong catalogue");
                Require(Setup.Hash(Path.Combine(home, "Launcher.exe")) == Setup.Hash(Path.Combine(args[1], "Setup.exe")), "Wrong launcher");
            }
            Require(Setup.Hash(app) == digest && Directory.GetDirectories(home).Length == 0, "Install damaged");
            Console.WriteLine("PASS wizard " + install.Version + ", navigation, custom folder, shortcuts, reinstall, file protection");
            TestRemoval(install, root, home, desktop, menu, work);
            return 0;
        } catch (Exception e) {
            Console.Error.WriteLine(e);
            return 1;
        } finally {
            Registry.CurrentUser.DeleteSubKey(InstalledApp.Key, false);
            Directory.Delete(root, true);
        }
    }

    static void TestRestartUpdate(WizardInstall install, string home, string digest, string config, string clientConfig, string shortcut) {
        string app = Path.Combine(home, Setup.App);
        string stamp = Path.Combine(home, "github-build.txt");
        string build = File.ReadAllText(stamp);
        string link = Setup.Hash(shortcut);
        var starts = new List<string>();
        string game = Path.GetDirectoryName(clientConfig);
        const string active = "[Other]\nFilePrinting=false\n[Power]\nFilePrinting = TRUE ; tracker\nVerbose=false";
        const string capped = "[Log]\nFileSizeLimit.Int=10000\nOther=42";
        File.WriteAllText(config, active);
        File.WriteAllText(clientConfig, capped);
        Require(install.RestartUpdate(app, starts.Add) && starts.Count == 1 &&
            InstalledApp.PowerLogChoice() == false && File.ReadAllText(clientConfig) == capped,
            "Update ignored explicit opt-out with another tracker active");
        starts.Clear();
        // Older releases have no saved choice. An unrelated section must not enable migration.
        using (var key = Registry.CurrentUser.OpenSubKey(InstalledApp.Key, true))
            key.DeleteValue("ConfigurePowerLog");
        File.WriteAllText(config, "[Other]\nFilePrinting=true\n[Power]\nFilePrinting=false");
        Require(install.RestartUpdate(app, starts.Add) && File.ReadAllText(clientConfig) == capped,
            "Update changed disabled legacy logging");
        starts.Clear();
        File.WriteAllText(config, active);
        Require(!install.RestartUpdate(Path.Combine(home, "other.exe"), starts.Add), "Wrong update target");
        File.WriteAllText(app, "old client");
        File.WriteAllText(stamp, "1");
        using (File.OpenRead(stamp)) {
            try {
                install.RestartUpdate(app, starts.Add);
                throw new Exception("Locked stamp was replaced");
            } catch (IOException) {}
        }
        Require(starts.Count == 0 && File.ReadAllText(app) == "old client" && File.ReadAllText(stamp) == "1" &&
            File.ReadAllText(clientConfig) == capped,
            "Failed update did not roll back");
        int backups = Directory.GetFiles(game, "client.config.rollbert-*.bak").Length;
        Require(install.RestartUpdate(@"\\?\" + app, starts.Add), "Direct update required the wizard");
        Require(starts.Count == 1 && InstalledApp.Same(starts[0], app) && Setup.Hash(app) == digest &&
            File.ReadAllText(stamp) == build, "Wrong client after restart update");
        Require(File.ReadAllText(clientConfig) == capped.Replace("10000", "-1") && File.ReadAllText(config) == active,
            "Update did not migrate active logging or modified log.config");
        Require(install.RestartUpdate(app, starts.Add) &&
            Directory.GetFiles(game, "client.config.rollbert-*.bak").Length == backups + 1,
            "Repeated update rewrote client.config");
        install.Apply(home, null, null, false, true);
        File.Delete(clientConfig);
        Require(install.RestartUpdate(app, starts.Add) && File.ReadAllText(clientConfig).Contains("FileSizeLimit.Int=-1"),
            "Opt-in update did not create client.config");
        File.WriteAllText(clientConfig, capped);
        starts.Clear();
        using (File.OpenRead(clientConfig)) {
            Require(install.RestartUpdate(app, starts.Add) && starts.Count == 1, "Locked client.config blocked restart");
        }
        Require(File.ReadAllText(clientConfig) == capped && Setup.Hash(shortcut) == link &&
            File.ReadAllText(config) == active && InstalledApp.PowerLogChoice() == true, "Update changed user choices");
        Console.WriteLine("PASS restart update, log limit migration, opt-out, locked config, rollback and shortcuts");
    }

    static void FinishInstall(Wizard wizard) {
        wizard.Advance();
        var timeout = DateTime.UtcNow.AddSeconds(20);
        while (!wizard.View.IsEnabled && DateTime.UtcNow < timeout) {
            Dispatcher.CurrentDispatcher.Invoke(DispatcherPriority.Background, new Action(delegate {}));
            System.Threading.Thread.Sleep(10);
        }
        Require(wizard.Item<StackPanel>("Complete").Visibility == Visibility.Visible,
            "Install did not finish. " + wizard.Item<TextBlock>("Error").Text);
    }

    static void TestLogging(string config, string clientConfig) {
        string first = File.ReadAllText(config);
        string folder = Path.GetDirectoryName(config);
        Require(first.Contains("[Power]") && first.Contains("FilePrinting=true") &&
            first.Contains("LogLevel=1") && first.Contains("Verbose=true"), "Incomplete Power.log settings");
        string game = Path.GetDirectoryName(clientConfig);
        Require(Setup.ConfigurePowerLog() == Setup.Logging.Ready &&
            Directory.GetFiles(folder).Length == 1 && Directory.GetFiles(game).Length == 2, "Repeated install rewrote settings");
        string initial = "\uFEFF[Other]\nFileSizeLimit.Int=200\n[log]\n  FileSizeLimit.Int = 10000 ; size\nKeep=1";
        File.WriteAllText(clientConfig, initial);
        string hash = Setup.Hash(clientConfig);
        Require(Setup.ConfigurePowerLog() == Setup.Logging.Changed &&
            File.ReadAllText(clientConfig).Contains("FileSizeLimit.Int = -1 ; size"), "Existing size limit not removed");
        string[] copies = Directory.GetFiles(game, "client.config.rollbert-*.bak");
        Require(copies.Length == 1 && Setup.Hash(copies[0]) == hash &&
            System.Text.Encoding.UTF8.GetString(File.ReadAllBytes(clientConfig)) == initial.Replace("10000", "-1"),
            "Lost client settings or BOM");
        Require(Setup.ConfigurePowerLog() == Setup.Logging.Ready && Directory.GetFiles(game).Length == 3,
            "Duplicate client backup");
        foreach (string old in new[] { "[Other]\r\nX=1", "[Log]", "[Log]\r\n[Other]\r\nX=1" }) {
            File.WriteAllText(clientConfig, old);
            Require(Setup.ConfigurePowerLog() == Setup.Logging.Changed &&
                File.ReadAllText(clientConfig).Contains("[Log]\r\nFileSizeLimit.Int=-1\r\n") &&
                Setup.ConfigurePowerLog() == Setup.Logging.Ready, "Could not add missing limit");
        }
        foreach (string bad in new[] { "[Log]\n[LOG]", "[Log]\nFileSizeLimit.Int=1\nFileSizeLimit.Int=2", "[\0L\0" }) {
            File.WriteAllText(clientConfig, bad);
            Require(Setup.ConfigurePowerLog() == Setup.Logging.LimitFailed && File.ReadAllText(clientConfig) == bad,
                "Ambiguous client settings overwritten");
        }
        File.WriteAllText(clientConfig, "[Log]\nFileSizeLimit.Int=42");
        using (File.Open(clientConfig, FileMode.Open, FileAccess.Read, FileShare.Read)) {
            Require(Setup.ConfigurePowerLog() == Setup.Logging.LimitFailed, "Locked client.config reported as configured");
        }
        Require(File.ReadAllText(clientConfig).EndsWith("=42") && Directory.GetFiles(game, "*.tmp").Length == 0,
            "Failed update damaged client.config or left temporary files");
        File.Delete(Path.Combine(game, "Hearthstone.exe"));
        Require(Setup.ConfigurePowerLog() == Setup.Logging.GameMissing && File.ReadAllText(clientConfig).EndsWith("=42"),
            "Changed a folder without Hearthstone");
        File.WriteAllText(Path.Combine(game, "Hearthstone.exe"), "");
        Require(HearthstoneLogging.ElevatedMain() == 0 && File.ReadAllText(clientConfig).EndsWith("=-1"),
            "Isolated helper did not remove size limit");
        Console.WriteLine("PASS automatic log limit removal, backup, reinstall, locked file, invalid config and missing game");
        string previous = "[Other]\r\nVerbose=false\r\n[Power]\r\nFilePrinting=false\r\nCustom=1";
        File.WriteAllText(config, previous);
        Require(Setup.ConfigurePowerLog() == Setup.Logging.Changed, "Repair failed");
        string[] backups = Directory.GetFiles(folder, "log.config.rollbert-*.bak");
        string repaired = File.ReadAllText(config);
        Require(backups.Length == 1 && File.ReadAllText(backups[0]) == previous &&
            repaired.StartsWith("[Other]\r\nVerbose=false\r\n[Power]") &&
            repaired.Contains("FilePrinting=true") && repaired.Contains("Custom=1"), "Lost tracker settings");
        string ambiguous = "[Power]\n[Power]\n";
        File.WriteAllText(config, ambiguous);
        Require(Setup.ConfigurePowerLog() == Setup.Logging.Failed &&
            File.ReadAllText(config) == ambiguous, "Ambiguous config overwritten");
        Console.WriteLine("PASS automatic Power.log, reinstall, backup, repair and invalid config");
    }

    static void TestRemoval(WizardInstall install, string root, string home, string desktop, string menu, string work) {
        string program = Path.Combine(home, InstalledApp.Uninstaller);
        Require(InstalledApp.Same(home, InstalledApp.RegisteredFolder()), "Wrong uninstall location");
        using (var key = Registry.CurrentUser.OpenSubKey(InstalledApp.Key)) {
            Require((string)key.GetValue("DisplayName") == "Rollbert" &&
                (string)key.GetValue("DisplayVersion") == install.Version &&
                (string)key.GetValue("UninstallString") == "\"" + program + "\"", "Invalid uninstall entry");
        }
        var dialog = new Uninstall(Assembly.Load(File.ReadAllBytes(program)), home);
        Require(((CheckBox)dialog.View.FindName("KeepSettings")).IsChecked == true &&
            ((CheckBox)dialog.View.FindName("KeepHistory")).IsChecked == true, "Defaults must preserve user data");
        Preview(dialog.View, Path.Combine(work, "remove.png"));
        ((Button)dialog.View.FindName("Lang")).RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
        dialog.View.Close();
        Require(File.Exists(program), "Cancel removed files");
        string unrelated = Path.Combine(desktop, "Rollbert.lnk");
        string original = Setup.Hash(unrelated);
        string data = Path.Combine(root, "profile");
        string cache = Path.Combine(data, "cache", "portraits");
        string records = Path.Combine(data, "combats-v1", "258741");
        string settings = Path.Combine(data, "settings.json");
        string history = Path.Combine(data, "history-v1.json");
        string combat = Path.Combine(records, "0123456789abcdef-03.json");
        string custom = Path.Combine(home, "my-notes.txt");
        string client = Path.Combine(home, Setup.App);
        foreach (bool keepSettings in new[] {true, false}) {
            foreach (bool keepHistory in new[] {true, false}) {
                if (!File.Exists(program)) install.Apply(home, null, menu, true);
                Directory.CreateDirectory(cache);
                Directory.CreateDirectory(records);
                File.WriteAllText(Path.Combine(cache, "card-TEST.jpg"), "cache");
                File.WriteAllText(settings, "settings");
                File.WriteAllText(Path.Combine(data, "rollbert.log"), "log");
                File.WriteAllText(history, "history");
                File.WriteAllText(combat, "combat");
                if (keepSettings) File.WriteAllText(custom, "keep");
                using (var locked = File.OpenRead(client)) {
                    try { InstalledApp.Remove(home, data, desktop, menu, false, false); throw new Exception("Locked app removed"); }
                    catch (IOException) {}
                    Require(File.Exists(settings) && File.Exists(history), "Lost data on lock");
                }
                InstalledApp.Remove(home, data, desktop, menu, keepSettings, keepHistory);
                Require(InstalledApp.RegisteredFolder() == null && !File.Exists(program) &&
                    !File.Exists(client) && !File.Exists(Path.Combine(menu, "Rollbert.lnk")), "Incomplete removal");
                Require(!Directory.Exists(cache) && !File.Exists(Path.Combine(data, "rollbert.log")) && File.Exists(settings) == keepSettings &&
                    File.Exists(history) == keepHistory && File.Exists(combat) == keepHistory, "Wrong retention");
                Require(Setup.Hash(unrelated) == original && File.Exists(custom) == keepSettings, "Foreign file damaged");
                if (keepSettings) File.Delete(custom);
                else Require(!Directory.Exists(home), "Empty application folder left behind");
            }
        }
        Console.WriteLine("PASS Windows registration, cancel, locked files, four retention choices, shortcuts and reinstall");
    }
}
