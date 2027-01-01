using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Threading;
using System.Windows;
using System.Windows.Controls;
using Forms = System.Windows.Forms;

sealed class Wizard {
    readonly WizardInstall install;
    internal readonly Window View;
    bool ru;
    int page;
    bool busy;
    Setup.Logging logging;

    internal T Item<T>(string name) where T : class { return (T)View.FindName(name); }
    Button Button(string name) { return Item<Button>(name); }
    bool Checked(string name) { return Item<CheckBox>(name).IsChecked == true; }
    string Text(string russian, string english) { return ru ? russian : english; }
    void Label(string name, string text) { Item<TextBlock>(name).Text = text; }
    void Show(string name, bool visible) { Item<UIElement>(name).Visibility = visible ? Visibility.Visible : Visibility.Collapsed; }
    TextBox Folder { get { return Item<TextBox>("Folder"); } }

    internal Wizard(Assembly assembly, bool? russian = null) {
        ru = russian ?? WizardView.Russian(CultureInfo.CurrentUICulture);
        install = new WizardInstall(assembly);
        View = WizardView.Load(assembly);
        string registered = InstalledApp.RegisteredFolder();
        Folder.Text = registered != null && File.Exists(Path.Combine(registered, install.Target))
            ? registered : install.DefaultFolder;
        if (registered != null) {
            Item<CheckBox>("PowerLog").IsChecked = InstalledApp.PowerLogChoice() ?? true;
            Item<CheckBox>("Desktop").IsChecked = File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory), "Rollbert.lnk"));
            Item<CheckBox>("Menu").IsChecked = File.Exists(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Programs), "Rollbert.lnk"));
        }
        Folder.TextChanged += delegate { Hint(); Show("Error", false); };
        Button("Browse").Click += delegate {
            using (var dialog = new Forms.FolderBrowserDialog()) {
                dialog.Description = Text("Выберите папку для Rollbert", "Choose a folder for Rollbert");
                dialog.SelectedPath = Folder.Text;
                if (dialog.ShowDialog() == Forms.DialogResult.OK) Folder.Text = dialog.SelectedPath;
            }
        };
        Button("Lang").Click += delegate { ru = !ru; Render(); };
        Button("Cancel").Click += delegate { View.Close(); };
        Button("Back").Click += delegate { page = 0; Render(); };
        Button("Next").Click += delegate { Advance(); };
        View.Closing += delegate(object sender, System.ComponentModel.CancelEventArgs e) { e.Cancel = busy; };
        View.PreviewKeyDown += delegate(object sender, System.Windows.Input.KeyEventArgs e) {
            if (e.Key == System.Windows.Input.Key.Escape && !busy) View.Close();
        };
        Render();
    }

    void Hint() {
        bool existing = File.Exists(Folder.Text + "\\" + Setup.App);
        Label("Hint", (existing ? Text("Найдена установка Rollbert. ", "Rollbert is already installed. ") : "") +
            Text("Нужно около " + install.Size + " МБ на диске.", "About " + install.Size + " MB of disk space required."));
    }

    internal void Render() {
        View.Title = Text("Установка Rollbert", "Rollbert Setup");
        Label("Version", "v" + install.Version + "   ·   Windows x64");
        Button("Lang").Content = Text("EN", "RU");
        Show("Options", page == 0);
        Show("Review", page == 1);
        Show("Complete", page == 2);
        Show("Error", false);
        Show("Back", page == 1);
        Show("Cancel", page != 2);
        Item<ProgressBar>("Progress").Value = page + 1;
        Label("Step", Text("ШАГ " + (page + 1) + " ИЗ 3", "STEP " + (page + 1) + " OF 3"));
        Label("Heading", page == 0 ? Text("Параметры установки", "Installation options") :
            page == 1 ? Text("Всё готово к установке", "Ready to install") : Text("Rollbert установлен", "Rollbert is installed"));
        Label("FolderLabel", Text("Папка установки", "Installation folder"));
        Button("Browse").Content = Text("Обзор…", "Browse…");
        Hint();
        Item<CheckBox>("Desktop").Content = Text("Создать ярлык на рабочем столе", "Create a desktop shortcut");
        Item<CheckBox>("Menu").Content = Text("Добавить Rollbert в меню «Пуск»", "Add Rollbert to the Start menu");
        Item<CheckBox>("PowerLog").Content = Text("Включить Power.log в Hearthstone и снять лимит размера",
            "Enable Hearthstone Power.log and remove the size limit");
        string links = Checked("Desktop") ? Text("рабочий стол", "desktop") : "";
        if (Checked("Menu")) links += (links.Length > 0 ? ", " : "") + Text("меню «Пуск»", "Start menu");
        Label("Summary", Folder.Text + "\n" + (links.Length == 0 ?
            Text("Без новых ярлыков", "No new shortcuts") : Text("Ярлыки — ", "Shortcuts — ") + links));
        Label("Note", Text("Установка только для вашей учётной записи. Настройки и история матчей сохранятся.",
            "Rollbert will be installed for your account. Your settings and match history will be kept.") +
            (Checked("PowerLog") ? Text("\nRollbert включит Power.log и будет снимать лимит размера при установке и автообновлениях. Перед изменением файлов сохраняются копии. Windows может запросить права администратора.",
            "\nRollbert will enable Power.log and remove its size limit during setup and automatic updates. Files are backed up before changes. Windows may ask for administrator permission.") : "") +
            (install.Direct ? Text("\nДля обновления в этой папке используйте rollbert-setup.exe.",
            "\nUse rollbert-setup.exe to update Rollbert in this folder.") : ""));
        Label("Result", Text("Папка приложения\n", "Installation folder\n") + Folder.Text);
        Label("LoggingResult", Setup.LoggingMessage(logging, ru));
        Item<CheckBox>("Launch").Content = Text("Запустить Rollbert", "Launch Rollbert");
        Button("Cancel").Content = Text("Отмена", "Cancel");
        Button("Back").Content = Text("Назад", "Back");
        Button("Next").Content = page == 0 ? Text("Далее", "Next") :
            page == 1 ? Text("Установить", "Install") : Text("Готово", "Finish");
    }

    void Error(Exception ex) {
        Label("Error", ex.Message);
        Show("Error", true);
    }

    internal void Advance() {
        if (busy) return;
        try {
            if (page == 0) {
                Folder.Text = install.Validate(Folder.Text, ru);
                page = 1;
                Render();
            } else if (page == 1) {
#if !WIZARD_TESTS
                // Wizard tests install into an isolated temporary folder and never launch the HUD.
                if (Process.GetProcessesByName(Path.GetFileNameWithoutExtension(Setup.App)).Length != 0)
                    throw new IOException(Text("Закройте Rollbert через Ctrl + Shift + Q и снова нажмите «Установить».",
                        "Quit Rollbert with Ctrl + Shift + Q, then click Install again."));
#endif
                string folder = Folder.Text;
                string desktop = Checked("Desktop") ? Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory) : null;
                string menu = Checked("Menu") ? Environment.GetFolderPath(Environment.SpecialFolder.Programs) : null;
                bool russian = ru;
                bool enableLog = Checked("PowerLog");
                busy = true;
                Show("Error", false);
                View.IsEnabled = false;
                Button("Next").Content = Text("Установка…", "Installing…");
                Item<ProgressBar>("Progress").IsIndeterminate = true;
                var thread = new Thread(new ThreadStart(delegate {
                    Exception failure = null;
                    try {
                        install.Apply(folder, desktop, menu, russian, enableLog);
                        if (enableLog) logging = Setup.ConfigurePowerLog();
                    }
                    catch (Exception ex) { failure = ex; }
                    View.Dispatcher.BeginInvoke(new Action(delegate {
                        busy = false;
                        View.IsEnabled = true;
                        Item<ProgressBar>("Progress").IsIndeterminate = false;
                        if (failure == null) page = 2;
                        Render();
                        if (failure != null) Error(failure);
                        Button("Next").Focus();
                    }));
                }));
                thread.SetApartmentState(ApartmentState.STA);
                thread.Start();
            } else {
                if (Checked("Launch"))
                    Process.Start(new ProcessStartInfo(Path.Combine(Folder.Text, install.Target), install.Arguments) {
                        WorkingDirectory = Folder.Text, UseShellExecute = false
                    });
                View.Close();
            }
        } catch (Exception ex) { Error(ex); }
    }

    [STAThread]
    static int Main(string[] args) {
        if (args.Length == 1 && args[0] == HearthstoneLogging.LimitCommand) return HearthstoneLogging.ElevatedMain();
        try {
            bool restart = args.Length == 3 && args[0] == "--restart-update";
            if (restart || (args.Length == 2 && args[0] == "--update")) {
                int pid;
                if (!int.TryParse(args[1], out pid) || pid <= 0)
                    throw new ArgumentException("Invalid client process.");
                try {
                    using (var parent = Process.GetProcessById(pid))
                        if (!parent.WaitForExit(30000)) throw new IOException("Close Rollbert and retry.");
                } catch (ArgumentException) { }
            } else if (args.Length != 0) throw new ArgumentException("Invalid installer arguments.");
            bool owner;
            using (var mutex = new Mutex(true, @"Local\RollbertWizard", out owner)) {
                if (!owner) {
                    if (restart) throw new IOException("Установка уже запущена. / Setup is already running.");
                    return 0;
                }
                var assembly = Assembly.GetExecutingAssembly();
                if (restart && new WizardInstall(assembly).RestartUpdate(args[2], delegate(string client) {
                    Process.Start(new ProcessStartInfo(client) {
                        WorkingDirectory = Path.GetDirectoryName(client), UseShellExecute = false
                    });
                })) return 0;
                var wizard = new Wizard(assembly);
                wizard.View.ShowDialog();
            }
            return 0;
        } catch (Exception ex) {
            MessageBox.Show(ex.Message, "Rollbert", MessageBoxButton.OK, MessageBoxImage.Error);
            return 1;
        }
    }
}
