using System;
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
            var assembly = Assembly.Load(File.ReadAllBytes(args[0]));
            var install = new WizardInstall(assembly);
            string home = Path.Combine(root, "Rollbert Тест");
            string desktop = Path.Combine(root, "Desktop");
            string menu = Path.Combine(root, "Menu");
            string work = Path.GetDirectoryName(args[0]);
            var wizard = new Wizard(assembly);
            Require(wizard.Item<TextBox>("Folder").Text == Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "Rollbert"),
                "Unexpected installation folder");
            wizard.Item<TextBox>("Folder").Text = @"C:\Users\Player\AppData\Local\Programs\Rollbert";
            Preview(wizard.View, Path.Combine(work, "options.png"));
            wizard.Item<TextBox>("Folder").Text = home;
            wizard.Item<CheckBox>("Menu").IsChecked = false;
            wizard.Advance();
            Require(wizard.Item<StackPanel>("Review").Visibility == Visibility.Visible, "Review not shown");
            Preview(wizard.View, Path.Combine(work, "review.png"));
            wizard.Item<Button>("Back").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            wizard.Item<Button>("Lang").RaiseEvent(new RoutedEventArgs(Button.ClickEvent));
            Require(wizard.Item<TextBox>("Folder").Text == home && wizard.Item<CheckBox>("Menu").IsChecked == false, "Lost options");
            Require(!Directory.Exists(home), "Navigation changed files");
            wizard.Item<CheckBox>("Desktop").IsChecked = false;
            wizard.Advance();
            if (System.Diagnostics.Process.GetProcessesByName("hs-bg-overlay").Length == 0) {
                wizard.Advance();
                var timeout = DateTime.UtcNow.AddSeconds(15);
                while (!wizard.View.IsEnabled && DateTime.UtcNow < timeout) {
                    Dispatcher.CurrentDispatcher.Invoke(DispatcherPriority.Background, new Action(delegate {}));
                    System.Threading.Thread.Sleep(10);
                }
                Require(wizard.Item<StackPanel>("Complete").Visibility == Visibility.Visible,
                    "Install did not finish. " + wizard.Item<TextBlock>("Error").Text);
                Preview(wizard.View, Path.Combine(work, "complete.png"));
                wizard.Item<CheckBox>("Launch").IsChecked = false;
                wizard.Advance();
            } else {
                wizard.View.Close();
                install.Apply(home, null, null, true);
            }
            string app = Path.Combine(home, Setup.App);
            string digest = Setup.Hash(Path.Combine(args[1], Setup.App));
            Require(Setup.Hash(app) == digest && !Directory.Exists(desktop) && !Directory.Exists(menu), "First install");
            install.Apply(home, desktop, menu, true);
            dynamic shell = Activator.CreateInstance(Type.GetTypeFromProgID("WScript.Shell"));
            foreach (string folder in new[] {desktop, menu}) {
                dynamic link = shell.CreateShortcut(Path.Combine(folder, "Rollbert.lnk"));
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
                Require(String.Equals(shell.CreateShortcut(existing).TargetPath, Path.Combine(home, install.Target),
                    StringComparison.OrdinalIgnoreCase), "Legacy shortcut was not migrated");
            }
            other.TargetPath = Path.Combine(root, "unrelated.exe");
            other.Save();
            try { install.Apply(home, desktop, null, true); return 2; } catch (IOException) {}
            try { install.Apply(root, null, null, true); return 3; } catch (IOException) {}
            if (install.Direct) {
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
                Require(!Directory.Exists(cache) && File.Exists(settings) == keepSettings &&
                    File.Exists(history) == keepHistory && File.Exists(combat) == keepHistory, "Wrong retention");
                Require(Setup.Hash(unrelated) == original && File.Exists(custom) == keepSettings, "Foreign file damaged");
                if (keepSettings) File.Delete(custom);
                else Require(!Directory.Exists(home), "Empty application folder left behind");
            }
        }
        Console.WriteLine("PASS Windows registration, cancel, locked files, four retention choices, shortcuts and reinstall");
    }
}
