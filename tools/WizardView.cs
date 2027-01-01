using System.Globalization;
using System.Reflection;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;
using System.Windows.Media.Imaging;

static class WizardView {
    // First-run choice. Keep in sync with Language::system in src/i18n.rs.
    internal static bool Russian(CultureInfo culture) { return culture.TwoLetterISOLanguageName == "ru"; }

    internal static Window Load(Assembly assembly) {
        Window view;
        using (var stream = assembly.GetManifestResourceStream("Wizard.xaml"))
            view = (Window)XamlReader.Load(stream);
        using (var stream = assembly.GetManifestResourceStream("rollbert.png")) {
            var image = new BitmapImage();
            image.BeginInit();
            image.CacheOption = BitmapCacheOption.OnLoad;
            image.StreamSource = stream;
            image.EndInit();
            ((Image)view.FindName("Logo")).Source = image;
        }
        return view;
    }
}
