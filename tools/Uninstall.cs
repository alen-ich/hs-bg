using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

#if !WIZARD_TESTS
[assembly: AssemblyTitle("Rollbert Uninstaller")]
[assembly: AssemblyProduct("Rollbert")]
#endif

sealed class Uninstall {
    internal readonly Window View;
    readonly string home;
    bool ru;
    bool busy;
    bool done;

    T Item<T>(string name) where T : class { return (T)View.FindName(name); }
    string Text(string russian, string english) { return ru ? russian : english; }
    bool Keep(string name) { return Item<CheckBox>(name).IsChecked == true; }

    internal Uninstall(Assembly assembly, string folder) {
        ru = WizardView.Russian(CultureInfo.CurrentUICulture);
        home = folder;
        View = WizardView.Load(assembly);
        foreach (string name in new[] {"Options", "Progress", "Back", "Launch"})
            Item<UIElement>(name).Visibility = Visibility.Collapsed;
        Item<TextBlock>("Version").Text = "v" + assembly.GetName().Version.ToString(3) + "   ·   Windows x64";
        Item<Button>("Next").IsDefault = false;
        Item<Button>("Cancel").IsCancel = true;
        Item<Button>("Cancel").Click += delegate { View.Close(); };
        Item<Button>("Lang").Click += delegate { ru = !ru; Render(); };
        Item<Button>("Next").Click += delegate { Remove(); };
        View.Closing += delegate(object sender, System.ComponentModel.CancelEventArgs e) { e.Cancel = busy; };
        Render();
    }

    void Render() {
        View.Title = Text("Удаление Rollbert", "Uninstall Rollbert");
        Item<Button>("Lang").Content = Text("EN", "RU");
        Item<TextBlock>("Step").Text = Text("УДАЛЕНИЕ ПРИЛОЖЕНИЯ", "UNINSTALL");
        Item<TextBlock>("Heading").Text = done ? Text("Rollbert удалён", "Rollbert uninstalled") :
            Text("Что сохранить на компьютере?", "What would you like to keep?");
        Item<StackPanel>("Removal").Visibility = done ? Visibility.Collapsed : Visibility.Visible;
        Item<StackPanel>("Complete").Visibility = done ? Visibility.Visible : Visibility.Collapsed;
        Item<TextBlock>("RemovalInfo").Text = Text("Будут удалены приложение, его ярлыки и кеш.\n",
            "The application, its shortcuts and cache will be removed.\n") + home;
        Item<CheckBox>("KeepSettings").Content = Text("Сохранить настройки и профили", "Keep settings and profiles");
        Item<CheckBox>("KeepHistory").Content = Text("Сохранить историю матчей и записи боёв", "Keep match history and combat records");
        Item<TextBlock>("Warning").Text = Text("Если снять галочку, соответствующие данные будут удалены без возможности восстановления.",
            "Uncheck a box to permanently delete that data.");
        Item<Button>("Cancel").Visibility = done ? Visibility.Collapsed : Visibility.Visible;
        Item<Button>("Cancel").Content = Text("Отмена", "Cancel");
        Item<Button>("Next").Content = done ? Text("Готово", "Finish") : Text("Удалить Rollbert", "Uninstall Rollbert");
        Item<Button>("Next").Background = done ? Brushes.DarkSlateBlue : new SolidColorBrush(Color.FromRgb(163, 43, 61));
        Item<TextBlock>("Result").Text = (Keep("KeepSettings") ? Text("Настройки сохранены.", "Settings kept.") :
            Text("Настройки удалены.", "Settings deleted.")) + "\n" +
            (Keep("KeepHistory") ? Text("История матчей и записи боёв сохранены.", "Match history and combat records kept.") :
            Text("История матчей и записи боёв удалены.", "Match history and combat records deleted."));
        Item<TextBlock>("Error").Visibility = Visibility.Collapsed;
    }

    void Error(string message) {
        Item<TextBlock>("Error").Text = message;
        Item<TextBlock>("Error").Visibility = Visibility.Visible;
    }

    void Remove() {
        if (busy) return;
        if (done) { View.Close(); return; }
        if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(InstalledApp.Client)).Length != 0) {
            Error(Text("Закройте Rollbert через Ctrl + Shift + Q и повторите попытку.",
                "Quit Rollbert with Ctrl + Shift + Q and try again."));
            return;
        }
        bool settings = Keep("KeepSettings"), history = Keep("KeepHistory");
        if ((!settings || !history) && MessageBox.Show(View,
            Text("Удалить навсегда следующие данные?", "Permanently delete the following data?") +
            (settings ? "" : Text("\n• Настройки и профили", "\n• Settings and profiles")) +
            (history ? "" : Text("\n• История матчей и записи боёв", "\n• Match history and combat records")),
            View.Title, MessageBoxButton.YesNo, MessageBoxImage.Warning, MessageBoxResult.No) != MessageBoxResult.Yes) return;

        busy = true;
        View.IsEnabled = false;
        Item<Button>("Next").Content = Text("Удаление…", "Removing…");
        var thread = new Thread(new ThreadStart(delegate {
            Exception failure = null;
            try {
                InstalledApp.Remove(home,
                    Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "hs-bg-overlay"),
                    Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory),
                    Environment.GetFolderPath(Environment.SpecialFolder.Programs), settings, history);
            } catch (Exception ex) { failure = ex; }
            View.Dispatcher.BeginInvoke(new Action(delegate {
                busy = false;
                done = failure == null;
                View.IsEnabled = true;
                Render();
                if (!done) Error(failure.Message);
            }));
        }));
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
    }

    [STAThread]
    static int Main(string[] args) {
        try {
            string home = InstalledApp.RegisteredFolder();
            if (home == null) throw new IOException("Rollbert is not installed.");
            string installed = Path.Combine(home, InstalledApp.Uninstaller);
            var assembly = Assembly.GetExecutingAssembly();
            if (args.Length == 0 && InstalledApp.Same(assembly.Location, installed)) {
                // Run the dialog outside the install directory so Windows releases the original EXE.
                string temp = Path.Combine(Path.GetTempPath(), "Rollbert-" + Guid.NewGuid().ToString("N") + ".exe");
                File.Copy(installed, temp);
                Process.Start(new ProcessStartInfo(temp, "--dialog") {
                    UseShellExecute = false, WorkingDirectory = Path.GetTempPath()
                });
                return 0;
            }
            if (args.Length != 1 || args[0] != "--dialog" ||
                !File.ReadAllBytes(installed).SequenceEqual(File.ReadAllBytes(assembly.Location)))
                throw new IOException("Invalid Rollbert uninstaller.");
            bool owner;
            using (var mutex = new Mutex(true, @"Local\RollbertWizard", out owner)) {
                if (!owner) throw new IOException("Rollbert Setup is already running.");
                new Uninstall(assembly, home).View.ShowDialog();
            }
            return 0;
        } catch (Exception ex) {
            MessageBox.Show(ex.Message, "Rollbert", MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }
}
